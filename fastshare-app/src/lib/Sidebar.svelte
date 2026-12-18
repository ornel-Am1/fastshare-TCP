<script>
  import { onMount , onDestroy} from "svelte";
  import {
  vueActive, pairs, searchQuery, mergePairs, toast,
  notifs, notifsUnread,
  historique, histFilter, histGrouping, histLayout,
  pairActif, unreadCounts,
} from "./stores.js";
  import { tauri } from "./tauri.js";
  import PairCard from "./PairCard.svelte";

  
  // Variables Historique
  $: histTotal = $historique.length;
  $: histSent = $historique.filter(h => h.type === "sent").length;
  $: histReceived = $historique.filter(h => h.type === "received").length;
  $: histFailed = $historique.filter(h => h.type === "failed").length;

  // Variables Notifications
  $: filteredNotifs = hideRead ? $notifs.filter(n => n.unread) : $notifs;

  function markAllRead() {
    notifs.update(list => list.map(n => ({ ...n, unread: false })));
    toast("Notifications", "Tout marqué comme lu", "success");
  }

  // Variables Paramètres
  let settingsActive = "profil";
  const settingsSections = [
    { id: "profil", icon: "user", label: "Profil" },
    { id: "reseau", icon: "globe", label: "Réseau" },
    { id: "dossiers", icon: "folder", label: "Dossiers" },
    { id: "transferts", icon: "upload", label: "Transferts" },
    { id: "systeme", icon: "monitor", label: "Système" },
    { id: "danger", icon: "alert-triangle", label: "Zone dangereuse", danger: true },
  ];

  function scrollToSection(id) {
    settingsActive = id;
    const el = document.getElementById("section-" + id);
    if (el) el.scrollIntoView({ behavior: "smooth", block: "start" });
  }
// ═══════════════════════════════════════════════════════
  // Section active
  // ═══════════════════════════════════════════════════════
  $: section = (() => {
    if ($vueActive === "notifications") return "notifs";
    if ($vueActive === "history") return "history";
    if ($vueActive === "settings") return "settings";
    return "pairs";
  })();

  // ═══════════════════════════════════════════════════════
  // Filtres paires
  // ═══════════════════════════════════════════════════════
  let pairFilter = "all";

  $: filteredPairs = $pairs.filter(p => {
    if ($searchQuery && !p.nom.toLowerCase().includes($searchQuery.toLowerCase())) return false;
    if (pairFilter === "connected" && p.etat !== "connected") return false;
    if (pairFilter === "unread" && !($unreadCounts[p.id] > 0)) return false;
    return true;
  });

  $: totalCount = $pairs.length;
  $: connectedCount = $pairs.filter(p => p.etat === "connected").length;
  $: unreadPairsCount = $pairs.filter(p => $unreadCounts[p.id] > 0).length;

  // ═══════════════════════════════════════════════════════
  // Scan
  // ═══════════════════════════════════════════════════════
  let scanning = false;
  let hideRead = false;
  let autoScanInterval = null;

// ⚡ Scan auto plus fréquent
const SCAN_INTERVAL_MS = 5000;
const SCAN_DUREE_AUTO_S = 1;
const SCAN_DUREE_MANUEL_S = 3;

  async function scan(isAuto = false) {
    if (scanning) return;
    scanning = true;
    try {
      const duree = isAuto ? SCAN_DUREE_AUTO_S : SCAN_DUREE_MANUEL_S;
    const results = await tauri.visibilite.scanner(duree);
      if (!results || results.length === 0) {
        if (!isAuto) toast("Scan", "Aucun pair trouvé", "info");
      } else {
        const addedCount = mergePairs(results);
        if (addedCount > 0) {
          toast("Scan", `${addedCount} nouveau(x) pair(s) détecté(s)`, "success");
        } else if (!isAuto) {
          toast("Scan", `${results.length} pair(s) (déjà connus)`, "info");
        }
      }
    } catch (e) {
      if (!isAuto) toast("Scan", `Erreur : ${e}`, "error");
    } finally {
      scanning = false;
    }
  }

  onMount(() => {
    scan(true);
    // autoScanInterval = setInterval(() => {
//       if (!scanning) scan(true);
//     }, SCAN_INTERVAL_MS);
  });

  onDestroy(() => {
    if (autoScanInterval) clearInterval(autoScanInterval);
  });

  // ═══════════════════════════════════════════════════════
  // Snippet d'icônes (style Lucide)
  // ═══════════════════════════════════════════════════════
  let size = 14;

  // ═══ Snippet : renderIcon(name, size) ═══
  // Utilisé dans le template via {@render icon("refresh")}
