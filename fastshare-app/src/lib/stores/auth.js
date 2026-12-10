//! Store d'authentification : compte courant, chargement, déconnexion.
//!
//! Source de vérité côté frontend : `moi` (le compte courant) et
//! `compteCharge` (booléen qui pilote l'affichage de `SelectionCompte`
//! vs l'app shell).
//!
//! Le backend reste la source de vérité ultime (via `EtatApp`), mais
//! ce store évite de redemander `compte_info()` à chaque rendu.

import { writable, get } from "svelte/store";
import { tauri, Codes } from "../tauri.js";
import { toast } from "./ui.js";

// ════════════════════════════════════════════════════════════
// Stores
// ════════════════════════════════════════════════════════════

/**
 * Compte courant. `pseudo = ""` si aucun compte chargé.
 * @type {import('svelte/store').Writable<import('../types.js').CompteInfo & { port?: number }>}
 */
export const moi = writable({
  pseudo: "",
  account_id: "",
  device_id: "",
  port: 8443,
});

/**
 * `true` dès qu'un compte est chargé. Pilote l'affichage :
 * - `false` → `SelectionCompte.svelte`
 * - `true`  → `AppShell.svelte` (Rail, TopBar, Sidebar, vues)
 * @type {import('svelte/store').Writable<boolean>}
 */
export const compteCharge = writable(false);

// ════════════════════════════════════════════════════════════
// Actions
// ════════════════════════════════════════════════════════════

/**
 * Charge un compte depuis un fichier `.trfcompte`.
 * Met à jour `moi` et `compteCharge` en cas de succès.
 *
 * @param {string} chemin
 * @returns {Promise<import('../types.js').CompteInfo>}
 * @throws {import('../types.js').TauriError}
 */
export async function chargerCompte(chemin) {
  const info = await tauri.comptes.charger(chemin);
  moi.set({ ...info, port: 8443 });
  compteCharge.set(true);
  return info;
}

/**
 * Crée un nouveau compte.
 *
 * @param {string} pseudo
 * @returns {Promise<import('../types.js').CompteInfo>}
 * @throws {import('../types.js').TauriError}
 */
export async function creerCompte(pseudo) {
  const info = await tauri.comptes.creer(pseudo);
  moi.set({ ...info, port: 8443 });
  compteCharge.set(true);
  return info;
}

/**
 * Tente de restaurer le compte depuis le backend (au démarrage).
 * Si un compte est déjà chargé (via `compte_info`), on met à jour
 * `moi` et `compteCharge`. Sinon, on laisse `compteCharge = false`.
 *
 * @returns {Promise<boolean>} true si un compte a été restauré
 */
export async function restaurerCompte() {
  try {
    const info = await tauri.comptes.info();
    moi.set({ ...info, port: 8443 });
    compteCharge.set(true);
    return true;
  } catch (e) {
    // AUCUN_COMPTE est normal au premier lancement
    if (e.code !== Codes.AUCUN_COMPTE) {
      console.warn("[auth] restauration échouée :", e);
    }
    compteCharge.set(false);
    return false;
  }
}

/**
 * Déconnecte le compte courant.
 * - Appelle `logout` côté backend (ferme les sessions, stoppe le serveur).
 * - Réinitialise `moi` et `compteCharge`.
 * - Affiche un toast.
 *
 * @returns {Promise<void>}
 */
export async function deconnecter() {
  try {
    await tauri.comptes.logout();
  } catch (e) {
    console.warn("[auth] logout backend :", e);
  }
  moi.set({ pseudo: "", account_id: "", device_id: "", port: 8443 });
  compteCharge.set(false);
  toast("Déconnecté", "À bientôt !", "info");
}

/**
 * Vrai si un compte est actuellement chargé (lecture synchrone).
 * @returns {boolean}
 */
export function estConnecte() {
  return get(compteCharge);
}
