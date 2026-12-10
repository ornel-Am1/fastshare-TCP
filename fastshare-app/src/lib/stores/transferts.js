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

import { writable, derived } from "svelte/store";
import { tauri } from "../tauri.js";

// ════════════════════════════════════════════════════════════
// Persistance des transferts terminés
// ════════════════════════════════════════════════════════════

const CLE_LOCALSTORAGE = "fastshare_transferts_termines";
const MAX_TERMINES = 50;

/**
 * Charge les transferts terminés depuis localStorage.
 * @returns {import('../types.js').TransfertUI[]}
 */
function chargerTermines() {
  try {
    const raw = localStorage.getItem(CLE_LOCALSTORAGE);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : [];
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
    return [...list, transfert];
  });
}

/**
 * Met à jour la progression d'un transfert actif.
 * Si le transfert n'existe pas, il est créé.
 * @param {import('../types.js').Progression} prog
 */
export function majProgression(prog) {
  updateActifs((list) => {
    const idx = list.findIndex(
      (t) => t.nom === prog.nom && t.pair_pseudo === prog.pair_pseudo
    );
    const etatActuel = idx >= 0 ? list[idx].etat : "actif";
    const item = {
      nom: prog.nom,
      envoye: prog.envoye,
      total: prog.total,
      pair_pseudo: prog.pair_pseudo,
      sens: prog.sens,
      etat: etatActuel,
    };
    if (idx >= 0) {
      const copie = [...list];
      copie[idx] = { ...copie[idx], ...item };
      return copie;
    }
    return [...list, item];
  });
}

/**
 * Marque un transfert comme terminé (le déplace de actifs vers terminés).
 * @param {string} nom
 * @param {string} pair_pseudo
 * @param {"termine" | "annule"} etatFinal
 */
export function terminerTransfert(nom, pair_pseudo, etatFinal = "termine") {
  let transfere = null;
  updateActifs((list) => {
    const idx = list.findIndex(
      (t) => t.nom === nom && t.pair_pseudo === pair_pseudo
    );
    if (idx >= 0) {
      // ⚡ ok = true seulement si l'état final est "termine"
      transfere = {
        ...list[idx],
        etat: etatFinal,
        ok: etatFinal === "termine",
        at: Date.now(),
      };
      return list.filter((_, i) => i !== idx);
    }
    return list;
  });
  if (transfere) {
    updateTermines((list) => [transfere, ...list]);
  }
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
        ? { ...t, etat: "pause" }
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
        ? { ...t, etat: "actif" }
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
  transferts.set({ actifs: [], termines: [] });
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
