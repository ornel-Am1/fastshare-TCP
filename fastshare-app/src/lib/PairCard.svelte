<script>
import { get } from "svelte/store";
import {
  vueActive, pairExpanded, pairActif, setPairEtat, pairs,
  unreadCounts, toast, tentativeReconnexion,
} from "./stores.js";
import { tauri } from "./tauri.js";

export let pair;

let hovered = false;
let hoverTimer = null;
let pendingView = null;
let connecting = false;

$: livePair = $pairs.find(p => p.id === pair.id) || pair;
$: expanded = $pairExpanded === livePair.id;
$: showActions = expanded || hovered;

$: isDisconnected = livePair.etat === "disconnected";
$: isPending = livePair.etat === "pending";
$: isConnected = livePair.etat === "connected";

$: currentPair = $pairActif;
$: isCurrentPair = currentPair && currentPair.id === livePair.id;

// Navigation auto dès que la session est connectée
$: if (isConnected && pendingView) {
  const view = pendingView;
  pendingView = null;
  pairActif.set(livePair);
  vueActive.set(view);
}

// Toutes les permissions sont accordées dès la connexion.
$: chatState = isConnected ? "ready" : "idle";
$: transfertState = isConnected ? "ready" : "idle";
$: periphState = isConnected ? "ready" : "idle";

function selectPair() {
  pairActif.set(livePair);
}

function toggleExpand() {
  pairExpanded.update(id => id === livePair.id ? null : livePair.id);
}

function handleMouseEnter() {
  if (hoverTimer) clearTimeout(hoverTimer);
  hoverTimer = setTimeout(() => { hovered = true; }, 150);
}

function handleMouseLeave() {
  if (hoverTimer) clearTimeout(hoverTimer);
  hovered = false;
}

function getDeviceIcon(type) {
  if (!type) return "";
  if (type === "Téléphone") return "📱";
  if (type === "Portable") return "💻";
  if (type === "Ordinateur") return "🖥️";
  if (type === "Raspberry Pi") return "🍓";
  if (type === "Serveur") return "🖧";
  return "";
}

function isActiveFeature(view) {
  return isCurrentPair && $vueActive === view;
}

function tooltipFor(view) {
  if (isDisconnected) {
    return view === "chat" ? "Se connecter pour chatter" :
           view === "transfert" ? "Se connecter pour transférer" :
           "Se connecter pour explorer";
  }
  if (isPending) return "Connexion en cours…";
  if (view === "chat") return "Ouvrir le chat";
  if (view === "transfert") return "Envoyer des fichiers";
  return "Explorer les fichiers";
}

async function initConnection() {
  console.log("[PairCard] initConnection appelé");
  setPairEtat(livePair.id, "pending");
  try {
    console.log("[PairCard] tauri.sessions.ouvrir →", livePair.account_id, livePair.device_id);
    await tauri.sessions.ouvrir(livePair.account_id, livePair.device_id, "transfert");
  } catch (e) {
    setPairEtat(livePair.id, "disconnected");
    pendingView = null;
    toast("Erreur", `Connexion échouée : ${e.message || e}`, "error");
  }
}

async function handleConnectClick() {
  unreadCounts.update(m => ({ ...m, [livePair.id]: 0 }));
  if (isDisconnected) {
    await initConnection();
  } else if (isPending) {
    if (confirm(`Annuler la demande à ${livePair.nom} ?`)) {
      setPairEtat(livePair.id, "disconnected");
    }
  } else if (isConnected) {
    if (confirm(`Fermer la session avec ${livePair.nom} ?`)) {
      try { await tauri.sessions.fermer(livePair.id); } catch {}
      setPairEtat(livePair.id, "disconnected");
      if (["chat", "transfert", "periph"].includes(get(vueActive))) {
        vueActive.set("discovery");
      }
      toast("Déconnecté", `Session fermée avec ${livePair.nom}`, "info");
    }
  }
}

function handleFeatureClick(view) {
  console.log("[PairCard] clic bouton:", view, "pair:", livePair.id, "etat:", livePair.etat, "account_id:", livePair.account_id);
  unreadCounts.update(m => ({ ...m, [livePair.id]: 0 }));
  if (isConnected) {
    pairActif.set(livePair);
    vueActive.set(view);
  } else if (isDisconnected) {
    pendingView = view;  // mémorise la vue cible
    initConnection();
  }
}
</script>

<div
  class="pair-item"
  class:expanded={showActions}
  class:connected={isConnected}
  class:pending={isPending}
  on:mouseenter={handleMouseEnter}
  on:mouseleave={handleMouseLeave}
  role="listitem"
