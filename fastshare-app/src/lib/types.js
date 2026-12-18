//! Types JSDoc partagés entre le backend et le frontend.
//!
//! Ce fichier ne contient **aucun code exécutable** : uniquement des
//! typedefs JSDoc. Il sert de source unique de vérité pour les structures
//! échangées via `invoke()` (voir `tauri.js`).
//!
//! Utilisation dans les autres fichiers :
//! ```js
//! /** @typedef {import('./types.js').CompteInfo} CompteInfo */
//! ```
//!
//! Ou, si tu utilises `// @ts-check` en haut du fichier :
//! ```js
//! // @ts-check
//! /** @type {import('./types.js').CompteInfo[]} */
//! let comptes = [];
//! ```

// ════════════════════════════════════════════════════════════
// Erreurs
// ════════════════════════════════════════════════════════════

/**
 * Erreur renvoyée par une commande Tauri.
 * Miroir de `AppError` dans `erreurs.rs`.
 * @typedef {Object} TauriError
 * @property {string} code   Code stable (ex. "PAIR_INTROUVABLE")
 * @property {string} message Message lisible
 */

// ════════════════════════════════════════════════════════════
// Comptes
// ════════════════════════════════════════════════════════════

/**
 * Identité minimale d'un compte.
 * @typedef {Object} CompteInfo
 * @property {string} pseudo
 * @property {string} account_id  Hex 32 chars
 * @property {string} device_id   Hex 32 chars
 */

/**
 * Entrée de la liste des comptes locaux.
 * @typedef {Object} CompteListe
 * @property {string} pseudo
 * @property {string} account_id
 * @property {string} device_id
 * @property {string} chemin       Chemin absolu du .trfcompte
 * @property {boolean} est_valide  false si le header est illisible
 */

// ════════════════════════════════════════════════════════════
// Arborescence locale (sélection partielle avant envoi)
// ════════════════════════════════════════════════════════════

/**
 * Entrée d'un dossier local, renvoyée par `lister_arborescence`.
 * @typedef {Object} EntreeLocale
 * @property {string} chemin      Chemin absolu
 * @property {string} relatif     Chemin relatif à la racine (séparateur « / »)
 * @property {string} nom
 * @property {boolean} est_dossier
 * @property {number} taille
 */

// ════════════════════════════════════════════════════════════
// Paires (découverte réseau)
// ════════════════════════════════════════════════════════════

/**
 * Paire détectée sur le réseau.
 * @typedef {Object} Pair
 * @property {string} pseudo
 * @property {string} account_id
 * @property {string} device_id
 * @property {string} adresse     "IP:port"
 */

/**
 * État d'une paire dans l'UI (miroir frontend).
 * @typedef {Object} PairUI
 * @property {string} id           = device_id (clé stable)
 * @property {string} nom          = pseudo
 * @property {string} device_id
 * @property {string} adresse
 * @property {"connected" | "disconnected"} etat
 * @property {string} initiale
 * @property {string} [couleur]
 * @property {string} [device_type]
 */

// ════════════════════════════════════════════════════════════
// Offres / permissions
// ════════════════════════════════════════════════════════════

/**
 * Offres de partage.
 * @typedef {Object} Offres
 * @property {boolean} nas
 * @property {boolean} transfert
 */

// ════════════════════════════════════════════════════════════
// Sessions
// ════════════════════════════════════════════════════════════

/**
 * Informations complètes sur une session active.
 * @typedef {Object} SessionInfo
 * @property {string} pair_pseudo
 * @property {string} pair_account_id
 * @property {string} pair_device_id
 * @property {Offres} je_donne
 * @property {Offres} il_donne
 */

/**
 * Entrée légère de la liste des sessions actives.
 * @typedef {Object} SessionActive
 * @property {string} account_id
 * @property {string} device_id
 * @property {string} pseudo
 */

/**
 * Statut global de l'application.
 * @typedef {Object} Statut
 * @property {boolean} compte_charge
 * @property {boolean} serveur_actif
 * @property {boolean} visibilite_active
 * @property {boolean} session_active
 */

// ════════════════════════════════════════════════════════════
// Transferts
// ════════════════════════════════════════════════════════════

/**
 * Progression d'un transfert (event `transfert_progression`).
 * @typedef {Object} Progression
 * @property {string} nom
 * @property {number} envoye
 * @property {number} total
 * @property {string} pair_pseudo
 * @property {"envoi" | "reception"} sens
 */

