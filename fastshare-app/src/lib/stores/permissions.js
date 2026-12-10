//! Store des permissions par paire.
//!
//! **Logique actuelle** : toutes les permissions sont accordées dès
//! la connexion (`nas: true, transfert: true`). Ce store permet
//! seulement de **révoquer** une permission si l'utilisateur le
//! souhaite (réciprocité, confidentialité).
//!
//! Il n'y a **pas** de flux « demander une permission » : la commande
//! `session_demander_perm` est un no-op côté backend.

import { writable, get } from "svelte/store";
import { tauri } from "../tauri.js";

// ════════════════════════════════════════════════════════════
// Stores
// ════════════════════════════════════════════════════════════

/**
 * Permissions accordées par chaque paire (clé = device_id).
 * Valeur par défaut : `{ nas: true, transfert: true }`.
 * @type {import('svelte/store').Writable<Record<string, import('../types.js').Offres>>}
 */
export const permissionsByPair = writable({});

/**
 * Permissions que **nous** accordons à chaque paire (clé = device_id).
 * @type {import('svelte/store').Writable<Record<string, import('../types.js').Offres>>}
 */
export const mesPermissionsByPair = writable({});

// ════════════════════════════════════════════════════════════
// Constantes
// ════════════════════════════════════════════════════════════

/** Permissions par défaut : tout accordé. */
export const PERMS_DEFAUT = Object.freeze({ nas: true, transfert: true });

/** Permissions révoquées : rien accordé. */
export const PERMS_AUCUNE = Object.freeze({ nas: false, transfert: false });

// ════════════════════════════════════════════════════════════
// Lecture
// ════════════════════════════════════════════════════════════

/**
 * Récupère les permissions d'une paire (par défaut : tout accordé).
 * @param {string} deviceId
 * @returns {import('../types.js').Offres}
 */
export function permsDe(deviceId) {
  const m = get(permissionsByPair);
  return m[deviceId] || PERMS_DEFAUT;
}

/**
 * Récupère nos permissions pour une paire (par défaut : tout accordé).
 * @param {string} deviceId
 * @returns {import('../types.js').Offres}
 */
export function mesPermsDe(deviceId) {
  const m = get(mesPermissionsByPair);
  return m[deviceId] || PERMS_DEFAUT;
}

// ════════════════════════════════════════════════════════════
// Écriture
// ════════════════════════════════════════════════════════════

/**
 * Définit les permissions d'une paire (ce qu'elle nous accorde).
 * @param {string} deviceId
 * @param {import('../types.js').Offres} offres
 */
export function setPermissions(deviceId, offres) {
  permissionsByPair.update((m) => ({
    ...m,
    [deviceId]: { nas: !!offres.nas, transfert: !!offres.transfert },
  }));
}

/**
 * Définit nos permissions pour une paire (ce qu'on lui accorde).
 * @param {string} deviceId
 * @param {import('../types.js').Offres} offres
 */
export function setMesPermissions(deviceId, offres) {
  mesPermissionsByPair.update((m) => ({
    ...m,
    [deviceId]: { nas: !!offres.nas, transfert: !!offres.transfert },
  }));
}

/**
 * Révoque une permission (côté « je donne »).
 * Appelle le backend pour propager le changement.
 *
 * @param {string} [pair_id]
 * @param {"nas" | "transfert"} type
 * @param {boolean} actif
 * @returns {Promise<void>}
 */
export async function revoquer(pair_id, type, actif) {
  if (type === "nas") {
    await tauri.permissions.share_nas(pair_id, actif);
  } else if (type === "transfert") {
    await tauri.permissions.share_transfert(pair_id, actif);
  }
}

/**
 * Force les permissions à « tout accordé » pour une paire.
 * Utilisé à l'ouverture de session.
 * @param {string} deviceId
 */
export function forcerToutAccorde(deviceId) {
  setPermissions(deviceId, PERMS_DEFAUT);
  setMesPermissions(deviceId, PERMS_DEFAUT);
}

/**
 * Supprime les permissions d'une paire (session fermée).
 * @param {string} deviceId
 */
export function supprimerPermissions(deviceId) {
  permissionsByPair.update((m) => {
    const copy = { ...m };
    delete copy[deviceId];
    return copy;
  });
  mesPermissionsByPair.update((m) => {
    const copy = { ...m };
    delete copy[deviceId];
    return copy;
  });
}

/**
 * Vide tout (logout).
 */
export function viderPermissions() {
  permissionsByPair.set({});
  mesPermissionsByPair.set({});
}
