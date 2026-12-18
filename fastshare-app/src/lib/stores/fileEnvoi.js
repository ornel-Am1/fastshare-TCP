//! File d'envoi frontend avec priorités et réordonnancement.
//!
//! Le backend traite les commandes d'un même pair séquentiellement. On
//! garde donc ici une file explicite : chaque job est envoyé un par un
//! par pair, dans l'ordre de priorité choisi par l'utilisateur.
//!
//! Changer l'ordre ou la priorité d'un job encore « en attente » change
//! réellement l'ordre d'envoi (ce n'est pas un simple tri d'affichage).
//! Un job déjà « en cours » ne peut pas être préempté.

import { writable, get } from "svelte/store";
import { tauri } from "../tauri.js";
import {
  updateActifs,
  terminerTransfert,
} from "./transferts.js";

/** @typedef {"haute" | "normale" | "basse"} Priorite */

let compteur = 0;
function idJob() {
  compteur += 1;
  return `job-${Date.now().toString(36)}-${compteur.toString(36)}`;
}

export function rangPriorite(p) {
  if (p === "haute") return 0;
  if (p === "basse") return 2;
  return 1;
}

/** File brute : l'ordre du tableau est l'ordre d'arrivée. */
export const fileEnvoi = writable([]);

/** Ordre effectif : priorité d'abord, puis ordre du tableau (stable). */
export function fileTriee(liste) {
  return [...liste].sort(
    (a, b) => rangPriorite(a.priorite) - rangPriorite(b.priorite)
  );
}

/**
 * Ajoute des jobs à la file et relance le pompage.
 * @param {Array<{
 *   pairId: string, pairPseudo: string,
 *   chemin: string, nom: string, nomDistant: string,
 *   estDossier?: boolean, cheminDistant?: string,
 *   priorite?: Priorite, origine?: string
 * }>} jobs
 */
export function ajouterJobs(jobs) {
  if (!jobs || !jobs.length) return;
  fileEnvoi.update((liste) => [
    ...liste,
    ...jobs.map((j) => ({
      id: j.id || idJob(),
      priorite: j.priorite || "normale",
      statut: "attente",
      estDossier: !!j.estDossier,
      ...j,
    })),
  ]);
  pomperFile();
}

export function retirerJob(id) {
  fileEnvoi.update((liste) => liste.filter((j) => j.id !== id));
}

/**
 * Déplace un job d'un cran dans l'ordre effectif.
 * @param {string} id
 * @param {-1 | 1} direction
 * @param {((job: object) => boolean) | null} filtre  Restreint le déplacement
 *   aux jobs visibles (ex. un seul pair) pour ne pas sauter par-dessus les
 *   jobs d'un autre pair.
 */
export function deplacerJob(id, direction, filtre = null) {
  fileEnvoi.update((liste) => {
    const ordre = fileTriee(filtre ? liste.filter(filtre) : liste);
    const idx = ordre.findIndex((j) => j.id === id);
    const cible = idx + direction;
    if (idx < 0 || cible < 0 || cible >= ordre.length) return liste;
    const aId = ordre[idx].id;
    const bId = ordre[cible].id;
    const a = liste.findIndex((j) => j.id === aId);
    const b = liste.findIndex((j) => j.id === bId);
    if (a < 0 || b < 0) return liste;
    const copie = [...liste];
    // Pour que le déplacement soit réellement visible dans l'ordre trié
    // (priorité d'abord), on échange aussi les priorités lorsque deux
    // jobs de priorités différentes se croisent. Deux jobs de même
    // priorité conservent la leur : l'ordre du tableau tranche.
    const pa = copie[a].priorite || "normale";
    const pb = copie[b].priorite || "normale";
    if (pa !== pb) {
      copie[a] = { ...copie[a], priorite: pb };
      copie[b] = { ...copie[b], priorite: pa };
    }
    [copie[a], copie[b]] = [copie[b], copie[a]];
    return copie;
  });
}

export function changerPriorite(id, priorite) {
  fileEnvoi.update((liste) =>
    liste.map((j) => (j.id === id ? { ...j, priorite } : j))
  );
}

export function viderFile() {
  fileEnvoi.set([]);
}

function baseName(chemin) {
  return (chemin || "").split(/[\\/]/).pop() || chemin || "fichier";
}

function joindre(...parties) {
  return parties
    .map((p) => (p || "").trim().replace(/^\/+|\/+$/g, ""))
    .filter(Boolean)
    .join("/");
}

/** Pairs déjà en cours d'envoi (une seule commande à la fois par pair). */
function pairsOccupes(liste) {
  return new Set(
    liste.filter((j) => j.statut === "envoi").map((j) => j.pairId)
  );
}

