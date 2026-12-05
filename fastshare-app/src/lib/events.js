import { listen } from "@tauri-apps/api/event";
import { get } from "svelte/store";
import {
  pairs, setPairEtat, pairActif, vueActive, toast,
  connectionRequests, unreadCounts, clearPairMessages, clearTransferts, pushNotif,
  pairsConnectes, permissionsByPair,
} from "./stores.js";

function findPairByDiscoveryId(discoveryHex) {
  let found = null;
  pairs.update(list => { found = list.find(p => p.discovery_id === discoveryHex) || null; return list; });
  return found;
}

function findPairByPseudo(pseudo) {
  let found = null; pairs.update(list => { found = list.find(p => p.nom === pseudo) || null; return list; }); return found;
}

export async function initEvents() {
  await listen("session_ouverte", (e) => {
    const p = e.payload;
    const pair = (p.pair_discovery_id ? findPairByDiscoveryId(p.pair_discovery_id) : null) || findPairByPseudo(p.pair_pseudo);
    if (pair) { 
      setPairEtat(pair.id, "connected"); 
      if (p.pair_device_type) {
        pairs.update(list => list.map(x => x.discovery_id === p.pair_discovery_id ? { ...x, device_type: p.pair_device_type } : x));
      }
      pairActif.set(pair); 
    }
    if (p.il_donne) {
      permissionsByPair.update(m => ({ ...m, [p.pair_discovery_id]: { nas: !!p.il_donne.nas, transfert: !!p.il_donne.transfert } }));
    }
    pushNotif({ icon: "🔗", text: `<strong>${p.pair_pseudo}</strong> — session ouverte`, type: "success", pair: p.pair_pseudo });
    toast("Connecté", `Session établie avec ${p.pair_pseudo}`, "success");
  });

  await listen("session_fermee", (e) => {
    const p = e.payload;
    const pair = findPairByPseudo(p.pair_pseudo);
    if (pair) {
      setPairEtat(pair.id, "disconnected");
      clearPairMessages(pair.id);
      if (pair.discovery_id) {
        permissionsByPair.update(m => { const copy = { ...m }; delete copy[pair.discovery_id]; return copy; });
        
        // LE FIX : on ferme la vue si c'était le pair actif
        const currentActif = get(pairActif);
        if (currentActif && currentActif.discovery_id === pair.discovery_id) {
          pairActif.set(null);
          if (["chat", "transfert", "periph"].includes(get(vueActive))) {
            vueActive.set("discovery");
          }
        }
      }
    }
    pushNotif({ icon: "🔌", text: `<strong>${p.pair_pseudo}</strong> — session fermée`, type: "info", pair: p.pair_pseudo });
  });

  await listen("perm_update", (e) => {
    const p = e.payload;
    if (p.il_donne && p.pair_discovery_id) {
      permissionsByPair.update(m => ({ ...m, [p.pair_discovery_id]: { nas: !!p.il_donne.nas, transfert: !!p.il_donne.transfert } }));
    }
  });

  await listen("message_recu", (e) => {
    const p = e.payload;
    window.dispatchEvent(new CustomEvent("fs-message-recu", { detail: p }));
    const currentPair = get(pairActif);
    const inThisChat = currentPair && currentPair.nom === p.pair_pseudo && get(vueActive) === "chat";
    if (!inThisChat) {
      const targetPair = findPairByPseudo(p.pair_pseudo);
      if (targetPair) unreadCounts.update(m => ({ ...m, [targetPair.id]: (m[targetPair.id] || 0) + 1 }));
    }
  });

  await listen("transfert_progression", (e) => window.dispatchEvent(new CustomEvent("fs-progression", { detail: e.payload })));
  await listen("fichier_recu", (e) => window.dispatchEvent(new CustomEvent("fs-fichier-recu", { detail: e.payload })));
  await listen("fichier_envoye", (e) => window.dispatchEvent(new CustomEvent("fs-fichier-envoye", { detail: e.payload })));
  await listen("fichier_annule", (e) => window.dispatchEvent(new CustomEvent("fs-fichier-annule", { detail: e.payload })));
  await listen("fichier_en_pause", (e) => window.dispatchEvent(new CustomEvent("fs-fichier-en-pause", { detail: e.payload })));
  await listen("fichier_repris", (e) => window.dispatchEvent(new CustomEvent("fs-fichier-repris", { detail: e.payload })));
  await listen("liste_recue", (e) => window.dispatchEvent(new CustomEvent("fs-liste-recue", { detail: e.payload })));
  await listen("fs_op_reponse", (e) => window.dispatchEvent(new CustomEvent("fs-op-reponse", { detail: e.payload })));
  await listen("ls_recursif_reponse", (e) => window.dispatchEvent(new CustomEvent("fs-ls-recursif", { detail: e.payload })));
  await listen("erreur_fichier", (e) => toast("Erreur", e.payload.message, "error"));
  await listen("connection_request", (e) => connectionRequests.update(list => [...list, e.payload]));

  // Polling des sessions actives
  setInterval(async () => {
    try { pairsConnectes.set(await window.__TAURI__.core.invoke("sessions_actives") || []); } catch {}
  }, 1000);
}
