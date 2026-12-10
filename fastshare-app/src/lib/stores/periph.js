//! Store pour l'explorateur de fichiers distant (NAS).
//!
//! Gère l'état de navigation : chemin courant, entrées, loading, erreur,
//! et opérations FS en cours.

import { writable } from "svelte/store";

/** Chemin courant (virtuel). */
export const periphChemin = writable("/");

/** Entrées du dossier courant. */
export const periphEntrees = writable([]);

/** État de chargement. */
export const periphLoading = writable(false);

/** Message d'erreur (ou null). */
export const periphErreur = writable(null);

/** Opération FS en cours (ou null). */
export const periphOperation = writable(null);

/** Timer de l'opération en cours. */
let operationTimer = null;

/**
 * Démarre le suivi d'une opération FS.
 * @param {string} label
 */
export function demarrerOperation(label) {
  let elapsed = 0;
  periphOperation.set({ label, elapsed: 0 });
  if (operationTimer) clearInterval(operationTimer);
  operationTimer = setInterval(() => {
    elapsed += 1;
    periphOperation.set({ label, elapsed });
  }, 1000);
}

/**
 * Arrête le suivi de l'opération.
 */
export function arreterOperation() {
  if (operationTimer) { clearInterval(operationTimer); operationTimer = null; }
  periphOperation.set(null);
}


// ════════════════════════════════════════════════════════════
// Attente de réponse (auto-refresh)
// ════════════════════════════════════════════════════════════

let _resolveAttente = null;

/**
 * Enregistre un callback à appeler quand la réponse arrive.
 * @param {() => void} fn
 */
export function setResolveAttente(fn) {
  _resolveAttente = fn;
}

/**
 * Appelle le callback d'attente (déclenché par events.js sur liste_recue).
 */
export function resoudreAttente() {
  if (_resolveAttente) {
    const fn = _resolveAttente;
    _resolveAttente = null;
    fn();
  }
}
