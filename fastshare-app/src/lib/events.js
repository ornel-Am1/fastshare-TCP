//! Pont entre les événements Tauri et les stores Svelte.
//!
//! Chaque événement émis par le backend (`evenements.rs`) est écouté
//! ici et traduit en mise à jour de store. Les vues n'ont pas à écouter
//! les événements Tauri directement : elles lisent les stores.
//!
//! Mapping événement → store :
//! - `connection_request` → `connectionRequests` (store local)
//! - `session_ouverte`    → `pairs`, `pairActif`, `permissions`, `sessions`
//! - `session_fermee`     → `pairs`, `pairActif`, `permissions`, `sessions`
//! - `perm_update`        → `permissions`
//! - `message_recu`       → `unreadCounts` + event DOM `fs-message-recu`
//! - `transfert_progression` → `transferts`
//! - `fichier_recu`       → `transferts` + event DOM
//! - `fichier_envoye`     → `transferts` + event DOM
//! - `fichier_annule`     → `transferts`
//! - `fichier_en_pause`   → `transferts`
//! - `fichier_repris`     → `transferts`
//! - `liste_recue`        → event DOM `fs-liste-recue`
//! - `fs_op_reponse`      → event DOM `fs-op-reponse`
//! - `ls_recursif_reponse` → event DOM `fs-ls-recursif`
//! - `erreur_fichier`     → toast + event DOM

import { listen } from "@tauri-apps/api/event";
import { get } from "svelte/store";

import {
  pairs,
  pairActif,
  unreadCounts,
  pairsConnectes,
  setPairEtat,
  trouverPair,
  incrementerNonLus,
  resetNonLus,
} from "./stores/pairs.js";

import {
  sessions,
  sessionCourante,
  rafraichirSessionsActives,
  rafraichirStatut,
} from "./stores/sessions.js";

import {
  setPermissions,
  supprimerPermissions,
  forcerToutAccorde,
  PERMS_DEFAUT,
} from "./stores/permissions.js";

import {
  majProgression,
  terminerTransfert,
  mettreEnPause,
  reprendreTransfert,
} from "./stores/transferts.js";

import { toast, vueActive } from "./stores/ui.js";
import { tauri } from "./tauri.js";
import { periphEntrees, periphLoading, periphErreur, resoudreAttente } from "./stores/periph.js";

// ════════════════════════════════════════════════════════════
// Store local : demandes de connexion
// ════════════════════════════════════════════════════════════

import { writable } from "svelte/store";

/**
 * Demandes de connexion en attente (paire inconnue).
 * @type {import('svelte/store').Writable<import('./types.js').ConnectionRequest[]>}
 */
export const connectionRequests = writable([]);

// ════════════════════════════════════════════════════════════
// Helpers
// ════════════════════════════════════════════════════════════

/**
 * Trouve une paire par pseudo ou device_id.
 * @param {string} pseudo
 * @param {string} [deviceId]
 * @returns {import('./types.js').PairUI | null}
 */
function trouverPaire(pseudo, deviceId) {
  const list = get(pairs);
  if (deviceId) {
    const byDevice = list.find((p) => p.id === deviceId);
    if (byDevice) return byDevice;
  }
  return list.find((p) => p.nom === pseudo) || null;
}

/**
 * Émet un CustomEvent sur window (pour les vues qui écoutent encore
 * via `window.addEventListener`).
 * @param {string} nom
 * @param {unknown} detail
 */

// ════════════════════════════════════════════════════════════
// Initialisation
// ════════════════════════════════════════════════════════════

/**
 * Installe tous les listeners Tauri.
 * À appeler une fois au démarrage (dans `App.svelte` onMount).
 */