>
  <div class="pair-top" on:click={selectPair} style="cursor: pointer;" role="button" tabindex="0" on:keydown={(e) => e.key === "Enter" && selectPair()}>
    <div class="avatar sm {livePair.couleur}">
      {livePair.initiale}
      {#if isConnected}
        <span class="connected-dot"></span>
      {/if}
    </div>
    <div class="pair-name">
      {#if livePair.device_type}<span style="margin-right: 4px; font-size: 14px;">{getDeviceIcon(livePair.device_type)}</span>{/if}
      {livePair.nom}
    </div>

    <button
      class="connect-btn"
      class:pending={isPending}
      class:connected={isConnected}
      on:click={handleConnectClick}
      title={isDisconnected ? "Se connecter" : isPending ? "Annuler" : "Déconnecter"}
    >
      {#if isDisconnected}
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" width="13" height="13">
          <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/>
          <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>
        </svg>
        <span>Connexion</span>
      {:else if isPending}
        <span class="spinner"></span>
        <span>{tentativeReconnexion(livePair.id) > 0 ? `Reconnexion ${tentativeReconnexion(livePair.id)}/5` : "Attente…"}</span>
      {:else}
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" width="13" height="13">
          <line x1="18" y1="6" x2="6" y2="18"/>
          <line x1="6" y1="6" x2="18" y2="18"/>
        </svg>
        <span>Déconnecter</span>
      {/if}
    </button>

    <button class="expand-btn" on:click={toggleExpand} title="Actions" aria-label="Actions">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" width="12" height="12">
        <polyline points="6 9 12 15 18 9"/>
      </svg>
    </button>
  </div>

  <div class="pair-actions">
    <button
      class="feature-btn {chatState}"
      class:active-view={isActiveFeature("chat")}
      on:click={() => handleFeatureClick("chat")}
      title={tooltipFor("chat")}
    >
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="16" height="16">
        <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>
      </svg>
      <span class="feature-label">Chat</span>
      {#if chatState === "ready"}
        <span class="ready-dot"></span>
      {/if}
    </button>

    <button
      class="feature-btn {transfertState}"
      class:active-view={isActiveFeature("transfert")}
      on:click={() => handleFeatureClick("transfert")}
      title={tooltipFor("transfert")}
    >
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="16" height="16">
        <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>
        <polyline points="17 8 12 3 7 8"/>
        <line x1="12" y1="3" x2="12" y2="15"/>
      </svg>
      <span class="feature-label">Transfert</span>
      {#if transfertState === "ready"}
        <span class="ready-dot"></span>
      {/if}
    </button>

    <button
      class="feature-btn {periphState}"
      class:active-view={isActiveFeature("periph")}
      on:click={() => handleFeatureClick("periph")}
      title={tooltipFor("periph")}
    >
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="16" height="16">
        <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>
      </svg>
      <span class="feature-label">Périphérique</span>
      {#if periphState === "ready"}
        <span class="ready-dot"></span>
      {/if}
    </button>
  </div>
</div>

<style>
.pair-item {
  display: flex;
  flex-direction: column;
  padding: 12px;
  margin-bottom: 10px;
  background: #131316;
  border: 1px solid #27272a;
  border-radius: 10px;
  transition: all 0.2s;
}
.pair-item:hover { border-color: #3f3f46; }
.pair-item.connected { border-color: rgba(102, 187, 106, 0.4); }
.pair-item.pending { border-color: rgba(255, 167, 38, 0.4); }

.pair-top { display: flex; align-items: center; gap: 10px; margin-bottom: 8px; }
.avatar.sm {
  width: 32px; height: 32px; border-radius: 50%;
  display: flex; align-items: center; justify-content: center;
  font-weight: 600; font-size: 13px; flex-shrink: 0; position: relative;
}
.avatar.bob { background: #5e35b1; color: #ce93d8; }
.avatar.charlie { background: #00695c; color: #80cbc4; }
.avatar.alice { background: #2b7a85; color: var(--accent); }

.connected-dot {
  position: absolute; bottom: -1px; right: -1px;
  width: 10px; height: 10px; background: var(--success);
  border-radius: 50%; border: 2px solid #131316;
  box-shadow: 0 0 6px rgba(102, 187, 106, 0.6);
  /* ⚡ Animation supprimée : le point reste statique */
}

.pair-name {
  font-size: 14px; font-weight: 600; flex: 1; min-width: 0;
  overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
}

.connect-btn {
  display: inline-flex; align-items: center; gap: 6px;
  padding: 0 10px; height: 28px;
  background: transparent; border: 1px solid #3f3f46; color: #a1a1aa;
  border-radius: 6px; font-family: inherit; font-size: 11px; font-weight: 500;
  cursor: pointer; transition: all 0.15s; white-space: nowrap; flex-shrink: 0;
}
.connect-btn:hover { border-color: #52525b; background: rgba(255, 255, 255, 0.05); }
.connect-btn.pending { border-color: rgba(255, 167, 38, 0.4); color: var(--warning); background: rgba(255, 167, 38, 0.08); }
.connect-btn.connected { border-color: rgba(102, 187, 106, 0.4); color: var(--success); background: rgba(102, 187, 106, 0.08); }
.connect-btn.connected:hover { border-color: var(--error); color: var(--error); }

.spinner { width: 11px; height: 11px; border: 2px solid currentColor; border-top-color: transparent; border-radius: 50%; animation: spin 0.8s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }

.expand-btn {
  width: 28px; height: 28px; padding: 0;
  background: transparent; border: 1px solid #3f3f46; color: #a1a1aa;
  border-radius: 6px; cursor: pointer;
  display: flex; align-items: center; justify-content: center;
  transition: all 0.15s; flex-shrink: 0;
}
.expand-btn:hover { background: rgba(255, 255, 255, 0.05); }
.expand-btn svg { transition: transform 0.3s ease; }
.pair-item.expanded .expand-btn svg { transform: rotate(180deg); }

.pair-actions {
  display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px;
  max-height: 0; overflow: hidden; opacity: 0;
  transition: max-height 0.3s ease, opacity 0.2s ease, margin-top 0.3s ease;
}
.pair-item.expanded .pair-actions { max-height: 80px; opacity: 1; margin-top: 10px; }

.feature-btn {
  display: flex; flex-direction: column; align-items: center; justify-content: center;
  gap: 5px; padding: 10px 4px;
  background: transparent; border: 1px solid #27272a; border-radius: 7px;
  color: #71717a; cursor: pointer; font-family: inherit;
  transition: background 0.15s ease, border-color 0.15s ease, color 0.15s ease, box-shadow 0.15s ease, transform 0.1s ease;
  position: relative; min-height: 52px;
  will-change: background, border-color;
}
.feature-btn:active { transform: scale(0.97); }
.feature-label {
  font-size: 9px; font-weight: 600; letter-spacing: 0.4px;
  text-transform: uppercase; color: #71717a;
  transition: color 0.15s; white-space: nowrap;
  overflow: hidden; text-overflow: ellipsis; max-width: 100%;
}

.feature-btn.idle { background: rgba(239, 83, 80, 0.06); border-color: rgba(239, 83, 80, 0.3); color: var(--error); }
.feature-btn.idle .feature-label { color: var(--error); }
.feature-btn.idle:hover { background: rgba(239, 83, 80, 0.15); border-color: var(--error); box-shadow: 0 0 12px rgba(239, 83, 80, 0.2); }
.feature-btn.idle:hover svg { transform: scale(1.1); }
.feature-btn.idle:hover .feature-label { color: var(--error); }

.feature-btn.pending { background: rgba(255, 167, 38, 0.1); border-color: var(--warning); color: var(--warning); box-shadow: 0 0 12px rgba(255, 167, 38, 0.15); }
.feature-btn.pending .feature-label { color: var(--warning); }
.feature-btn.pending:hover { background: rgba(239, 83, 80, 0.12); border-color: var(--error); color: var(--error); }
.feature-btn.pending:hover .feature-label { color: var(--error); }

.btn-spinner { width: 16px; height: 16px; border: 2px solid currentColor; border-top-color: transparent; border-radius: 50%; animation: spin 0.8s linear infinite; }

.feature-btn.ready { background: rgba(102, 187, 106, 0.06); border-color: rgba(102, 187, 106, 0.4); color: var(--success); }
.feature-btn.ready .feature-label { color: var(--success); }
.feature-btn.ready:hover { background: rgba(102, 187, 106, 0.12); box-shadow: 0 4px 12px -4px rgba(102, 187, 106, 0.3); }

.ready-dot { position: absolute; top: 6px; right: 6px; width: 6px; height: 6px; background: currentColor; border-radius: 50%; opacity: 0.8; }

.feature-btn.active-view { border-color: var(--accent); box-shadow: 0 0 0 2px rgba(77, 208, 225, 0.15); }
</style>
