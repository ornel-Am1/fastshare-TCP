//! Store UI : vue active, toasts, sidebar, etc.
//!
//! Ce store ne dépend d'aucun autre store. Il est importé par les
//! autres stores (auth, comptes, sessions, etc.) pour afficher des
//! messages et naviguer.

import { writable, derived, get } from "svelte/store";

// ════════════════════════════════════════════════════════════
// Navigation
// ════════════════════════════════════════════════════════════

/**
 * Vue active. Valeurs possibles :
 * "identity", "hero", "onboarding", "discovery", "chat",
 * "transfert", "periph", "history", "notifications", "settings"
 * @type {import('svelte/store').Writable<string>}
 */
export const vueActive = writable("identity");

/**
 * Sidebar mobile ouverte/fermée.
 * @type {import('svelte/store').Writable<boolean>}
 */
export const sidebarOuverte = writable(false);

// ════════════════════════════════════════════════════════════
// Toasts
// ════════════════════════════════════════════════════════════

/**
 * @typedef {Object} Toast
 * @property {number} id
 * @property {string} title
 * @property {string} msg
 * @property {"info" | "success" | "warning" | "error"} type
 * @property {string} icon
 */

/** @type {import('svelte/store').Writable<Toast[]>} */
export const toasts = writable([]);

let toastSeq = 0;

/**
 * Affiche un toast (disparaît après 4 s).
 * @param {string} title
 * @param {string} msg
 * @param {"info" | "success" | "warning" | "error"} [type]
 */
export function toast(title, msg, type = "info") {
  const id = ++toastSeq;
  const icons = {
    info: "ℹ",
    success: "✅",
    warning: "⚠",
    error: "❌",
  };
  toasts.update((t) => [
    ...t,
    { id, title, msg, type, icon: icons[type] },
  ]);
  setTimeout(() => {
    toasts.update((t) => t.filter((x) => x.id !== id));
  }, 4000);
}

// ════════════════════════════════════════════════════════════
// Recherche
// ════════════════════════════════════════════════════════════

/** @type {import('svelte/store').Writable<string>} */
export const searchQuery = writable("");

// ════════════════════════════════════════════════════════════
// Divers
// ════════════════════════════════════════════════════════════

export const APP_VERSION = "0.1.0";
export const CORE_VERSION = "0.1.0";

/**
 * Ouvre la sidebar mobile.
 */
export function ouvrirSidebar() {
  sidebarOuverte.set(true);
}

/**
 * Ferme la sidebar mobile.
 */
export function fermerSidebar() {
  sidebarOuverte.set(false);
}

/**
 * Bascule la sidebar mobile.
 */
export function toggleSidebar() {
  sidebarOuverte.update((v) => !v);
}

// ════════════════════════════════════════════════════════════
// Notifications
// ════════════════════════════════════════════════════════════

const CLE_NOTIFS = "fastshare_notifs";
const MAX_NOTIFS = 200;

/**
 * Charge les notifications depuis localStorage.
 * @returns {import('../types.js').Notification[]}
 */
function chargerNotifs() {
  try {
    const raw = localStorage.getItem(CLE_NOTIFS);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

/**
 * Persiste les notifications dans localStorage.
 * @param {import('../types.js').Notification[]} liste
 */
function persisterNotifs(liste) {
  try {
    localStorage.setItem(CLE_NOTIFS, JSON.stringify(liste));
  } catch {}
}

function createNotifsStore() {
  const { subscribe, set, update } = writable(chargerNotifs());
  return {
    subscribe,
    set: (v) => {
      set(v);
      persisterNotifs(v);
    },
    update: (fn) => {
      update((v) => {
        const nv = fn(v);
        persisterNotifs(nv);
        return nv;
      });
    },
  };
}

/**
 * Notifications persistantes (max 200).
 * @type {import('svelte/store').Writable<import('../types.js').Notification[]>}
 */
export const notifs = createNotifsStore();

/**
 * Nombre de notifications non lues.
 */
export const notifsUnread = derived(notifs, ($n) =>
  $n.filter((x) => x.unread).length
);

let _notifSeq = Date.now();

/**
 * Formate un timestamp en "il y a X min" etc.
 * @param {number} ts
 * @returns {string}
 */
function formatTime(ts) {
  const diff = Math.floor((Date.now() - ts) / 1000);
  if (diff < 60) return "à l'instant";
  if (diff < 3600) return `il y a ${Math.floor(diff / 60)} min`;
  if (diff < 86400) return `il y a ${Math.floor(diff / 3600)} h`;
  const d = new Date(ts);
  return `${d.getHours().toString().padStart(2, "0")}:${d.getMinutes().toString().padStart(2, "0")}`;
}

/**
 * Formate une date en "today" | "yesterday" | "older".
 * @param {number} ts
 * @returns {string}
 */
function formatDate(ts) {
  const now = new Date();
  const d = new Date(ts);
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const yesterday = new Date(today.getTime() - 86400000);
  if (d >= today) return "today";
  if (d >= yesterday) return "yesterday";
  return "older";
}

/**
 * Ajoute une notification.
 * @param {{icon?: string, text?: string, type?: string, pair?: string|null}} opts
 */
export function pushNotif({ icon = "ℹ", text = "", type = "info", pair = null } = {}) {
  _notifSeq++;
  const id = "n_" + _notifSeq;
  const ts = Date.now();
  notifs.update((list) =>
    [
      {
        id,
        icon,
        text,
        type,
        pair,
        ts,
        time: formatTime(ts),
        date: formatDate(ts),
        unread: true,
      },
      ...list,
    ].slice(0, MAX_NOTIFS)
  );
}

/**
 * Marque une notification comme lue.
 * @param {string} id
 */
export function markNotifRead(id) {
  notifs.update((l) =>
    l.map((n) => (n.id === id ? { ...n, unread: false } : n))
  );
}

/**
 * Marque toutes les notifications comme lues.
 */
export function markAllNotifsRead() {
  notifs.update((l) => l.map((n) => ({ ...n, unread: false })));
}

/**
 * Supprime toutes les notifications.
 */
export function clearNotifs() {
  try {
    localStorage.removeItem(CLE_NOTIFS);
  } catch {}
  notifs.set([]);
}
