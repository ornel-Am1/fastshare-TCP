//! Wrapper typé autour de `invoke()` de Tauri.
//!
//! Toutes les commandes backend sont exposées ici avec :
//! - des types JSDoc (pour l'autocomplétion et la vérification),
//! - une gestion d'erreur uniforme : les `AppError` du backend sont
//!   converties en `TauriError` (objet avec `code` et `message`).
//!
//! Les vues importent `tauri.comptes.lister()` plutôt que d'appeler
//! `invoke("comptes_lister")` directement. Cela permet de :
//! - changer le nom d'une commande backend sans toucher aux vues,
//! - matcher sur `err.code` au lieu de parser des strings,
//! - tester en mockant `tauri.js`.

import { invoke } from "@tauri-apps/api/core";

// ════════════════════════════════════════════════════════════
// Erreur typée
// ════════════════════════════════════════════════════════════

/**
 * Erreur renvoyée par une commande Tauri.
 * @typedef {{ code: string, message: string }} TauriError
 */

/**
 * Codes d'erreur connus (miroir de `erreurs.rs`).
 * @readonly
 * @enum {string}
 */
export const Codes = Object.freeze({
  AUCUN_COMPTE: "AUCUN_COMPTE",
  COMPTE_INTROUVABLE: "COMPTE_INTROUVABLE",
  MDP_INVALIDE: "MDP_INVALIDE",
  SESSION_ABSENTE: "SESSION_ABSENTE",
  SESSION_INTROUVABLE: "SESSION_INTROUVABLE",
  PAIR_INTROUVABLE: "PAIR_INTROUVABLE",
  PAIR_INCONNU: "PAIR_INCONNU",
  DEJA_CONNECTE: "DEJA_CONNECTE",
  NAS_NON_ACCORDE: "NAS_NON_ACCORDE",
  TRANSFERT_NON_ACCORDE: "TRANSFERT_NON_ACCORDE",
  CHEMIN_INVALIDE: "CHEMIN_INVALIDE",
  FICHIER_INTROUVABLE: "FICHIER_INTROUVABLE",
  TRANSFERT_INTROUVABLE: "TRANSFERT_INTROUVABLE",
  TIMEOUT: "TIMEOUT",
  ERREUR_INTERNE: "ERREUR_INTERNE",
  NON_IMPLEMENTE: "NON_IMPLEMENTE",
});

/**
 * Normalise une erreur Tauri (qui peut être une string, un objet
 * `{code, message}`, ou une exception JS) en `TauriError`.
 * @param {unknown} e
 * @returns {TauriError}
 */
export function normaliserErreur(e) {
  if (e && typeof e === "object" && "code" in e && "message" in e) {
    return { code: String(e.code), message: String(e.message) };
  }
  if (typeof e === "string") {
    // Tauri peut renvoyer la string brute si la commande n'existe pas
    return { code: "ERREUR_INTERNE", message: e };
  }
  if (e instanceof Error) {
    return { code: "ERREUR_INTERNE", message: e.message };
  }
  return { code: "ERREUR_INTERNE", message: String(e) };
}

// ════════════════════════════════════════════════════════════
// Helper interne
// ════════════════════════════════════════════════════════════

/**
 * Appelle une commande Tauri et normalise les erreurs.
 * @template T
 * @param {string} cmd
 * @param {Record<string, unknown>} [args]
 * @returns {Promise<T>}
 */
async function appel(cmd, args) {
  try {
    return await invoke(cmd, args);
  } catch (e) {
    throw normaliserErreur(e);
  }
}

// ════════════════════════════════════════════════════════════
// Types (JSDoc)
// ════════════════════════════════════════════════════════════

/**
 * @typedef {Object} CompteInfo
 * @property {string} pseudo
 * @property {string} account_id
 * @property {string} device_id
 */

/**
 * @typedef {Object} CompteListe
 * @property {string} pseudo
 * @property {string} account_id
 * @property {string} device_id
 * @property {string} chemin
 * @property {boolean} est_valide
 */

