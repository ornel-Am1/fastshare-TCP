//! Store des messages de chat (persistants).
//!
//! Les messages sont stockés par paire (clé = device_id ou pseudo).
//! Persistés dans localStorage, limités à 500 messages par paire.

import { writable } from "svelte/store";

const CLE_MESSAGES = "fastshare_messages";
const MAX_MESSAGES_PAR_PAIR = 500;

/**
 * Charge les messages depuis localStorage.
 * @returns {Record<string, import('../types.js').Message[]>}
 */
function chargerMessages() {
  try {
    const raw = localStorage.getItem(CLE_MESSAGES);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

/**
 * Persiste les messages dans localStorage.
 * @param {Record<string, import('../types.js').Message[]>} valeur
 */
function persisterMessages(valeur) {
  try {
    localStorage.setItem(CLE_MESSAGES, JSON.stringify(valeur));
  } catch {}
}

function createMessagesStore() {
  const { subscribe, set, update } = writable(chargerMessages());
  return {
    subscribe,
    set: (v) => {
      set(v);
      persisterMessages(v);
    },
    update: (fn) => {
      update((v) => {
        const nv = fn(v);
        persisterMessages(nv);
        return nv;
      });
    },
  };
}

/**
 * Messages par paire (clé = device_id ou pseudo).
 * @type {import('svelte/store').Writable<Record<string, import('../types.js').Message[]>>}
 */
export const messagesByPair = createMessagesStore();

/**
 * Ajoute un message à une paire.
 * @param {string} pairId
 * @param {import('../types.js').Message} msg
 */
export function pushMessage(pairId, msg) {
  messagesByPair.update((m) => {
    const list = [...(m[pairId] || []), msg];
    if (list.length > MAX_MESSAGES_PAR_PAIR) {
      list.splice(0, list.length - MAX_MESSAGES_PAR_PAIR);
    }
    return { ...m, [pairId]: list };
  });
}

/**
 * Supprime un message d'une paire.
 * @param {string} pairId
 * @param {string} msgId
 */
export function removeMessage(pairId, msgId) {
  messagesByPair.update((m) => ({
    ...m,
    [pairId]: (m[pairId] || []).filter((x) => x.id !== msgId),
  }));
}

/**
 * Met à jour un message d'une paire.
 * @param {string} pairId
 * @param {string} msgId
 * @param {Partial<import('../types.js').Message>} patch
 */
export function updateMessage(pairId, msgId, patch) {
  messagesByPair.update((m) => ({
    ...m,
    [pairId]: (m[pairId] || []).map((x) =>
      x.id === msgId ? { ...x, ...patch } : x
    ),
  }));
}

/**
 * Supprime tous les messages d'une paire.
 * @param {string} pairId
 */
export function clearPairMessages(pairId) {
  messagesByPair.update((m) => {
    const copy = { ...m };
    delete copy[pairId];
    return copy;
  });
}

/**
 * Supprime tous les messages (logout).
 */
export function viderMessages() {
  try {
    localStorage.removeItem(CLE_MESSAGES);
  } catch {}
  messagesByPair.set({});
}