export async function initEvents() {
  // ═══ Demande de connexion (paire inconnue) ═══
  await listen("connection_request", (e) => {
    const payload = e.payload;
    connectionRequests.update((list) => [...list, payload]);
    // Toast discret
    toast(
      "Demande de connexion",
      `${payload.pair_pseudo} souhaite se connecter`,
      "info"
    );
  });

  // ═══ Session ouverte ═══
  await listen("session_ouverte", (e) => {
    const p = e.payload;

    // 1. Mettre à jour la paire
    const pair = trouverPaire(p.pair_pseudo, p.pair_device_id);
    if (pair) {
      setPairEtat(pair.id, "connected");
      if (p.pair_device_type) {
        pairs.update((list) =>
          list.map((x) =>
            x.id === pair.id ? { ...x, device_type: p.pair_device_type } : x
          )
        );
      }
      pairActif.set(pair);
    }

    // 2. Forcer les permissions à "tout accordé"
    const clePerm = p.pair_device_id || p.pair_pseudo;
    if (clePerm) {
      forcerToutAccorde(clePerm);
    }

    // 3. Rafraîchir les sessions actives
    rafraichirSessionsActives();

    // 4. Toast + notif
    toast("Connecté", `Session établie avec ${p.pair_pseudo}`, "success");
  });

  // ═══ Session fermée ═══
  await listen("session_fermee", (e) => {
    const p = e.payload;
    const pair = trouverPaire(p.pair_pseudo, p.pair_device_id);
    if (pair) {
      setPairEtat(pair.id, "disconnected");

      // Supprimer les permissions
      const clePerm = pair.id || p.pair_device_id;
      if (clePerm) {
        supprimerPermissions(clePerm);
      }

      // Si c'était la paire active, on ferme la vue
      const actif = get(pairActif);
      if (actif && actif.id === pair.id) {
        pairActif.set(null);
        const vue = get(vueActive);
        if (["chat", "transfert", "periph"].includes(vue)) {
          vueActive.set("discovery");
        }
      }
    }

    // Rafraîchir
    rafraichirSessionsActives();

    toast("Session fermée", `${p.pair_pseudo} : ${p.raison}`, "info");
  });

  // ═══ Permissions mises à jour ═══
  await listen("perm_update", (e) => {
    const p = e.payload;
    const clePerm = p.pair_device_id || p.pair_pseudo;
    if (clePerm && p.il_donne) {
      // On ignore les révocations : tout reste accordé par défaut.
      setPermissions(clePerm, PERMS_DEFAUT);
    }
  });

  // ═══ Message reçu ═══
  await listen("message_recu", (e) => {
    const p = e.payload;

    // Incrémenter le compteur non-lus si on n'est pas dans ce chat
    const pair = trouverPaire(p.pair_pseudo);
    const actif = get(pairActif);
    const dansCeChat =
      actif && actif.nom === p.pair_pseudo && get(vueActive) === "chat";
    if (!dansCeChat && pair) {
      incrementerNonLus(pair.id);
    }
  });

  await listen("message_supprime", (e) => {
  });

  // ═══ Progression transferts ═══
  // ⚡ Throttle : majProgression max 10 Hz (100 ms)
  let dernierMajProgress = 0;
  let progresEnAttente = null;
  await listen("transfert_progression", (e) => {
    const maintenant = Date.now();
    if (maintenant - dernierMajProgress >= 100) {
      dernierMajProgress = maintenant;
      majProgression(e.payload);
    } else {
      // Stocker pour un prochain flush
      progresEnAttente = e.payload;
    }
  });
  // Flush toutes les 100 ms
  setInterval(() => {
    if (progresEnAttente) {
      majProgression(progresEnAttente);
      progresEnAttente = null;
      dernierMajProgress = Date.now();
    }
  }, 200);

  // ═══ Fichiers ═══
  await listen("fichier_recu", (e) => {
    const p = e.payload;
    terminerTransfert(p.nom, p.pair_pseudo, "termine");
    toast(
      "Fichier reçu",
      `${p.nom} (${p.hash_ok ? "✓" : "⚠"})`,
      p.hash_ok ? "success" : "warning"
    );
  });

  await listen("fichier_envoye", (e) => {
    const p = e.payload;
    terminerTransfert(p.nom, p.pair_pseudo, "termine");
  });

  await listen("fichier_annule", (e) => {
    const p = e.payload;
    terminerTransfert(p.nom, p.pair_pseudo, "annule");
    toast("Transfert annulé", p.nom, "info");
  });

  await listen("fichier_en_pause", (e) => {
    const p = e.payload;
    mettreEnPause(p.nom, p.pair_pseudo);
  });

  await listen("fichier_repris", (e) => {
    const p = e.payload;
    reprendreTransfert(p.nom, p.pair_pseudo);
  });

  // ═══ Listing ═══
  await listen("liste_recue", (e) => {
    const p = e.payload;
    if (p.erreur) {
      periphErreur.set(p.erreur);
      periphEntrees.set([]);
    } else {
      periphEntrees.set((p.entrees || []).filter(x => x.nom !== "." && x.nom !== ".."));
      periphErreur.set(null);
    }
    periphLoading.set(false);
    // ⚡ Résoudre la promesse d'attente (auto-refresh)
    resoudreAttente();
  });

  await listen("ls_recursif_reponse", (e) => {
  });

  // ═══ FS ops ═══
  await listen("fs_op_reponse", (e) => {
  });

  // ═══ Erreurs ═══
  await listen("erreur_fichier", (e) => {
    toast("Erreur", e.payload.message, "error");
  });

  // ═══ Polling désactivé (test CPU) ═══
  // Les events session_ouverte/session_fermee mettent à jour les stores.
  // // setInterval(async () => {
//   //   try {
//   //     await rafraichirSessionsActives();
//   //     await rafraichirStatut();
//   //   } catch {}
//   // }, 2000);
}

// ════════════════════════════════════════════════════════════
// Helpers exportés pour les vues
// ════════════════════════════════════════════════════════════

/**
 * Répond à une demande de connexion.
 * @param {string} conn_id
 * @param {boolean} accepte
 */
export async function repondreConnexion(conn_id, accepte) {
  // tauri est déjà importé en haut
  try {
    if (accepte) {
      await tauri.connection.accepter(conn_id);
    } else {
      await tauri.connection.refuser(conn_id);
    }
  } finally {
    connectionRequests.update((list) =>
      list.filter((r) => r.conn_id !== conn_id)
    );
  }
}
