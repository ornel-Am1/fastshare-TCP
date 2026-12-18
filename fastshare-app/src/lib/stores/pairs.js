//! Store des paires découvertes sur le réseau.
//!
//! Ce store gère :
//! - la liste des paires (`pairs`),
//! - la paire active (celle dont on affiche le chat/transfert),
//! - les compteurs de messages non lus (`unreadCounts`),
//! - le merge des résultats de scan.
//!
//! Il ne gère **pas** les sessions (voir `sessions.js`) ni les
//! permissions (elles sont toujours accordées, voir `permissions.js`).

import { writable, derived, get } from "svelte/store";

// ════════════════════════════════════════════════════════════
// Stores
// ════════════════════════════════════════════════════════════

/**
 * Liste des paires détectées + leur état.
 * @type {import('svelte/store').Writable<import('../types.js').PairUI[]>}
 */
export const pairs = writable([]);

/**
 * Paire active (celle dont on affiche le chat/transfert/periph).
 * @type {import('svelte/store').Writable<import('../types.js').PairUI | null>}
 */
export const pairActif = writable(null);

/**
 * Compteurs de messages non lus par paire (clé = device_id).
 * @type {import('svelte/store').Writable<Record<string, number>>}
 */
export const unreadCounts = writable({});

/**
 * Paires actuellement connectées (miroir de `sessions_actives`).
 * @type {import('svelte/store').Writable<import('../types.js').SessionActive[]>}
 */
export const pairsConnectes = writable([]);

/**
 * Paire dont on a déplié les détails dans la sidebar.
 * @type {import('svelte/store').Writable<string | null>}
 */
export const pairExpanded = writable(null);

// ════════════════════════════════════════════════════════════
// Dérivés
// ════════════════════════════════════════════════════════════

/**
 * Nombre de paires connectées.
 */
export const nbConnectes = derived(pairs, ($p) =>
  $p.filter((x) => x.etat === "connected").length
);

/**
 * Nombre de paires avec des messages non lus.
 */
export const nbNonLus = derived(
  [pairs, unreadCounts],
  ([$p, $u]) => $p.filter((x) => ($u[x.id] || 0) > 0).length
);

// ════════════════════════════════════════════════════════════
// Actions
// ════════════════════════════════════════════════════════════

/**
 * Change l'état d'une paire.
 * @param {string} peerId  device_id
 * @param {"connected" | "disconnected"} etat
 */
export function setPairEtat(peerId, etat) {
  pairs.update((list) =>
    list.map((p) => (p.id === peerId ? { ...p, etat } : p))
  );
}

/**
 * Ajoute ou met à jour une paire.
 * @param {string} peerId
 * @param {Partial<import('../types.js').PairUI>} data
 */
export function upsertPair(peerId, data) {
  pairs.update((list) => {
    const existing = list.find((p) => p.id === peerId);
    if (existing) {
      return list.map((p) => (p.id === peerId ? { ...p, ...data } : p));
    }
    const initiale = data.nom ? data.nom[0].toUpperCase() : "?";
    const couleur = ["bob", "charlie", "alice"][list.length % 3];
    return [
      ...list,
      {
        id: data.device_id || peerId,
        nom: data.nom || peerId,
        initiale,
        couleur,
        etat: "disconnected",
        ...data,
      },
    ];
  });
}

/**
 * Fusionne les résultats d'un scan avec la liste existante.
 * - Conserve les paires connectées même si absentes du scan.
 * - Met à jour l'adresse des paires existantes.
 * - Ajoute les nouvelles paires.
 *
 * @param {import('../types.js').Pair[]} scanResults
 * @returns {number} Nombre de nouvelles paires ajoutées
 */
export function mergePairs(scanResults) {
  let addedCount = 0;
  pairs.update((list) => {
    const byDeviceId = new Map(list.map((p) => [p.id, p]));
    const newPairs = [];

    // 1. Garder les paires existantes (sauf celles disparues et déconnectées)
    for (const p of list) {
      const estSurLeReseau = scanResults.some((r) => r.device_id === p.id);
      if (!estSurLeReseau && p.etat === "disconnected") {
        continue;
      }
      newPairs.push(p);
    }

    // 2. Ajouter/mettre à jour les paires du scan
    for (const r of scanResults) {
      const existing = byDeviceId.get(r.device_id);
      if (existing) {
        const idx = newPairs.findIndex((p) => p.id === r.device_id);
        if (idx >= 0) {
          newPairs[idx] = { ...newPairs[idx], adresse: r.adresse };
        }
      } else {
        addedCount++;
        const initiale = r.pseudo ? r.pseudo[0].toUpperCase() : "?";
        const couleur = ["bob", "charlie", "alice"][newPairs.length % 3];
        newPairs.push({
          id: r.device_id,
          nom: r.pseudo,
          device_id: r.device_id,
          account_id: r.account_id,
          adresse: r.adresse,
          initiale,
          couleur,
          etat: "disconnected",
        });
      }
    }
    return newPairs;
  });
  return addedCount;
}

/**
 * Récupère une paire par son device_id (ou pseudo).
 * @param {string} idOrPseudo
 * @returns {import('../types.js').PairUI | null}
 */
export function trouverPair(idOrPseudo) {
  const list = get(pairs);
  return (
    list.find((p) => p.id === idOrPseudo) ||
    list.find((p) => p.nom === idOrPseudo) ||
    null
  );
}

/**
 * Incrémente le compteur non-lus d'une paire.
 * @param {string} peerId
 */
export function incrementerNonLus(peerId) {
  unreadCounts.update((m) => ({ ...m, [peerId]: (m[peerId] || 0) + 1 }));
}

/**
 * Réinitialise le compteur non-lus d'une paire.
 * @param {string} peerId
 */
export function resetNonLus(peerId) {
  unreadCounts.update((m) => ({ ...m, [peerId]: 0 }));
}

/**
 * Vide tous les stores (logout).
 */
export function viderPairs() {
  pairs.set([]);
  pairActif.set(null);
  unreadCounts.set({});
  pairsConnectes.set([]);
  pairExpanded.set(null);
}


// ════════════════════════════════════════════════════════════
// Reconnexion automatique
// ════════════════════════════════════════════════════════════

export const reconnexionsEnCours = writable({});

export function marquerReconnexion(peerId, tentative) {
  reconnexionsEnCours.update((m) => ({ ...m, [peerId]: tentative }));
}

export function finReconnexion(peerId) {
  reconnexionsEnCours.update((m) => {
    const copy = { ...m };
    delete copy[peerId];
    return copy;
  });
}

export function tentativeReconnexion(peerId) {
  return get(reconnexionsEnCours)[peerId] || 0;
}

export const deconnexionsVolontaires = new Set();

export function marquerDeconnexionVolontaire(peerId) {
  deconnexionsVolontaires.add(peerId);
}

export function estDeconnexionVolontaire(peerId) {
  const present = deconnexionsVolontaires.has(peerId);
  if (present) {
    deconnexionsVolontaires.delete(peerId);
  }
  return present;
}
