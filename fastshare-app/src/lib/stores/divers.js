//! Stores divers : historique UI, settings UI, onboarding, link.
//!
//! Ces stores sont des « fourre-tout » pour l'UI. Ils ne contiennent
//! pas de logique métier (qui vit dans le backend).

import { writable } from "svelte/store";

// ════════════════════════════════════════════════════════════
// Historique (UI)
// ════════════════════════════════════════════════════════════

/**
 * Entrées d'historique (chargées depuis le backend via
 * `historique.lister()`).
 * @type {import('svelte/store').Writable<import('../types.js').EntreeHist[]>}
 */
export const historique = writable([]);

/**
 * Filtre actif : "all" | "sent" | "received" | "failed".
 * @type {import('svelte/store').Writable<string>}
 */
export const histFilter = writable("all");

/**
 * Groupement : "date" | "pair" | "type".
 * @type {import('svelte/store').Writable<string>}
 */
export const histGrouping = writable("date");

/**
 * Disposition : "table" | "cards".
 * @type {import('svelte/store').Writable<string>}
 */
export const histLayout = writable("table");

// ════════════════════════════════════════════════════════════
// Onboarding
// ════════════════════════════════════════════════════════════

/**
 * Slide d'onboarding courante (0 = première).
 * @type {import('svelte/store').Writable<number>}
 */
export const onboardingSlide = writable(0);

// ════════════════════════════════════════════════════════════
// Link d'appareil
// ════════════════════════════════════════════════════════════

/**
 * Demande de link en cours (reçue).
 * @type {import('svelte/store').Writable<{pair_pseudo?: string, adresse?: string} | null>}
 */
export const linkRequest = writable(null);

/**
 * Link en attente (envoyée, pas encore acceptée).
 * @type {import('svelte/store').Writable<{pair_pseudo?: string, adresse?: string} | null>}
 */
export const linkEnAttente = writable(null);

// ════════════════════════════════════════════════════════════
// Settings (UI)
// ════════════════════════════════════════════════════════════

/** Valeurs par défaut des settings. */
export const DEFAULT_SETTINGS = {
  pseudo: "alice",
  reseau: { interface: "auto", confiance: "demander" },
  dossiers: { racine: "", reception: "" },
  transferts: { verifier_blake3: true, si_existe: "renommer", limite_vitesse: 0 },
  systeme: { demarrer_avec_os: false, notifications: "silencieuses" },
  avance: {
    port_tcp: 8443,
    port_udp: 54321,
    intervalle_annonce_s: 2,
    taille_chunks_mo: 4,
    canaux_paralleles: 4,
  },
};

/**
 * Settings courants.
 * @type {import('svelte/store').Writable<typeof DEFAULT_SETTINGS>}
 */
export const settings = writable(structuredClone(DEFAULT_SETTINGS));

/**
 * `true` si les settings ont été modifiés mais pas sauvegardés.
 * @type {import('svelte/store').Writable<boolean>}
 */
export const settingsDirty = writable(false);

// ════════════════════════════════════════════════════════════
// Alias pour compatibilité
// ════════════════════════════════════════════════════════════

// `logoutCleanup` est un alias de `deconnecter` (auth.js).
// On le redéfinit ici pour éviter un import circulaire.
export { deconnecter as logoutCleanup } from "./auth.js";