/** Démarre autant de jobs que possible, un par pair. */
export function pomperFile() {
  const liste = get(fileEnvoi);
  const occupes = pairsOccupes(liste);
  for (const job of fileTriee(liste)) {
    if (job.statut !== "attente") continue;
    if (occupes.has(job.pairId)) continue;
    occupes.add(job.pairId);
    // Pas d'await : plusieurs pairs peuvent progresser en parallèle.
    lancerJob(job.id);
  }
}

async function lancerJob(id) {
  const job = get(fileEnvoi).find((j) => j.id === id);
  if (!job) return;

  fileEnvoi.update((liste) =>
    liste.map((j) => (j.id === id ? { ...j, statut: "envoi" } : j))
  );

  // Placeholder immédiat dans la liste des transferts : la première
  // progression backend le mettra à jour (même nom distant).
  const placeholder = {
    uid: job.id,
    nom: job.nomDistant,
    chemin: job.chemin,
    estDossier: !!job.estDossier,
    groupe: job.groupe || (job.estDossier ? job.nomDistant : ""),
    placeholder: true,
    envoye: 0,
    total: 0,
    sens: "envoi",
    etat: "actif",
    startedAt: Date.now(),
    mesureAt: Date.now(),
    vitesse_bps: 0,
    pair_pseudo: job.pairPseudo,
  };
  updateActifs((liste) => [placeholder, ...liste]);

  try {
    if (job.estDossier) {
      if (job.cheminDistant) {
        await tauri.fichiers.envoyer_dossier_vers(
          job.pairId,
          job.chemin,
          job.cheminDistant
        );
      } else {
        await tauri.fichiers.envoyer_dossier(job.pairId, job.chemin);
      }
    } else if (job.cheminDistant) {
      await tauri.fichiers.envoyer_vers(
        job.pairId,
        job.chemin,
        job.cheminDistant
      );
    } else {
      await tauri.fichiers.envoyer(job.pairId, job.chemin);
    }
    // L'événement backend fait normalement déjà le déplacement ; cet
    // appel est idempotent et couvre le cas où il serait arrivé après.
    terminerTransfert(job.nomDistant, job.pairPseudo, "termine");
  } catch (e) {
    terminerTransfert(job.nomDistant, job.pairPseudo, "annule", {
      erreur: String(e?.message || e),
    });
  } finally {
    fileEnvoi.update((liste) => liste.filter((j) => j.id !== id));
    pomperFile();
  }
}

/**
 * Construit les jobs correspondant à une sélection du composeur.
 * @param {{
 *   pairId: string, pairPseudo: string, dest: string, priorite?: Priorite,
 *   items: Array<{
 *     path: string, nom: string, dossier: boolean,
 *     entries?: import('../types.js').EntreeLocale[],
 *     selection?: Set<string>
 *   }>
 * }} options
 * @returns {Array<object>}
 */
export function construireJobs({ pairId, pairPseudo, dest, priorite, items }) {
  const jobs = [];
  const destPropre = (dest || "").trim().replace(/\/+$/, "");

  for (const item of items) {
    const nom = item.nom || baseName(item.path);
    if (item.dossier) {
      const entrees = (item.entries || []).filter((e) => !e.est_dossier);
      const selection = item.selection;
      const tousCoches =
        entrees.length > 0 &&
        selection &&
        selection.size === entrees.length;

      if (entrees.length && selection && selection.size && !tousCoches) {
        // Sélection partielle : un job par fichier coché, en conservant
        // l'arborescence relative au dossier racine. `groupe` permet à
        // l'UI de reconstituer une arborescence dépliable.
        for (const e of entrees) {
          if (!selection.has(e.relatif)) continue;
          const relDir = e.relatif.includes("/")
            ? e.relatif.slice(0, e.relatif.lastIndexOf("/"))
            : "";
          const cheminDistant = joindre(destPropre, nom, relDir);
          jobs.push({
            pairId,
            pairPseudo,
            chemin: e.chemin,
            nom: e.nom,
            nomDistant: joindre(cheminDistant, e.nom),
            cheminDistant,
            estDossier: false,
            groupe: joindre(destPropre, nom),
            priorite,
            origine: item.path,
          });
        }
      } else {
        // Dossier complet (ou arborescence indisponible) : on délègue au
        // backend, qui émet une progression par fichier.
        jobs.push({
          pairId,
          pairPseudo,
          chemin: item.path,
          nom,
          nomDistant: joindre(destPropre, nom),
          cheminDistant: destPropre,
          estDossier: true,
          groupe: joindre(destPropre, nom),
          priorite,
          origine: item.path,
        });
      }
    } else {
      jobs.push({
        pairId,
        pairPseudo,
        chemin: item.path,
        nom,
        nomDistant: joindre(destPropre, nom),
        cheminDistant: destPropre,
        estDossier: false,
        priorite,
        origine: item.path,
      });
    }
  }
  return jobs;
}