/**
 * @typedef {Object} Pair
 * @property {string} pseudo
 * @property {string} account_id
 * @property {string} device_id
 * @property {string} adresse
 */

/**
 * @typedef {Object} Offres
 * @property {boolean} nas
 * @property {boolean} transfert
 */

/**
 * @typedef {Object} SessionInfo
 * @property {string} pair_pseudo
 * @property {string} pair_account_id
 * @property {string} pair_device_id
 * @property {Offres} je_donne
 * @property {Offres} il_donne
 */

/**
 * @typedef {Object} SessionActive
 * @property {string} account_id
 * @property {string} device_id
 * @property {string} pseudo
 */

/**
 * @typedef {Object} Statut
 * @property {boolean} compte_charge
 * @property {boolean} serveur_actif
 * @property {boolean} visibilite_active
 * @property {boolean} session_active
 */

/**
 * @typedef {Object} EntreeHist
 * @property {string} id
 * @property {string} date
 * @property {string} date_key
 * @property {string} type
 * @property {string} icon
 * @property {string} nom
 * @property {string} taille
 * @property {string} pair
 * @property {string} integrite
 */

/**
 * @typedef {Object} Benchmark
 * @property {number} lecture_mbs
 * @property {number} ecriture_mbs
 */

// ════════════════════════════════════════════════════════════
// API groupée par domaine
// ════════════════════════════════════════════════════════════

export const comptes = {
  /**
   * @param {string} pseudo
   * @returns {Promise<CompteInfo>}
   */
  creer: (pseudo) => appel("compte_creer", { pseudo }),

  /**
   * @param {string} chemin
   * @returns {Promise<CompteInfo>}
   */
  charger: (chemin) => appel("compte_charger", { chemin }),

  /**
   * @returns {Promise<CompteListe[]>}
   */
  lister: () => appel("comptes_lister"),

  /**
   * @returns {Promise<CompteInfo>}
   */
  info: () => appel("compte_info"),

  /**
   * @returns {Promise<void>}
   */
  logout: () => appel("logout"),
};

export const visibilite = {
  /**
   * @param {number} duree_s
   * @returns {Promise<Pair[]>}
   */
  scanner: (duree_s = 3) => appel("scanner", { duree_s }),

  /**
   * @returns {Promise<boolean>}
   */
  statut: () => appel("visibilite_statut"),
};

export const sessions = {
  /**
   * @param {string} [account_id]
   * @param {string} [device_id]
   * @param {string} [intent]
   * @returns {Promise<void>}
   */
  ouvrir: (account_id, device_id, intent) =>
    appel("session_ouvrir", { account_id, device_id, intent }),

  /**
   * @param {string} [pair_id]
   * @returns {Promise<void>}
   */
  fermer: (pair_id) => appel("session_fermer", { pair_id }),
  fermerToutes: () => appel("sessions_fermer_toutes"),

  /**
   * @param {string} [pair_id]
   * @returns {Promise<SessionInfo | null>}
   */
  info: (pair_id) => appel("session_info", { pair_id }),

  /**
   * @param {string} [pair_id]
   * @returns {Promise<SessionInfo | null>}
   */
  actuelle: (pair_id) => appel("session_actuelle", { pair_id }),

  /**
   * @returns {Promise<SessionActive[]>}
   */
  actives: () => appel("sessions_actives"),

  /**
   * @param {string} [pair_id]
   * @param {string} id
   * @param {string} contenu
   * @returns {Promise<void>}
   */
  envoyer_texte: (pair_id, id, contenu) =>
    appel("envoyer_texte", { pair_id, id, contenu }),

  /**
   * @param {string} [pair_id]
   * @param {string} id
   * @returns {Promise<void>}
   */
  supprimer_texte: (pair_id, id) => appel("supprimer_texte", { pair_id, id }),

  /**
   * @returns {Promise<Statut>}
   */
  statut: () => appel("statut"),
};