/**
 * État d'un transfert dans l'UI.
 * @typedef {Object} TransfertUI
 * @property {string} nom
 * @property {number} envoye
 * @property {number} total
 * @property {string} pair_pseudo
 * @property {"envoi" | "reception"} sens
 * @property {"actif" | "termine" | "annule" | "pause"} etat
 * @property {string} [chemin]        chemin local (envoi initié ou réception)
 * @property {boolean} [estDossier]
 * @property {boolean} [placeholder]  ligne provisoire en attente du backend
 * @property {number} [vitesse_bps]   débit instantané lissé (octets/s)
 * @property {number} [mesureAt]      horodatage de la dernière mesure
 * @property {number} [startedAt]     horodatage de création
 * @property {number} [at]            horodatage de fin
 * @property {boolean} [ok]           succès (transferts terminés)
 * @property {boolean} [hash_ok]      intégrité vérifiée (réception)
 * @property {string} [erreur]
 * @property {number} [vitesse_mbs]   ancien champ (compatibilité)
 */

// ════════════════════════════════════════════════════════════
// Historique
// ════════════════════════════════════════════════════════════

/**
 * Entrée de l'historique.
 * @typedef {Object} EntreeHist
 * @property {string} id
 * @property {string} date
 * @property {string} date_key
 * @property {string} type       "sent" | "received" | "failed"
 * @property {string} icon
 * @property {string} nom
 * @property {string} taille
 * @property {string} pair
 * @property {string} integrite  "ok" | "bad"
 */

// ════════════════════════════════════════════════════════════
// Notifications
// ════════════════════════════════════════════════════════════

/**
 * Notification persistante.
 * @typedef {Object} Notification
 * @property {string} id
 * @property {string} icon
 * @property {string} text      HTML autorisé (déjà sanitisé côté backend)
 * @property {string} time
 * @property {string} date      "today" | "yesterday" | "older"
 * @property {boolean} unread
 * @property {string} [pair]
 * @property {"info" | "success" | "warning" | "error"} [type]
 */

// ════════════════════════════════════════════════════════════
// Messages (chat)
// ════════════════════════════════════════════════════════════

/**
 * Message de chat.
 * @typedef {Object} Message
 * @property {string} id
 * @property {string} contenu
 * @property {number} ts        Timestamp ms
 * @property {"moi" | "pair"} auteur
 * @property {"envoye" | "recu" | "supprime"} etat
 */

// ════════════════════════════════════════════════════════════
// Benchmark
// ════════════════════════════════════════════════════════════

/**
 * Résultat d'un benchmark disque.
 * @typedef {Object} Benchmark
 * @property {number} lecture_mbs
 * @property {number} ecriture_mbs
 */

// ════════════════════════════════════════════════════════════
// Demande de connexion
// ════════════════════════════════════════════════════════════

/**
 * Demande de connexion entrante (paire inconnue).
 * @typedef {Object} ConnectionRequest
 * @property {string} conn_id       "account:device:intent"
 * @property {string} pair_pseudo
 * @property {string} pair_account_id
 * @property {string} pair_device_id
 * @property {string} adresse
 * @property {string} intent        "chat" | "transfert" | "periph"
 */

// ════════════════════════════════════════════════════════════
// Payloads d'events (miroir de evenements.rs)
// ════════════════════════════════════════════════════════════

/**
 * @typedef {Object} SessionOuvertePayload
 * @property {string} pair_pseudo
 * @property {string} pair_account_id
 * @property {string} pair_device_id
 * @property {string} pair_device_type
 * @property {Offres} je_donne
 * @property {Offres} il_donne
 */

/**
 * @typedef {Object} SessionFermeePayload
 * @property {string} pair_pseudo
 * @property {string} raison
 */

/**
 * @typedef {Object} MessageRecuPayload
 * @property {string} pair_pseudo
 * @property {string} contenu
 * @property {string} id
 */

/**
 * @typedef {Object} PermUpdatePayload
 * @property {string} pair_pseudo
 * @property {Offres} il_donne
 */

/**
 * @typedef {Object} FichierRecuPayload
 * @property {string} nom
 * @property {string} chemin
 * @property {boolean} hash_ok
 * @property {string} pair_pseudo
 * @property {number} taille
 */

/**
 * @typedef {Object} FichierEnvoyePayload
 * @property {string} nom
 * @property {string} pair_pseudo
 */

/**
 * @typedef {Object} ListeRecuePayload
 * @property {string} pair_pseudo
 * @property {string} chemin
 * @property {Array<{nom: string, taille: number, dossier: boolean}>} entrees
 */

/**
 * @typedef {Object} ErreurFichierPayload
 * @property {string} message
 */

/**
 * @typedef {Object} FsOpReponsePayload
 * @property {boolean} ok
 * @property {string} message
 * @property {string | null} sortie
 */

/**
 * @typedef {Object} LsRecursifPayload
 * @property {string[]} fichiers
 * @property {string | null} erreur
 */

// ════════════════════════════════════════════════════════════
// Export vide (pour que ce fichier soit un module ES)
// ════════════════════════════════════════════════════════════

export {};
