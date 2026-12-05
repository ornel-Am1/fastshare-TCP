import { writable, derived } from "svelte/store";

export const APP_VERSION = "0.1.0";
export const CORE_VERSION = "0.1.0";

export const vueActive = writable("identity");
export const moi = writable({ pseudo: "alice", account_id: "", discovery_id: "", port: 8443 });

export const pairs = writable([]);
export const pairActif = writable(null);

// MULTI-SESSION : Permissions par pair (clé = discovery_id)
export const permissionsByPair = writable({});
export const pairsConnectes = writable([]); // [{discovery_id, pseudo}]

export const connectionRequests = writable([]);
export const pairExpanded = writable(null);
export const unreadCounts = writable({});
export const searchQuery = writable("");

// Notifications (persistantes)
const MAX_NOTIFS = 200;
function _loadStoredNotifs() {
  try { const raw = localStorage.getItem("fastshare_notifs"); return raw ? JSON.parse(raw) : []; } catch { return []; }
}
function _persistNotifs(v) {
  try { localStorage.setItem("fastshare_notifs", JSON.stringify(v)); } catch {}
}
function _createNotifsStore() {
  const { subscribe, set, update } = writable(_loadStoredNotifs());
  return { subscribe, set: (v) => { set(v); _persistNotifs(v); }, update: (fn) => { update(v => { const nv = fn(v); _persistNotifs(nv); return nv; }); } };
}
export const notifs = _createNotifsStore();
export const notifsUnread = derived(notifs, $n => $n.filter(x => x.unread).length);

let _notifSeq = Date.now();
function _formatDate(date) {
  const now = new Date(); const d = new Date(date);
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const yesterday = new Date(today.getTime() - 86400000);
  if (d >= today) return "today"; if (d >= yesterday) return "yesterday"; return "older";
}
function _formatTime(ts) {
  const diff = Math.floor((Date.now() - ts) / 1000);
  if (diff < 60) return "à l'instant";
  if (diff < 3600) return `il y a ${Math.floor(diff / 60)} min`;
  if (diff < 86400) return `il y a ${Math.floor(diff / 3600)} h`;
  const d = new Date(ts);
  return `${d.getHours().toString().padStart(2, "0")}:${d.getMinutes().toString().padStart(2, "0")}`;
}

export function pushNotif({ icon = "ℹ", text = "", type = "info", pair = null }) {
  _notifSeq++;
  const id = "n_" + _notifSeq; const ts = Date.now();
  notifs.update(list => [{ id, icon, text, type, pair, ts, time: _formatTime(ts), date: _formatDate(ts), unread: true }, ...list].slice(0, MAX_NOTIFS));
}

export function markNotifRead(id) { notifs.update(l => l.map(n => n.id === id ? { ...n, unread: false } : n)); }
export function markAllNotifsRead() { notifs.update(l => l.map(n => ({ ...n, unread: false }))); }
export function clearNotifs() { try { localStorage.removeItem("fastshare_notifs"); } catch {} notifs.set([]); }

export const linkRequest = writable(null);
export const linkEnAttente = writable(null);
export const historique = writable([]);
export const histGrouping = writable("date");
export const histLayout = writable("table");
export const histFilter = writable("all");
export const onboardingSlide = writable(0);

// Messages (persistants)
const MAX_MESSAGES_PAR_PAIR = 500;
function _loadStoredMessages() { try { const raw = localStorage.getItem("fastshare_messages"); return raw ? JSON.parse(raw) : {}; } catch { return {}; } }
function _persistMessages(v) { try { localStorage.setItem("fastshare_messages", JSON.stringify(v)); } catch {} }
function _createMessagesStore() {
  const { subscribe, set, update } = writable(_loadStoredMessages());
  return { subscribe, set: (v) => { set(v); _persistMessages(v); }, update: (fn) => { update(v => { const nv = fn(v); _persistMessages(nv); return nv; }); } };
}
export const messagesByPair = _createMessagesStore();

export function pushMessage(pairId, msg) { messagesByPair.update((m) => { const list = [...(m[pairId] || []), msg]; if (list.length > MAX_MESSAGES_PAR_PAIR) list.splice(0, list.length - MAX_MESSAGES_PAR_PAIR); return { ...m, [pairId]: list }; }); }
export function removeMessage(pairId, msgId) { messagesByPair.update((m) => ({ ...m, [pairId]: (m[pairId] || []).filter((x) => x.id !== msgId) })); }
export function updateMessage(pairId, msgId, patch) { messagesByPair.update((m) => ({ ...m, [pairId]: (m[pairId] || []).map((x) => (x.id === msgId ? { ...x, ...patch } : x)) })); }
export function clearPairMessages(pairId) { messagesByPair.update((m) => { const copy = { ...m }; delete copy[pairId]; return copy; }); }

