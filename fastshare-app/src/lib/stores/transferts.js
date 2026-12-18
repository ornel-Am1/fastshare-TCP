//! Store des transferts (envoi et réception).
//!
//! Ce store gère :
//! - les transferts actifs (`transferts.actifs`),
//! - les transferts terminés (`transferts.termines`, persistés en
//!   localStorage, limités à 50),
//! - les actions pause/reprise/annulation.
//!
//! Il ne gère **pas** la progression en temps réel : celle-ci arrive
//! via les events `transfert_progression` traités par `events.js`.

import { writable, derived, readable, get } from "svelte/store";
import { tauri } from "../tauri.js";

// ════════════════════════════════════════════════════════════
// Persistance des transferts terminés
// ════════════════════════════════════════════════════════════

const CLE_LOCALSTORAGE = "fastshare_transferts_termines";
const MAX_TERMINES = 50;

/**
 * Identifiant unique d'une ligne de transfert.
 * Nécessaire car un même fichier peut être envoyé plusieurs fois au même
 * pair : sans identifiant, les clés `{#each}` seraient dupliquées.
 */
function nouvelUid() {
  return `t-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

/**
 * Charge les transferts terminés depuis localStorage.
 * @returns {import('../types.js').TransfertUI[]}
 */
function chargerTermines() {
  try {
    const raw = localStorage.getItem(CLE_LOCALSTORAGE);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    // Les anciennes entrées n'ont pas d'uid : on en fabrique un stable
    // (index inclus pour distinguer les doublons historiques).
    return parsed.map((t, i) =>
      t && typeof t === "object"
        ? { ...t, uid: t.uid || `h-${i}-${t.at || 0}-${t.nom || ""}` }
        : t
    );
  } catch {
    return [];
  }
}

/**
 * Persiste les transferts terminés dans localStorage.
 * @param {import('../types.js').TransfertUI[]} liste
 */
function persisterTermines(liste) {
  try {
    localStorage.setItem(CLE_LOCALSTORAGE, JSON.stringify(liste));
  } catch {
    // quota dépassé : on ignore
  }
}

// ════════════════════════════════════════════════════════════
// Stores
// ════════════════════════════════════════════════════════════

/**
 * État des transferts : actifs + terminés.
 * @type {import('svelte/store').Writable<{
 *   actifs: import('../types.js').TransfertUI[],
 *   termines: import('../types.js').TransfertUI[]
 * }>}
 */
export const transferts = writable({
  actifs: [],
  termines: chargerTermines(),
});

/**
 * Transferts actifs uniquement.
 */
export const transfertsActifs = derived(transferts, ($t) => $t.actifs);

/**
 * Transferts terminés uniquement.
 */
export const transfertsTermines = derived(transferts, ($t) => $t.termines);

/**
 * Nombre de transferts actifs.
 */
export const nbActifs = derived(transferts, ($t) => $t.actifs.length);

// ════════════════════════════════════════════════════════════
// Regroupement des dossiers en cours d'envoi
// ════════════════════════════════════════════════════════════
//
// Le backend émet une progression par fichier (« dossier/sous/f.ext »)
// sans identifiant de groupe. Pour que tous les fichiers d'un même envoi
// de dossier restent sous une seule ligne dépliable — y compris lorsqu'une
// destination distante est choisie (« dest/dossier/... ») — on mémorise
// les dossiers en cours et on retrouve le préfixe le plus spécifique.

/** @type {Map<string, {pairPseudo: string, nom: string, at: number}>} */
const groupesDossier = new Map();

function cleGroupe(pairPseudo, nom) {
  return `${pairPseudo}|${nom}`;
}

function enregistrerGroupe(pairPseudo, nom) {
  if (!pairPseudo || !nom) return;
  groupesDossier.set(cleGroupe(pairPseudo, nom), {
    pairPseudo,
    nom,
    at: Date.now(),
  });
}

function groupePour(pairPseudo, nomFichier) {
  let meilleur = "";
  for (const g of groupesDossier.values()) {
    if (g.pairPseudo !== pairPseudo) continue;
    if (
      nomFichier.startsWith(`${g.nom}/`) &&
      g.nom.length > meilleur.length
    ) {
      meilleur = g.nom;
    }
  }
  return meilleur;
}

function oublierGroupe(pairPseudo, nom) {
  groupesDossier.delete(cleGroupe(pairPseudo, nom));
}

/**
 * Horloge légère (1 Hz) pour recalculer les débits qui vieillissent.
 * Elle s'arrête quand l'onglet est masqué.
 */
export const horlogeDebit = readable(Date.now(), (set) => {
  const id = setInterval(() => {
    if (typeof document === "undefined" || !document.hidden) set(Date.now());
  }, 1000);
  return () => clearInterval(id);
});

/**
 * Débit réseau instantané (octets/s), séparé envoi / réception.
 * Un transfert dont la dernière mesure date de plus de 4 s est ignoré
 * (réseau coupé, pair muet, etc.).
 */
export const debitReseau = derived(
  [transferts, horlogeDebit],
  ([$t, $now]) => {
    let envoi = 0;
    let reception = 0;
    for (const t of $t.actifs) {
      if (t.etat === "pause") continue;
      const v = t.vitesse_bps || 0;
      if (v <= 0) continue;
      if ($now - (t.mesureAt || 0) > 4000) continue;
      if (t.sens === "reception") reception += v;
      else envoi += v;
    }
    return { envoi, reception, total: envoi + reception };
  }
);

/**
 * Statistiques de la session courante (depuis l'ouverture de l'app).
 * Elles sont alimentées uniquement par les événements réels du backend :
 * - `envoye` / `recu` : somme des octets effectivement progressés ;
 * - `pic` : vitesse lissée maximale observée sur un transfert ;
 * - `termines` / `echecs` : transferts sortis de la file ;
 * - `dureeTotale` / `nbDurees` : moyenne des durées des transferts finis.
 *
 * Aucune valeur n'est simulée : sans événement, les compteurs restent à 0.
 */
export const statsSession = writable({
  depuis: Date.now(),
  envoye: 0,
  recu: 0,
  pic: 0,
  termines: 0,
  echecs: 0,
  dureeTotale: 0,
  nbDurees: 0,
});

/** Remet les statistiques de session à zéro. */
export function resetStatsSession() {
  statsSession.set({
    depuis: Date.now(),
    envoye: 0,
    recu: 0,
    pic: 0,
    termines: 0,
    echecs: 0,
    dureeTotale: 0,
    nbDurees: 0,
  });
}

// ════════════════════════════════════════════════════════════
// Actions sur la liste
// ════════════════════════════════════════════════════════════

/**
 * Met à jour la liste des transferts actifs.
 * @param {(actifs: import('../types.js').TransfertUI[]) => import('../types.js').TransfertUI[]} fn
 */
export function updateActifs(fn) {
  transferts.update((t) => ({ ...t, actifs: fn(t.actifs) }));
}

/**
 * Met à jour la liste des transferts terminés (avec persistance).
 * @param {(termines: import('../types.js').TransfertUI[]) => import('../types.js').TransfertUI[]} fn
 */
export function updateTermines(fn) {
  transferts.update((t) => {
    const nv = fn(t.termines).slice(0, MAX_TERMINES);
    persisterTermines(nv);
    return { ...t, termines: nv };
  });
}

/**
 * Ajoute ou met à jour un transfert actif.
 * @param {import('../types.js').TransfertUI} transfert
 */
export function upsertTransfertActif(transfert) {
  updateActifs((list) => {
    const idx = list.findIndex(
      (t) => t.nom === transfert.nom && t.pair_pseudo === transfert.pair_pseudo
    );
    if (idx >= 0) {
      const copie = [...list];
      copie[idx] = { ...copie[idx], ...transfert };
      return copie;
    }
    return [...list, { uid: nouvelUid(), ...transfert }];
  });
}

/**
 * Met à jour la progression d'un transfert actif.
 * Si le transfert n'existe pas, il est créé.
 * @param {import('../types.js').Progression} prog
 */
export function majProgression(prog) {
  let deltaSession = 0;
  let vitesseSession = 0;

  // Repère le dossier en cours avant de retirer son placeholder, et
  // mémorise son préfixe pour les fichiers suivants.
  const actifsAvant = get(transferts).actifs;
  const dossierAttente = actifsAvant.find(
    (t) =>
      t.estDossier &&
      t.placeholder &&
      t.pair_pseudo === prog.pair_pseudo &&
      prog.nom.startsWith(`${t.nom}/`)
  );
  if (dossierAttente) {
    enregistrerGroupe(dossierAttente.pair_pseudo, dossierAttente.nom);
  }
  const groupeAttribue =
    dossierAttente?.nom || groupePour(prog.pair_pseudo, prog.nom);

  updateActifs((list) => {
    // Un dossier en attente est un simple placeholder : dès que ses
    // fichiers commencent à progresser, on le remplace par les vraies
    // lignes (« mon-dossier/fichier.ext »).
    const base = list.filter((t) => t !== dossierAttente);
    const idx = base.findIndex(
      (t) => t.nom === prog.nom && t.pair_pseudo === prog.pair_pseudo
    );
    const now = Date.now();
    const prev = idx >= 0 ? base[idx] : null;
    const etatActuel = prev ? prev.etat : "actif";
    const enPause = etatActuel === "pause";

    // Débit instantané lissé : delta d'octets / delta de temps.
    let vitesse = prev?.vitesse_bps || 0;
    if (prev && !enPause) {
      const dt = (now - (prev.mesureAt || now)) / 1000;
      const dv = prog.envoye - (prev.envoye || 0);
      if (dv < 0) {
        vitesse = 0;
      } else if (dt > 0.02) {
        const instantane = dv / dt;
        vitesse = prev.vitesse_bps
          ? prev.vitesse_bps * 0.5 + instantane * 0.5
          : instantane;
      }
    }

    // Octets réellement transférés depuis la dernière mesure (pour les
    // statistiques de session). Les reprises repartant de zéro sont
    // comptées comme de nouveaux octets envoyés.
    deltaSession = Math.max(0, prog.envoye - (prev?.envoye || 0));
    vitesseSession = enPause ? 0 : vitesse;

    const item = {
      uid: prev?.uid || nouvelUid(),
      nom: prog.nom,
      envoye: prog.envoye,
      total: prog.total,
      pair_pseudo: prog.pair_pseudo,
      sens: prog.sens,
      etat: etatActuel,
      vitesse_bps: enPause ? 0 : vitesse,
      mesureAt: now,
      startedAt: prev?.startedAt || now,
      placeholder: false,
      // Conserve le regroupement dossier pour l'arborescence dépliable.
      groupe: groupeAttribue || prev?.groupe || "",
    };
    if (idx >= 0) {
      const copie = [...base];
      copie[idx] = { ...copie[idx], ...item };
      return copie;
    }
    return [...base, item];
  });

  if (deltaSession > 0 || vitesseSession > 0) {
    statsSession.update((s) => {
      const nv = { ...s };
      if (deltaSession > 0) {
        if (prog.sens === "reception") nv.recu += deltaSession;
        else nv.envoye += deltaSession;
      }
      if (vitesseSession > nv.pic) nv.pic = vitesseSession;
      return nv;
    });
  }
}

/**
 * Marque un transfert comme terminé (le déplace de actifs vers terminés).
 * @param {string} nom
 * @param {string} pair_pseudo
 * @param {"termine" | "annule"} etatFinal
 */
export function terminerTransfert(
  nom,
  pair_pseudo,
  etatFinal = "termine",
  extra = {}
) {
  let transfere = null;
  updateActifs((list) => {
    const idx = list.findIndex(
      (t) => t.nom === nom && t.pair_pseudo === pair_pseudo
    );
    if (idx >= 0) {
      // ⚡ ok = true seulement si l'état final est "termine"
      transfere = {
        ...list[idx],
        ...extra,
        uid: list[idx].uid || nouvelUid(),
        etat: etatFinal,
        ok: etatFinal === "termine",
        at: Date.now(),
        vitesse_bps: 0,
      };
      return list.filter((_, i) => i !== idx);
    }
    return list;
  });
  if (transfere) {
    updateTermines((list) => [transfere, ...list]);
    statsSession.update((s) => {
      const duree = transfere.startedAt
        ? Math.max(0, (transfere.at - transfere.startedAt) / 1000)
        : null;
      return {
        ...s,
        termines: s.termines + (etatFinal === "termine" ? 1 : 0),
        echecs: s.echecs + (etatFinal === "termine" ? 0 : 1),
        dureeTotale: duree == null ? s.dureeTotale : s.dureeTotale + duree,
        nbDurees: duree == null ? s.nbDurees : s.nbDurees + 1,
      };
    });
  }
  // Un envoi de dossier est terminé : plus besoin de mémoriser son
  // préfixe de regroupement.
  oublierGroupe(pair_pseudo, nom);
}

/**
 * Met un transfert actif en pause.
 * @param {string} nom
 * @param {string} pair_pseudo
 */
export function mettreEnPause(nom, pair_pseudo) {
  updateActifs((list) =>
    list.map((t) =>
      t.nom === nom && t.pair_pseudo === pair_pseudo
        ? { ...t, etat: "pause", vitesse_bps: 0, mesureAt: Date.now() }
        : t
    )
  );
}

/**
 * Reprend un transfert en pause.
 * @param {string} nom
 * @param {string} pair_pseudo
 */
export function reprendreTransfert(nom, pair_pseudo) {
  updateActifs((list) =>
    list.map((t) =>
      t.nom === nom && t.pair_pseudo === pair_pseudo
        ? { ...t, etat: "actif", vitesse_bps: 0, mesureAt: Date.now() }
        : t
    )
  );
}

/**
 * Vide tous les transferts (actifs + terminés).
 */
export function viderTransferts() {
  try {
    localStorage.removeItem(CLE_LOCALSTORAGE);
  } catch {}
  groupesDossier.clear();
  transferts.set({ actifs: [], termines: [] });
  resetStatsSession();
}

// ════════════════════════════════════════════════════════════
// Actions backend (pause/reprise/annulation)
// ════════════════════════════════════════════════════════════

/**
 * Demande la pause d'un transfert au backend.
 * @param {string} [pair_id]
 * @param {string} nom
 * @returns {Promise<void>}
 */
export async function pause(pair_id, nom) {
  await tauri.fichiers.pause(pair_id, nom);
}

/**
 * Demande la reprise d'un transfert au backend.
 * @param {string} [pair_id]
 * @param {string} nom
 * @returns {Promise<void>}
 */
export async function reprendre(pair_id, nom) {
  await tauri.fichiers.reprendre(pair_id, nom);
}

/**
 * Demande l'annulation d'un transfert au backend.
 * @param {string} [pair_id]
 * @param {string} nom
 * @returns {Promise<void>}
 */
export async function annuler(pair_id, nom) {
  await tauri.fichiers.annuler(pair_id, nom);
}