export const permissions = {
  /**
   * @param {string} [pair_id]
   * @param {boolean} actif
   * @returns {Promise<void>}
   */
  share_nas: (pair_id, actif) => appel("share_nas", { pair_id, actif }),

  /**
   * @param {string} [pair_id]
   * @param {boolean} actif
   * @returns {Promise<void>}
   */
  share_transfert: (pair_id, actif) =>
    appel("share_transfert", { pair_id, actif }),

  /**
   * @param {string} [pair_id]
   * @param {string} intent
   * @returns {Promise<void>}
   */
  demander: (pair_id, intent) =>
    appel("session_demander_perm", { pair_id, intent }),
};

export const nas = {
  /** @returns {Promise<{mode:string, expose_all:boolean, exposed:string[]}>} */
  getExposure: () => appel("nas_get_exposure"),
  /** @param {string} mode */
  setMode: (mode) => appel("nas_set_mode", { mode }),
  /** @param {boolean} expose_all */
  setExposeAll: (expose_all) => appel("nas_set_expose_all", { expose_all }),
  /** @param {string} chemin @param {boolean} exposed */
  setPathExposed: (chemin, exposed) => appel("nas_set_path_exposed", { chemin, exposed }),
  /** @param {string} chemin */
  lsLocal: (chemin = "/") => appel("nas_ls_local", { chemin }),
};

export const fichiers = {
  /**
   * @param {string} [pair_id]
   * @param {string} chemin
   * @returns {Promise<void>}
   */
  ls: (pair_id, chemin) => appel("ls_distant", { pair_id, chemin }),

  /**
   * @param {string} [pair_id]
   * @param {string} chemin
   * @param {string} [dest]
   * @returns {Promise<void>}
   */
  get: (pair_id, chemin, dest = "") =>
    appel("get_fichier", { pair_id, chemin, dest }),

  /**
   * @param {string} [pair_id]
   * @param {string} chemin
   * @returns {Promise<void>}
   */
  get_dossier: (pair_id, chemin) => appel("get_dossier", { pair_id, chemin }),

  /**
   * @param {string} [pair_id]
   * @param {string} chemin
   * @returns {Promise<void>}
   */
  envoyer: (pair_id, chemin) => appel("envoyer_path", { pair_id, chemin }),

  /**
   * @param {string} [pair_id]
   * @param {string} chemin
   * @returns {Promise<void>}
   */
  envoyer_fichier: (pair_id, chemin) =>
    appel("envoyer_fichier", { pair_id, chemin }),

  /**
   * @param {string} [pair_id]
   * @param {string} chemin
   * @returns {Promise<void>}
   */
  envoyer_dossier: (pair_id, chemin) =>
    appel("envoyer_dossier", { pair_id, chemin }),

  /**
   * @param {string} [pair_id]
   * @param {string} chemin
   * @param {string} chemin_distant
   * @returns {Promise<void>}
   */
  envoyer_vers: (pair_id, chemin, chemin_distant) =>
    appel("envoyer_fichier_vers", { pair_id, chemin, chemin_distant }),

  /**
   * @param {string} [pair_id]
   * @param {string} chemin
   * @param {string} chemin_distant
   * @returns {Promise<void>}
   */
  envoyer_dossier_vers: (pair_id, chemin, chemin_distant) =>
    appel("envoyer_dossier_vers", { pair_id, chemin, chemin_distant }),

  /**
   * Liste récursivement un dossier local (pour la sélection partielle).
   * @param {string} chemin
   * @returns {Promise<import('./types.js').EntreeLocale[]>}
   */
  lister_arborescence: (chemin) =>
    appel("lister_arborescence", { chemin }),

  /**
   * @param {string} [pair_id]
   * @param {string} op
   * @param {string} chemin
   * @param {string} [arg]
   * @returns {Promise<void>}
   */
  fs_op: (pair_id, op, chemin, arg = "") =>
    appel("fs_op", { pair_id, op, chemin, arg }),

  /**
   * @param {string} [pair_id]
   * @param {string} nom
   * @returns {Promise<void>}
   */
  pause: (pair_id, nom) => appel("pause_transfert", { pair_id, nom }),

  /**
   * @param {string} [pair_id]
   * @param {string} nom
   * @returns {Promise<void>}
   */
  reprendre: (pair_id, nom) => appel("reprendre_transfert", { pair_id, nom }),

  /**
   * @param {string} [pair_id]
   * @param {string} nom
   * @returns {Promise<void>}
   */
  annuler: (pair_id, nom) => appel("annuler_transfert", { pair_id, nom }),

  /**
   * @returns {Promise<string>}
   */
  dossier_reception: () => appel("dossier_reception"),

  /**
   * @param {string} chemin
   * @returns {Promise<boolean>}
   */
  est_dossier: (chemin) => appel("path_is_dir", { chemin }),

  /**
   * @param {string} chemin
   * @returns {Promise<void>}
   */
  ouvrir_dossier: (chemin) => appel("ouvrir_dossier", { chemin }),

  /**
   * @param {string} chemin
   * @returns {Promise<void>}
   */
  ouvrir_fichier: (chemin) => appel("ouvrir_fichier", { chemin }),

  /**
   * Ouvre un dialogue de sélection de fichiers.
   * @returns {Promise<string[]>}
   */
  pick_files: async () => {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const result = await open({ multiple: true });
    if (!result) return [];
    return Array.isArray(result) ? result : [result];
  },

  /**
   * Ouvre un dialogue de sélection de dossier.
   * @returns {Promise<string | null>}
   */
  pick_folder: async () => {
    const { open } = await import("@tauri-apps/plugin-dialog");
    return open({ directory: true, multiple: false });
  },
};