// Transferts (persistants)
const MAX_TRANSFERTS_TERMINES = 50;
function _loadTermines() { try { const raw = localStorage.getItem("fastshare_transferts_termines"); return raw ? JSON.parse(raw) : []; } catch { return []; } }
function _persistTermines(list) { try { localStorage.setItem("fastshare_transferts_termines", JSON.stringify(list)); } catch {} }
export const transferts = writable({ actifs: [], termines: _loadTermines() });
export function updateActifs(fn) { transferts.update(t => ({ ...t, actifs: fn(t.actifs) })); }
export function updateTermines(fn) { transferts.update(t => { const nv = fn(t.termines).slice(0, MAX_TRANSFERTS_TERMINES); _persistTermines(nv); return { ...t, termines: nv }; }); }
export function clearTransferts() { try { localStorage.removeItem("fastshare_transferts_termines"); } catch {} transferts.set({ actifs: [], termines: [] }); }

export const DEFAULT_SETTINGS = {
  pseudo: "alice",
  reseau: { interface: "auto", confiance: "demander" },
  dossiers: { racine: "", reception: "" },
  transferts: { verifier_blake3: true, si_existe: "renommer", limite_vitesse: 0 },
  systeme: { demarrer_avec_os: false, notifications: "silencieuses" },
  avance: { port_tcp: 8443, port_udp: 54321, intervalle_annonce_s: 2, taille_chunks_mo: 4, canaux_paralleles: 4 },
};

export const settings = writable(structuredClone(DEFAULT_SETTINGS));
export const settingsDirty = writable(false);

export const toasts = writable([]);
let toastId = 0;
export function toast(title, msg, type = "info") {
  const id = ++toastId; const icons = { info: "ℹ", success: "✅", warning: "⚠", error: "❌" };
  toasts.update(t => [...t, { id, title, msg, type, icon: icons[type] }]);
  setTimeout(() => { toasts.update(t => t.filter(x => x.id !== id)); }, 4000);
}

export function setPairEtat(peerId, etat) { pairs.update(list => list.map(p => p.id === peerId ? { ...p, etat } : p)); }
export function upsertPair(peerId, data) {
  pairs.update(list => {
    const existing = list.find(p => p.id === peerId);
    if (existing) return list.map(p => p.id === peerId ? { ...p, ...data } : p);
    const initiale = data.nom ? data.nom[0].toUpperCase() : "?";
    const couleur = ["bob", "charlie", "alice"][list.length % 3];
    return [...list, { id: data.discovery_id || peerId, nom: peerId, initiale, couleur, etat: "disconnected", ...data }];
  });
}

export function logoutCleanup() {
  moi.set({ pseudo: "", account_id: "", discovery_id: "", port: 8443 });
  pairs.set([]); notifs.set([]); historique.set([]); pairExpanded.set(null);
  pairActif.set(null); unreadCounts.set({}); searchQuery.set(""); vueActive.set("identity");
  histFilter.set("all"); histGrouping.set("date"); histLayout.set("table");
  messagesByPair.set({}); clearTransferts(); pairsConnectes.set([]); permissionsByPair.set({});
}

export function mergePairs(scanResults) {
  let addedCount = 0;
  pairs.update(list => {
    const byDiscoveryId = new Map(list.map(p => [p.discovery_id, p]));
    const newPairs = [];
    
    // 1. On garde les pairs existants, sauf s'ils ne sont plus sur le réseau
    for (const p of list) {
      const estSurLeReseau = scanResults.some(r => r.discovery_id === p.discovery_id);
      
      // On supprime le pair SEULEMENT s'il n'est plus là, ET qu'il n'est pas connecté/en attente
      if (!estSurLeReseau && p.etat === "disconnected") {
        continue; // On l'ignore (il disparaît de la liste)
      }
      
      newPairs.push(p);
    }

    // 2. On ajoute les nouveaux pairs trouvés par le scan
    for (const r of scanResults) {
      const existing = byDiscoveryId.get(r.discovery_id);
      if (existing) {
        // Mettre à jour l'adresse (l'IP a pu changer)
        const idx = newPairs.findIndex(p => p.discovery_id === r.discovery_id);
        if (idx >= 0) {
          newPairs[idx] = { ...newPairs[idx], adresse: r.adresse };
        }
      } else {
        // Nouveau pair
        addedCount++;
        const initiale = r.pseudo ? r.pseudo[0].toUpperCase() : "?";
        const couleur = ["bob", "charlie", "alice"][newPairs.length % 3];
        newPairs.push({ 
          id: r.discovery_id, 
          nom: r.pseudo, 
          discovery_id: r.discovery_id, 
          adresse: r.adresse, 
          initiale, 
          couleur, 
          etat: "disconnected" 
        });
      }
    }
    
    return newPairs;
  });
  return addedCount;
}
