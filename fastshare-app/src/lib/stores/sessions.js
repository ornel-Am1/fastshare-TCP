//! Store des sessions actives.
//!
//! Ce store gère :
//! - la liste des sessions actives (`sessions`),
//! - les informations détaillées de la session courante (`sessionCourante`),
//! - le statut global (`statut`),
//! - les actions d'ouverture/fermeture/envoi de texte.
//!
//! Il s'appuie sur `pairs.js` pour retrouver la paire active.

import { writable, derived, get } from "svelte/store";
import { tauri } from "../tauri.js";
import { pairsConnectes, pairActif, setPairEtat } from "./pairs.js";

// ════════════════════════════════════════════════════════════
// Stores
// ════════════════════════════════════════════════════════════

/**
 * Liste des sessions actives (miroir de `sessions_actives`).
 * @type {import('svelte/store').Writable<import('../types.js').SessionActive[]>}
 */
export const sessions = writable([]);

/**
 * Informations détaillées de la session courante.
 * @type {import('svelte/store').Writable<import('../types.js').SessionInfo | null>}
 */
export const sessionCourante = writable(null);

/**
 * Statut global de l'application.
 * @type {import('svelte/store').Writable<import('../types.js').Statut>}
 */
export const statut = writable({
  compte_charge: false,
  serveur_actif: false,
  visibilite_active: false,
  session_active: false,
});

/**
 * `true` pendant l'ouverture d'une session.
 * @type {import('svelte/store').Writable<boolean>}
 */
export const ouvertureEnCours = writable(false);

// ════════════════════════════════════════════════════════════
// Dérivés
// ════════════════════════════════════════════════════════════

/**
 * Nombre de sessions actives.
 */
export const nbSessions = derived(sessions, ($s) => $s.length);

/**
 * `true` si au moins une session est ouverte.
 */
export const aSession = derived(sessions, ($s) => $s.length > 0);

// ════════════════════════════════════════════════════════════
// Actions
// ════════════════════════════════════════════════════════════

/**
 * Ouvre une session vers une paire.
 * @param {string} account_id
 * @param {string} [device_id]
 * @param {string} [intent]
 * @returns {Promise<void>}
 */
export async function ouvrirSession(account_id, device_id, intent = "transfert") {
  ouvertureEnCours.set(true);
  try {
    await tauri.sessions.ouvrir(account_id, device_id, intent);
  } finally {
    ouvertureEnCours.set(false);
  }
}

/**
 * Ferme une session.
 * @param {string} [pair_id]
 * @returns {Promise<void>}
 */
export async function fermerSession(pair_id) {
  await tauri.sessions.fermer(pair_id);
  const actif = get(pairActif);
  if (actif && actif.id === pair_id) {
    setPairEtat(actif.id, "disconnected");
  }
}

/**
 * Récupère les informations d'une session.
 * @param {string} [pair_id]
 * @returns {Promise<import('../types.js').SessionInfo | null>}
 */
export async function infosSession(pair_id) {
  const info = await tauri.sessions.info(pair_id);
  sessionCourante.set(info);
  return info;
}

/**
 * Envoie un message texte dans une session.
 * @param {string} [pair_id]
 * @param {string} contenu
 * @returns {Promise<void>}
 */
export async function envoyerTexte(pair_id, contenu) {
  const id = crypto.randomUUID ? crypto.randomUUID() : String(Date.now());
  await tauri.sessions.envoyer_texte(pair_id, id, contenu);
}

/**
 * Supprime un message texte.
 * @param {string} [pair_id]
 * @param {string} id
 * @returns {Promise<void>}
 */
export async function supprimerTexte(pair_id, id) {
  await tauri.sessions.supprimer_texte(pair_id, id);
}

/**
 * Rafraîchit le statut global.
 * @returns {Promise<import('../types.js').Statut>}
 */
export async function rafraichirStatut() {
  try {
    const s = await tauri.sessions.statut();
    statut.set(s);
    return s;
  } catch (e) {
    console.warn("[sessions] statut :", e);
    return get(statut);
  }
}

/**
 * Rafraîchit la liste des sessions actives (polling).
 * @returns {Promise<import('../types.js').SessionActive[]>}
 */
export async function rafraichirSessionsActives() {
  try {
    const list = await tauri.sessions.actives();
    sessions.set(list || []);
    pairsConnectes.set(list || []);
    return list || [];
  } catch (e) {
    console.warn("[sessions] actives :", e);
    return [];
  }
}

/**
 * Vide le store (logout).
 */
export function viderSessions() {
  sessions.set([]);
  sessionCourante.set(null);
  statut.set({
    compte_charge: false,
    serveur_actif: false,
    visibilite_active: false,
    session_active: false,
  });
}