export const settings = {
  /**
   * @returns {Promise<Record<string, unknown>>}
   */
  charger: () => appel("settings_load"),

  /**
   * @param {Record<string, unknown>} config
   * @returns {Promise<void>}
   */
  sauvegarder: (config) => appel("settings_save", { config }),

  /**
   * @returns {Promise<void>}
   */
  reset: () => appel("settings_reset"),
};

export const benchmark = {
  /**
   * @returns {Promise<Benchmark>}
   */
  lancer: () => appel("lancer_benchmark"),

  /**
   * @param {number} [taille_mo]
   * @returns {Promise<number>}
   */
  rafale: (taille_mo = 10) =>
    appel("lancer_benchmark_rafale", { tailleMo: taille_mo }),
};

export const historique = {
  /**
   * @returns {Promise<EntreeHist[]>}
   */
  lister: () => appel("historique_lister"),

  /**
   * Supprime définitivement l'historique persistant.
   * @returns {Promise<void>}
   */
  vider: () => appel("historique_vider"),
};

export const notifications = {
  /**
   * @returns {Promise<unknown[]>}
   */
  lister: () => appel("notifications_lister"),
};

export const link = {
  /**
   * @param {string} account_id
   * @returns {Promise<void>}
   */
  demander: (account_id) => appel("link_demander", { account_id }),

  /**
   * @returns {Promise<void>}
   */
  accepter: () => appel("link_accepter"),

  /**
   * @returns {Promise<void>}
   */
  refuser: () => appel("link_refuser"),
};

export const connection = {
  /**
   * @param {string} conn_id
   * @returns {Promise<void>}
   */
  accepter: (conn_id) => appel("connection_accepter", { conn_id }),

  /**
   * @param {string} conn_id
   * @returns {Promise<void>}
   */
  refuser: (conn_id) => appel("connection_refuser", { conn_id }),
};

// ════════════════════════════════════════════════════════════
// Objet `tauri` groupé (pour import unique)
// ════════════════════════════════════════════════════════════

/**
 * Objet groupé exposant toutes les commandes Tauri par domaine.
 * Permet d'écrire `import { tauri } from "$lib/tauri.js"` puis
 * `tauri.comptes.lister()`.
 */
export const tauri = {
  comptes,
  visibilite,
  sessions,
  permissions,
  nas,
  fichiers,
  settings,
  benchmark,
  historique,
  notifications,
  link,
  connection,
};