</script>

{#snippet icon(name, s = 14)}
  <svg
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="2"
    stroke-linecap="round"
    stroke-linejoin="round"
    width={s}
    height={s}
    aria-hidden="true"
  >
    {#if name === "refresh"}
      <path d="M21 12a9 9 0 11-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/>
      <path d="M21 3v5h-5"/>
    {:else if name === "search"}
      <circle cx="11" cy="11" r="8"/>
      <path d="m21 21-4.35-4.35"/>
    {:else if name === "bell"}
      <path d="M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9"/>
      <path d="M13.73 21a2 2 0 0 1-3.46 0"/>
    {:else if name === "bell-off"}
      <path d="M18.36 6.64A6 6 0 0 0 6.74 5.5"/>
      <path d="M6.74 5.5A6 6 0 0 0 6 8c0 7-3 9-3 9h15.5"/>
      <path d="M13.73 21a2 2 0 0 1-3.46 0"/>
      <line x1="3" y1="3" x2="21" y2="21"/>
    {:else if name === "check"}
      <polyline points="20 6 9 17 4 12"/>
    {:else if name === "clipboard-list"}
      <rect x="8" y="2" width="8" height="4" rx="1" ry="1"/>
      <path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/>
      <path d="M12 11h4"/>
      <path d="M12 16h4"/>
      <path d="M8 11h.01"/>
      <path d="M8 16h.01"/>
    {:else if name === "upload"}
      <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>
      <polyline points="17 8 12 3 7 8"/>
      <line x1="12" y1="3" x2="12" y2="15"/>
    {:else if name === "download"}
      <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>
      <polyline points="7 10 12 15 17 10"/>
      <line x1="12" y1="15" x2="12" y2="3"/>
    {:else if name === "alert-circle"}
      <circle cx="12" cy="12" r="10"/>
      <line x1="12" y1="8" x2="12" y2="12"/>
      <line x1="12" y1="16" x2="12.01" y2="16"/>
    {:else if name === "alert-triangle"}
      <path d="M10.29 3.86L1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"/>
      <line x1="12" y1="9" x2="12" y2="13"/>
      <line x1="12" y1="17" x2="12.01" y2="17"/>
    {:else if name === "user"}
      <path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2"/>
      <circle cx="12" cy="7" r="4"/>
    {:else if name === "globe"}
      <circle cx="12" cy="12" r="10"/>
      <line x1="2" y1="12" x2="22" y2="12"/>
      <path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/>
    {:else if name === "folder"}
      <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>
    {:else if name === "monitor"}
      <rect x="2" y="3" width="20" height="14" rx="2" ry="2"/>
      <line x1="8" y1="21" x2="16" y2="21"/>
      <line x1="12" y1="17" x2="12" y2="21"/>
    {:else if name === "link"}
      <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/>
      <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>
    {:else if name === "radar"}
      <path d="M19.07 4.93A10 10 0 0 0 6.99 3.34"/>
      <path d="M4 6h.01"/>
      <path d="M2.29 9.62A10 10 0 1 0 21.31 8.35"/>
      <path d="M16.24 7.76A6 6 0 1 0 8.23 16.67"/>
      <path d="M12 18h.01"/>
      <path d="M17.99 11.66A6 6 0 0 1 15.77 16.67"/>
      <circle cx="12" cy="12" r="2"/>
      <path d="m13.41 10.59 5.66-5.66"/>
    {:else if name === "inbox"}
      <polyline points="22 12 16 12 14 15 10 15 8 12 2 12"/>
      <path d="M5.45 5.11L2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/>
    {:else if name === "clock"}
      <circle cx="12" cy="12" r="10"/>
      <polyline points="12 6 12 12 16 14"/>
    {:else if name === "settings"}
      <circle cx="12" cy="12" r="3"/>
      <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"/>
    {/if}
  </svg>
{/snippet}

<aside class="secondary">

  {#if section === "pairs"}
    <div class="sec-header">
      <div class="header-left">
        <span class="title">Paires</span>
        <span class="badge-count">{filteredPairs.length}</span>
      </div>
      <button class="scan-btn" class:spinning={scanning} on:click={() => scan(false)} disabled={scanning} title="Scanner">
        {@render icon("refresh", 14)}
      </button>
    </div>

    <div class="sec-search">
      <span class="search-icon">{@render icon("search", 13)}</span>
      <input
        type="text"
        placeholder="Filtrer par nom…"
        value={$searchQuery}
        on:input={(e) => searchQuery.set(e.currentTarget.value)}
      >
    </div>

    <div class="filter-tabs">
      <button class="filter-tab" class:active={pairFilter === "all"} on:click={() => pairFilter = "all"}>
        Tous
        <span class="tab-count">{totalCount}</span>
      </button>
      <button class="filter-tab" class:active={pairFilter === "connected"} on:click={() => pairFilter = "connected"}>
        En conversation
        <span class="tab-count" class:accent={connectedCount > 0}>{connectedCount}</span>
      </button>
      <button class="filter-tab" class:active={pairFilter === "unread"} on:click={() => pairFilter = "unread"}>
        Non lus
        {#if unreadPairsCount > 0}
          <span class="tab-count unread">{unreadPairsCount}</span>
        {/if}
      </button>
    </div>

    <div class="sec-body">
      {#each filteredPairs as p (p.id)}
        <PairCard pair={p} />
      {/each}

      {#if filteredPairs.length === 0}
        <div class="empty-state">
          <div class="empty-icon">
            {#if pairFilter === "connected"}{@render icon("link", 36)}
            {:else if pairFilter === "unread"}{@render icon("bell-off", 36)}
            {:else}{@render icon("radar", 36)}{/if}
          </div>
          <div class="empty-title">
            {#if pairFilter === "connected"}Aucune conversation
            {:else if pairFilter === "unread"}Aucun message non lu
            {:else if $searchQuery}Aucun résultat
            {:else}Aucun pair{/if}
          </div>
          <div class="empty-desc">
            {#if pairFilter === "connected"}Connecte un pair pour démarrer une conversation.
            {:else if pairFilter === "unread"}Tu as lu tous tes messages.
            {:else if $searchQuery}Essaie un autre nom.
            {:else}Vérifie que tu es sur le même Wi-Fi.{/if}
          </div>
        </div>
      {/if}
    </div>

  {:else if section === "notifs"}
    <div class="sec-header">
      <div class="header-left">
        <span class="title">Notifications</span>
        {#if $notifsUnread > 0}
          <span class="badge-count accent">{$notifsUnread}</span>
        {/if}
      </div>
    </div>
    <div class="notif-controls">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={hideRead}>
        <span class="checkmark"></span>
        <span class="checkbox-label">Non lues uniquement</span>
      </label>
      <button class="ghost-btn" on:click={markAllRead} disabled={$notifsUnread === 0}>
        {@render icon("check", 12)}
        Tout marquer lu
      </button>
    </div>
    <div class="sec-body">
      {#each filteredNotifs as n (n.id)}
        <div class="mini-notif" class:unread={n.unread}>
          <div class="mn-icon">{n.icon}</div>
          <div class="mn-content">
            <div class="mn-text">{@html n.text}</div>
            <div class="mn-time">{n.time}</div>
          </div>
          {#if n.unread}
            <div class="unread-dot"></div>
          {/if}
        </div>
      {/each}
      {#if filteredNotifs.length === 0}
        <div class="empty-state">
          <div class="empty-icon">{@render icon("bell", 36)}</div>
          <div class="empty-title">{hideRead ? "Tout lu" : "Aucune notif"}</div>
          <div class="empty-desc">{hideRead ? "Décoche le filtre pour voir toutes les notifications." : "Tu recevras une notification quand un pair se connecte ou t'envoie un fichier."}</div>
        </div>
      {/if}
    </div>

  {:else if section === "history"}
    <div class="sec-header">
      <div class="header-left">
        <span class="title">Historique</span>
        <span class="badge-count">{histTotal}</span>
      </div>
    </div>
    <div class="filter-group">
      <button class="filter-btn" class:active={$histFilter === "all"} on:click={() => histFilter.set("all")}>
        <span class="fb-icon">{@render icon("clipboard-list", 16)}</span>
        <span class="fb-label">Tout</span>
        <span class="fb-count">{histTotal}</span>
      </button>
      <button class="filter-btn" class:active={$histFilter === "sent"} on:click={() => histFilter.set("sent")}>
        <span class="fb-icon">{@render icon("upload", 16)}</span>
        <span class="fb-label">Envoyés</span>
        <span class="fb-count">{histSent}</span>
      </button>
      <button class="filter-btn" class:active={$histFilter === "received"} on:click={() => histFilter.set("received")}>
        <span class="fb-icon">{@render icon("download", 16)}</span>
        <span class="fb-label">Reçus</span>
        <span class="fb-count">{histReceived}</span>
      </button>
      <button class="filter-btn" class:active={$histFilter === "failed"} on:click={() => histFilter.set("failed")}>
        <span class="fb-icon">{@render icon("alert-circle", 16)}</span>
        <span class="fb-label">Échecs</span>
        <span class="fb-count error">{histFailed}</span>
      </button>
    </div>
    <div class="stats-panel">
      <div class="stats-title">RÉSUMÉ</div>
      <div class="stat-line"><span>Total</span><span class="stat-val">{histTotal}</span></div>
      <div class="stat-line"><span>Envoyés</span><span class="stat-val accent">{histSent}</span></div>
      <div class="stat-line"><span>Reçus</span><span class="stat-val magenta">{histReceived}</span></div>
      <div class="stat-line"><span>Échecs</span><span class="stat-val" class:error={histFailed > 0}>{histFailed}</span></div>
    </div>

  {:else if section === "settings"}
    <div class="sec-header">
      <span class="title">Paramètres</span>
    </div>
    <nav class="settings-nav">
      {#each settingsSections as s}
        {#if s.danger}
          <div class="nav-divider"></div>
        {/if}
        <button
          class="nav-item"
          class:active={settingsActive === s.id}
          class:danger={s.danger}
          on:click={() => scrollToSection(s.id)}
        >
          <span class="ni-icon">{@render icon(s.icon, 15)}</span>
          <span class="ni-label">{s.label}</span>
        </button>
      {/each}
    </nav>
    <div class="settings-footer">
      <div class="version-line">
        <span class="v-app">v1.0.0</span>
        <span class="v-core">core v1.0.0</span>
      </div>
    </div>
  {/if}

</aside>

<style>
  .secondary {
    width: 100%;
    flex: 1;
    min-height: 0;
    background: var(--bg-side);
    border-right: 1px solid #1a1a1a;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .sec-header {
    padding: 16px 16px 12px;
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }
  .header-left {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 1;
    min-width: 0;
  }
  .title {
    font-size: 13px;
    font-weight: 700;
    letter-spacing: 0.2px;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .badge-count {
    font-size: 10px;
    padding: 2px 7px;
    background: rgba(255, 255, 255, 0.06);
    color: var(--text-dim);
    border-radius: 10px;
    font-family: "SF Mono", Monaco, monospace;
    font-weight: 600;
    flex-shrink: 0;
  }
  .badge-count.accent {
    background: rgba(77, 208, 225, 0.15);
    color: var(--accent);
  }

  .scan-btn {
    width: 28px;
    height: 28px;
    border-radius: 7px;
    background: var(--bg-elev);
    border: 1px solid var(--border-strong);
    color: var(--text-dim);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: all 0.2s;
    flex-shrink: 0;
  }
  .scan-btn:hover:not(:disabled) {
    background: rgba(77, 208, 225, 0.12);
    border-color: var(--accent-dim);
    color: var(--accent);
  }
  .scan-btn.spinning svg { animation: spin 1.2s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .scan-btn:disabled { opacity: 0.6; cursor: wait; }

  .sec-search {
    padding: 0 12px 10px;
    position: relative;
    flex-shrink: 0;
  }
  .search-icon {
    position: absolute;
    left: 22px;
    top: calc(50% - 5px);
    transform: translateY(-50%);
    color: var(--text-faint);
    pointer-events: none;
    display: flex;
    align-items: center;
  }
  .sec-search input {
    width: 100%;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    color: var(--text);
    padding: 8px 10px 8px 32px;
    border-radius: 7px;
    font-size: 12px;
    outline: none;
    transition: all 0.15s;
  }
  .sec-search input:focus {
    border-color: var(--accent-dim);
    box-shadow: 0 0 0 3px rgba(77, 208, 225, 0.08);
  }

  .filter-tabs {
    display: flex;
    gap: 6px;
    padding: 0 12px 12px;
    flex-wrap: wrap;
    flex-shrink: 0;
  }
  .filter-tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: 12px;
    font-size: 11px;
    font-weight: 500;
    color: var(--text-dim);
    cursor: pointer;
    font-family: inherit;
    transition: all 0.15s;
    white-space: nowrap;
  }
  .filter-tab:hover { border-color: var(--border-strong); color: var(--text); }
  .filter-tab.active {
    background: rgba(77, 208, 225, 0.12);
    border-color: var(--accent-dim);
    color: var(--accent);
  }
  .tab-count {
    font-family: "SF Mono", Monaco, monospace;
    font-size: 10px;
    padding: 0 5px;
    background: rgba(255, 255, 255, 0.06);
    border-radius: 8px;
    min-width: 16px;
    text-align: center;
    color: var(--text-faint);
  }
  .filter-tab.active .tab-count {
    background: rgba(77, 208, 225, 0.2);
    color: var(--accent);
  }
  .tab-count.accent { background: rgba(102, 187, 106, 0.2); color: var(--success); }
  .tab-count.unread { background: rgba(239, 83, 80, 0.2); color: var(--error); }

  .sec-body {
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 0 8px 8px;
    min-height: 0;
  }

  .empty-state { padding: 40px 20px; text-align: center; }
  .empty-icon {
    color: var(--text-faint);
    opacity: 0.4;
    margin-bottom: 12px;
    display: flex;
    justify-content: center;
  }
  .empty-title { font-size: 13px; font-weight: 600; color: var(--text-dim); margin-bottom: 4px; }
  .empty-desc { font-size: 11px; color: var(--text-faint); line-height: 1.5; }

  .notif-controls { padding: 0 12px 12px; display: flex; flex-direction: column; gap: 8px; flex-shrink: 0; }
  .checkbox-row { display: flex; align-items: center; gap: 10px; padding: 8px 10px; background: var(--bg-elev); border: 1px solid var(--border); border-radius: 7px; cursor: pointer; transition: all 0.15s; }
  .checkbox-row:hover { border-color: var(--border-strong); background: var(--bg-hover); }
  .checkbox-row input { display: none; }
  .checkmark { width: 16px; height: 16px; border-radius: 4px; border: 1.5px solid var(--border-strong); background: var(--bg); position: relative; transition: all 0.15s; flex-shrink: 0; }
  .checkbox-row input:checked + .checkmark { background: var(--accent); border-color: var(--accent); }
  .checkbox-row input:checked + .checkmark::after { content: ''; position: absolute; left: 4px; top: 1px; width: 5px; height: 9px; border: solid #000; border-width: 0 2px 2px 0; transform: rotate(45deg); }
  .checkbox-label { font-size: 12px; color: var(--text); font-weight: 500; }
  .ghost-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 7px 10px;
    background: transparent;
    border: 1px solid var(--border-strong);
    color: var(--text-dim);
    border-radius: 6px;
    cursor: pointer;
    font-size: 11px;
    font-weight: 500;
    transition: all 0.15s;
    font-family: inherit;
  }
  .ghost-btn:hover:not(:disabled) { background: var(--bg-hover); border-color: var(--accent-dim); color: var(--accent); }
  .ghost-btn:disabled { opacity: 0.4; cursor: not-allowed; }

  .mini-notif { display: flex; gap: 10px; padding: 11px 12px; background: #131316; border: 1px solid #27272a; border-radius: 9px; margin-bottom: 6px; position: relative; transition: all 0.15s; }
  .mini-notif:hover { border-color: #3f3f46; }
  .mini-notif.unread { background: rgba(77, 208, 225, 0.03); border-left: 2px solid var(--accent); }
  .mn-icon { font-size: 16px; flex-shrink: 0; margin-top: 1px; }
  .mn-content { flex: 1; min-width: 0; }
  .mn-text { font-size: 12px; line-height: 1.45; margin-bottom: 3px; color: var(--text-dim); word-break: break-word; }
  .mini-notif.unread .mn-text { color: var(--text); }
  .mn-time { font-size: 10px; color: var(--text-faint); font-family: "SF Mono", Monaco, monospace; }
  .unread-dot { position: absolute; top: 12px; right: 12px; width: 6px; height: 6px; border-radius: 50%; background: var(--accent); box-shadow: 0 0 8px rgba(77, 208, 225, 0.6); }

  .filter-group { padding: 0 8px 12px; display: flex; flex-direction: column; gap: 2px; flex-shrink: 0; }
  .filter-btn { display: flex; align-items: center; gap: 10px; padding: 9px 10px; background: transparent; border: none; border-radius: 6px; color: var(--text-dim); cursor: pointer; font-size: 13px; text-align: left; transition: all 0.15s; position: relative; font-family: inherit; }
  .filter-btn:hover { background: var(--bg-hover); color: var(--text); }
  .filter-btn.active { background: rgba(77, 208, 225, 0.10); color: var(--accent); font-weight: 600; }
  .filter-btn.active::before { content: ''; position: absolute; left: 0; top: 6px; bottom: 6px; width: 3px; background: var(--accent); border-radius: 0 2px 2px 0; }
  .fb-icon { display: flex; align-items: center; width: 18px; justify-content: center; flex-shrink: 0; }
  .fb-label { flex: 1; }
  .fb-count { font-size: 11px; color: var(--text-faint); font-family: "SF Mono", Monaco, monospace; font-weight: 500; }
  .filter-btn.active .fb-count { color: var(--accent); }
  .fb-count.error { color: var(--error); }

  .stats-panel { margin: 4px 12px 12px; padding: 12px 14px; background: linear-gradient(180deg, #1a1a1c 0%, #131316 100%); border: 1px solid #27272a; border-radius: 9px; flex-shrink: 0; }
  .stats-title { font-size: 9.5px; color: var(--text-faint); text-transform: uppercase; letter-spacing: 0.7px; font-weight: 700; margin-bottom: 10px; }
  .stat-line { display: flex; justify-content: space-between; padding: 4px 0; font-size: 12px; color: var(--text-dim); }
  .stat-val { font-family: "SF Mono", Monaco, monospace; font-size: 12px; color: var(--text); font-weight: 600; }
  .stat-val.accent { color: var(--accent); }
  .stat-val.magenta { color: var(--magenta); }
  .stat-val.error { color: var(--error); }

  .settings-nav { flex: 1; padding: 0 8px; overflow-y: auto; display: flex; flex-direction: column; gap: 2px; min-height: 0; }
  .nav-item { width: 100%; display: flex; align-items: center; gap: 10px; padding: 10px 10px; background: transparent; border: none; border-radius: 6px; color: var(--text-dim); cursor: pointer; font-size: 13px; text-align: left; transition: all 0.15s; position: relative; font-family: inherit; }
  .nav-item:hover { background: var(--bg-hover); color: var(--text); }
  .nav-item.active { background: rgba(77, 208, 225, 0.10); color: var(--accent); font-weight: 600; }
  .nav-item.active::before { content: ''; position: absolute; left: 0; top: 6px; bottom: 6px; width: 3px; background: var(--accent); border-radius: 0 2px 2px 0; }
  .nav-item.danger:hover { background: rgba(239, 83, 80, 0.08); color: var(--error); }
  .nav-item.danger.active { background: rgba(239, 83, 80, 0.12); color: var(--error); }
  .nav-item.danger.active::before { background: var(--error); }
  .ni-icon { display: flex; align-items: center; width: 18px; justify-content: center; flex-shrink: 0; }
  .ni-label { flex: 1; }
  .nav-divider { height: 1px; background: var(--border); margin: 8px 4px; }
  .settings-footer { padding: 12px; border-top: 1px solid var(--border); flex-shrink: 0; }
  .version-line { display: flex; justify-content: space-between; font-size: 10px; color: var(--text-faint); font-family: "SF Mono", Monaco, monospace; }
  .v-core { opacity: 0.6; }

  @media (max-width: 1200px) {
    .sec-header { padding: 14px 14px 10px; }
    .sec-body { padding: 0 6px 6px; }
  }
  @media (max-width: 1000px) {
    .sec-header .title { font-size: 12px; }
    .sec-header { padding: 12px 12px 8px; }
    .sec-search { padding: 0 10px 8px; }
    .filter-tabs { padding: 0 10px 10px; }
    .filter-tab { font-size: 10px; padding: 4px 8px; }
    .filter-btn { padding: 8px 8px; font-size: 12px; }
    .mini-notif { padding: 10px; }
    .mn-text { font-size: 11.5px; }
  }
</style>
