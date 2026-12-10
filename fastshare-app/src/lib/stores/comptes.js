//! Store de la liste des comptes locaux (écran de sélection).
//!
//! Ce store gère :
//! - la liste des comptes trouvés dans `~/.fastshare/*.trfcompte`,
//! - le chargement/rafraîchissement,
//! - la sélection courante.
//!
//! Il ne gère **pas** le chargement d'un compte (voir `auth.js`).

import { writable, get } from "svelte/store";
import { tauri } from "../tauri.js";

// ════════════════════════════════════════════════════════════
// Stores
// ════════════════════════════════════════════════════════════

/**
 * Liste des comptes locaux.
 * @type {import('svelte/store').Writable<import('../types.js').CompteListe[]>}
 */
export const comptes = writable([]);

/**
 * Compte actuellement sélectionné (avant chargement).
 * @type {import('svelte/store').Writable<import('../types.js').CompteListe | null>}
 */
export const compteSelectionne = writable(null);

/**
 * `true` pendant le chargement de la liste.
 * @type {import('svelte/store').Writable<boolean>}
 */
export const chargementComptes = writable(false);

/**
 * Dernière erreur de chargement (ou `null`).
 * @type {import('svelte/store').Writable<string | null>}
 */
export const erreurComptes = writable(null);

// ════════════════════════════════════════════════════════════
// Actions
// ════════════════════════════════════════════════════════════

/**
 * Rafraîchit la liste des comptes.
 * Si un compte était sélectionné et existe toujours, il reste sélectionné.
 * Sinon, le premier compte de la liste est sélectionné.
 *
 * @returns {Promise<import('../types.js').CompteListe[]>}
 */
export async function rafraichirComptes() {
  chargementComptes.set(true);
  erreurComptes.set(null);
  try {
    const liste = await tauri.comptes.lister();
    comptes.set(liste || []);

    // Garder la sélection si possible
    const actuel = get(compteSelectionne);
    if (liste && liste.length > 0) {
      const existant = actuel && liste.find((c) => c.chemin === actuel.chemin);
      compteSelectionne.set(existant || liste[0]);
    } else {
      compteSelectionne.set(null);
    }
    return liste || [];
  } catch (e) {
    erreurComptes.set(e.message || String(e));
    comptes.set([]);
    compteSelectionne.set(null);
    return [];
  } finally {
    chargementComptes.set(false);
  }
}

/**
 * Sélectionne un compte.
 * @param {import('../types.js').CompteListe} compte
 */
export function selectionnerCompte(compte) {
  compteSelectionne.set(compte);
  erreurComptes.set(null);
}

/**
 * Désélectionne le compte courant.
 */
export function deselectionnerCompte() {
  compteSelectionne.set(null);
}

/**
 * Vide la liste (après logout).
 */
export function viderComptes() {
  comptes.set([]);
  compteSelectionne.set(null);
  erreurComptes.set(null);
}
