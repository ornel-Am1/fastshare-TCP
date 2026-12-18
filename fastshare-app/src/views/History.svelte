<script>
import { onMount } from "svelte";
import { historique, histGrouping, histLayout, histFilter, toast } from "../lib/stores.js";
import { tauri } from "../lib/tauri.js";

let vidageBusy = false;

async function viderHistorique() {
  if (vidageBusy || !$historique.length) return;
  const ok = window.confirm(
    "Vider tout l'historique ? Cette action supprime définitivement toutes les entrées enregistrées."
  );
  if (!ok) return;
  vidageBusy = true;
  try {
    await tauri.historique.vider();
    historique.set([]);
    toast("Historique vidé", "Toutes les entrées ont été supprimées.", "success");
  } catch (e) {
    toast("Échec", `Impossible de vider l'historique : ${e.message || e}`, "error");
  } finally {
    vidageBusy = false;
  }
}

onMount(async () => {
  try {
    const h = await tauri.historique.lister();
    if (h && h.length) historique.set(h);
  } catch (e) {
    console.error("[History] Erreur chargement:", e);
  }
});

$: items = $historique.filter(h => $histFilter === "all" || h.type === $histFilter);

$: grouped = (() => {
  try {
    const grouping = $histGrouping;
    if (grouping === "none") return [{ label: null, items }];
    
    const keyFn = { date: h => h.date_key, pair: h => h.pair, type: h => h.type }[grouping];
    const labels = {
      date: { today: "Aujourd'hui", yesterday: "Hier", older: "Plus ancien" },
      type: { sent: "Envoyés", received: "Reçus", failed: "Échecs" },
    };
    
    const groups = {};
    items.forEach(h => {
      const k = keyFn(h) || "Autre";
      if (!groups[k]) groups[k] = [];
      groups[k].push(h);
    });
    
    return Object.entries(groups).map(([k, list]) => ({
      label: (labels[grouping] && labels[grouping][k]) || k,
      items: list,
    }));
  } catch (e) {
    console.error("[History] Erreur group:", e);
    return [{ label: "Erreur", items }];
  }
})();

function dirPillInfo(type) {
  const map = {
    sent: { icon: "upload", label: "Envoyé", cls: "sent" },
    received: { icon: "download", label: "Reçu", cls: "received" },
    failed: { icon: "alert-circle", label: "Échec", cls: "failed" },
  };
  return map[type] || map.sent;
}

function hashInfo(integrite) {
  return integrite === "ok"
    ? { icon: "check", label: "BLAKE3", cls: "ok" }
    : { icon: "alert-circle", label: "Échec", cls: "bad" };
}
</script>

{#snippet icon(name, s = 16)}
<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" width={s} height={s}>
  {#if name === "history"}
    <path d="M3 3v5h5"/><path d="M3.05 13A9 9 0 1 0 6 5.3L3 8"/><path d="M12 7v5l4 2"/>
  {:else if name === "upload"}
    <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/>
  {:else if name === "download"}
    <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/>
  {:else if name === "alert-circle"}
    <circle cx="12" cy="12" r="10"/><line x1="12" y1="8" x2="12" y2="12"/><line x1="12" y1="16" x2="12.01" y2="16"/>
  {:else if name === "check"}
    <polyline points="20 6 9 17 4 12"/>
  {:else if name === "clipboard-list"}
    <rect x="8" y="2" width="8" height="4" rx="1" ry="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/><path d="M12 11h4"/><path d="M12 16h4"/><path d="M8 11h.01"/><path d="M8 16h.01"/>
  {/if}
</svg>
{/snippet}

<div class="hist">
  <h1>
    <span class="h1-icon">{@render icon("history", 22)}</span>
    Historique
    {#if items.length > 0}
      <button
        class="hist-clear"
        on:click={viderHistorique}
        disabled={vidageBusy}
        title="Supprimer définitivement tout l'historique"
      >
        {#if vidageBusy}Suppression…{:else}Vider l'historique{/if}
      </button>
    {/if}
  </h1>
  <p class="sub">Tous les transferts de toutes les conversations</p>

  <div class="hist-controls">
    <div class="hist-control-group">
      <span class="label">Regroupement</span>
      <div class="hist-btn-group">
        <button class:active={$histGrouping === "none"} on:click={() => histGrouping.set("none")}>Aucun</button>
        <button class:active={$histGrouping === "date"} on:click={() => histGrouping.set("date")}>Date</button>
        <button class:active={$histGrouping === "pair"} on:click={() => histGrouping.set("pair")}>Pair</button>
        <button class:active={$histGrouping === "type"} on:click={() => histGrouping.set("type")}>Type</button>
      </div>
    </div>
    <div class="hist-control-group">
      <span class="label">Disposition</span>
      <div class="hist-btn-group">
        <button class:active={$histLayout === "table"} on:click={() => histLayout.set("table")}>Tableau</button>
        <button class:active={$histLayout === "cards"} on:click={() => histLayout.set("cards")}>Cartes</button>
        <button class:active={$histLayout === "timeline"} on:click={() => histLayout.set("timeline")}>Timeline</button>
      </div>
    </div>
    <div class="hist-control-group">
      <span class="label">Filtre</span>
      <div class="hist-btn-group">
        <button class:active={$histFilter === "all"} on:click={() => histFilter.set("all")}>Tout</button>
        <button class:active={$histFilter === "sent"} on:click={() => histFilter.set("sent")}>Envoyés</button>
        <button class:active={$histFilter === "received"} on:click={() => histFilter.set("received")}>Reçus</button>
        <button class:active={$histFilter === "failed"} on:click={() => histFilter.set("failed")}>Échecs</button>
      </div>
    </div>
  </div>

  {#if items.length === 0}
    <div class="empty-page">
      <div class="ep-icon">{@render icon("history", 56)}</div>
      <h3>Aucun transfert</h3>
      <p>Les fichiers échangés apparaîtront ici.</p>
    </div>
  {:else}
    {#each grouped as g}
      {#if g.label}
        <div class="hist-group-header">{g.label} <span class="count">({g.items.length})</span></div>
      {/if}

      {#if $histLayout === "table"}
        <table class="hist-table">
          <thead>
            <tr><th>Date</th><th>Type</th><th>Fichier</th><th>Taille</th><th>Pair</th><th>Intégrité</th></tr>
          </thead>
          <tbody>
            {#each g.items as h}
              {@const dp = dirPillInfo(h.type)}
              {@const hp = hashInfo(h.integrite)}
              <tr>
                <td class="dim">{h.date}</td>
                <td><span class="dir-pill {dp.cls}">{@render icon(dp.icon, 11)} {dp.label}</span></td>
                <td><div class="col-file"><span class="file-emoji">{h.icon}</span><span class="name">{h.nom}</span></div></td>
                <td class="dim">{h.taille}</td>
                <td>{h.pair}</td>
                <td><span class="hash-{hp.cls}">{@render icon(hp.icon, 11)} {hp.label}</span></td>
              </tr>
            {/each}
          </tbody>
        </table>
      {:else if $histLayout === "cards"}
        <div class="hist-cards">
          {#each g.items as h}
            {@const dp = dirPillInfo(h.type)}
            <div class="hist-card">
              <div class="hc-top">
                <div class="hc-icon">{h.icon}</div>
                <div class="hc-info">
                  <div class="hc-name">{h.nom}</div>
                  <div class="hc-meta">{h.taille} · {h.pair}</div>
                </div>
              </div>
              <div class="hc-bottom">
                <span class="dim">{h.date}</span>
                <span class="dir-pill {dp.cls}">{@render icon(dp.icon, 11)} {dp.label}</span>
              </div>
            </div>
          {/each}
        </div>
      {:else}
        <div class="hist-timeline">
          {#each g.items as h}
            {@const dp = dirPillInfo(h.type)}
            {@const hp = hashInfo(h.integrite)}
            <div class="tl-item">
              <div class="tl-dot {dp.cls}"></div>
              <div class="tl-content">
                <div class="tl-header">
                  <span class="tl-emoji">{h.icon}</span>
                  <span class="tl-name">{h.nom}</span>
                  <span class="tl-date">{h.date}</span>
                </div>
                <div class="tl-meta">
                  <span>{h.taille} · {h.pair}</span>
                  <span class="hash-{hp.cls}">{@render icon(hp.icon, 11)} {hp.label}</span>
                </div>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    {/each}
  {/if}
</div>

<style>
  .hist { height: 100%; display: flex; flex-direction: column; overflow-y: auto; padding: 20px 32px; overflow-y: auto; flex: 1; }
  .hist h1 {
    font-size: 22px;
    font-weight: 600;
    margin-bottom: 8px;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .h1-icon { display: flex; align-items: center; color: var(--accent); }
  .hist-clear {
    margin-left: auto;
    padding: 6px 12px;
    border-radius: 7px;
    border: 1px solid var(--border);
    background: var(--bg-elev);
    color: var(--text-dim);
    font-family: inherit;
    font-size: 11px;
    cursor: pointer;
    white-space: nowrap;
  }
  .hist-clear:hover:not(:disabled) {
    border-color: var(--error, #e57373);
    color: var(--error, #e57373);
  }
  .hist-clear:disabled { opacity: 0.6; cursor: default; }
  .hist .sub { font-size: 13px; color: var(--text-dim); margin-bottom: 20px; }

  .hist-controls {
    display: flex;
    gap: 16px;
    margin-bottom: 20px;
    padding: 12px 16px;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 10px;
    flex-wrap: wrap;
  }
  .hist-control-group { display: flex; align-items: center; gap: 8px; }
  .label {
    font-size: 10px;
    color: var(--text-faint);
    text-transform: uppercase;
    letter-spacing: 0.5px;
    font-weight: 600;
  }
  .hist-btn-group {
    display: flex;
    gap: 2px;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 2px;
  }
  .hist-btn-group button {
    background: transparent;
    border: none;
    color: var(--text-dim);
    padding: 5px 10px;
    border-radius: 4px;
    cursor: pointer;
    font-size: 11px;
    font-family: inherit;
  }
  .hist-btn-group button:hover { color: var(--text); }
  .hist-btn-group button.active {
    background: rgba(77, 208, 225, 0.15);
    color: var(--accent);
  }

  .hist-group-header {
    font-size: 11px;
    color: var(--text-faint);
    text-transform: uppercase;
    letter-spacing: 0.5px;
    font-weight: 600;
    margin: 20px 0 10px;
    display: flex;
    gap: 8px;
  }

  /* ═══ TABLE ═══ */
  .hist-table { width: 100%; border-collapse: collapse; font-size: 13px; }
  .hist-table th {
    text-align: left;
    padding: 10px 8px;
    font-size: 11px;
    color: var(--text-faint);
    text-transform: uppercase;
    letter-spacing: 0.5px;
    border-bottom: 1px solid var(--border);
  }
  .hist-table td {
    padding: 11px 8px;
    border-bottom: 1px solid var(--border);
    vertical-align: middle;
  }
  .hist-table tr:hover td { background: var(--bg-hover); }
  .hist-table .col-file { display: flex; align-items: center; gap: 10px; }
  .file-emoji { font-size: 15px; }
  .hist-table .col-file .name { font-weight: 500; }
  .dim {
    color: var(--text-faint);
    font-size: 11px;
    font-family: "SF Mono", Monaco, monospace;
  }

  /* ═══ PILLS ═══ */
  .dir-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 9px;
    border-radius: 10px;
    font-size: 10px;
    font-weight: 600;
  }
  .dir-pill.sent {
    background: rgba(77, 208, 225, 0.12);
    color: var(--accent);
  }
  .dir-pill.received {
    background: rgba(206, 147, 216, 0.12);
    color: var(--magenta);
  }
  .dir-pill.failed {
    background: rgba(239, 83, 80, 0.12);
    color: var(--error);
  }

  .hash-ok {
    color: var(--success);
    font-size: 11px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .hash-bad {
    color: var(--error);
    font-size: 11px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  /* ═══ CARDS ═══ */
  .hist-cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
    gap: 12px;
  }
  .hist-card {
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 16px;
    transition: all 0.15s;
  }
  .hist-card:hover { border-color: var(--border-strong); }
  .hc-top { display: flex; gap: 12px; margin-bottom: 12px; }
  .hc-icon { font-size: 24px; }
  .hc-info { flex: 1; min-width: 0; }
  .hc-name {
    font-size: 13px;
    font-weight: 600;
    margin-bottom: 4px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hc-meta {
    font-size: 11px;
    color: var(--text-faint);
    font-family: "SF Mono", Monaco, monospace;
  }
  .hc-bottom {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding-top: 10px;
    border-top: 1px solid var(--border);
  }

  /* ═══ TIMELINE ═══ */
  .hist-timeline { position: relative; padding-left: 24px; }
  .hist-timeline::before {
    content: '';
    position: absolute;
    left: 7px;
    top: 8px;
    bottom: 8px;
    width: 2px;
    background: var(--border);
  }
  .tl-item { position: relative; padding-bottom: 20px; }
  .tl-dot {
    position: absolute;
    left: -24px;
    top: 4px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--bg-panel);
    border: 2px solid var(--accent);
  }
  .tl-dot.received { border-color: var(--magenta); }
  .tl-dot.failed { border-color: var(--error); }
  .tl-content {
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 14px;
  }
  .tl-header {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 6px;
  }
  .tl-emoji { font-size: 15px; }
  .tl-name { font-size: 13px; font-weight: 600; flex: 1; }
  .tl-date {
    font-size: 11px;
    color: var(--text-faint);
    font-family: "SF Mono", Monaco, monospace;
  }
  .tl-meta {
    display: flex;
    justify-content: space-between;
    font-size: 11px;
    color: var(--text-faint);
    font-family: "SF Mono", Monaco, monospace;
  }

  /* ═══ EMPTY ═══ */
  .empty-page {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 60px 40px;
    text-align: center;
    color: var(--text-faint);
  }
  .ep-icon {
    color: var(--text-faint);
    opacity: 0.25;
    margin-bottom: 16px;
  }
  .empty-page h3 {
    font-size: 16px;
    font-weight: 600;
    color: var(--text-dim);
    margin-bottom: 8px;
  }
  .empty-page p { font-size: 13px; max-width: 360px; line-height: 1.6; }

  @media (max-width: 1000px) {
    .hist { height: 100%; display: flex; flex-direction: column; overflow-y: auto; padding: 20px 24px; }
    .hist-controls { gap: 12px; }
  }

  @media (max-width: 800px) {
    .hist { height: 100%; display: flex; flex-direction: column; overflow-y: auto; padding: 16px 18px; }
    .hist h1 { font-size: 20px; }
    .hist-controls {
      flex-direction: column;
      align-items: stretch;
      gap: 10px;
    }
    .hist-control-group { justify-content: space-between; }
    .hist-btn-group { flex: 1; justify-content: flex-end; }
    .hist-table { font-size: 12px; }
    .hist-table th, .hist-table td { padding: 8px 6px; }
    .hist-cards { grid-template-columns: 1fr; }
  }

  @media (max-width: 550px) {
    .hist { height: 100%; display: flex; flex-direction: column; overflow-y: auto; padding: 12px; }
    .hist h1 { font-size: 18px; margin-bottom: 6px; }
    .hist .sub { font-size: 12px; margin-bottom: 16px; }
    .hist-table th, .hist-table td { padding: 7px 8px; }
    .hist-btn-group button {
      padding: 4px 8px;
      font-size: 10.5px;
    }
    .hist-card { padding: 12px; }
    .hc-name { font-size: 12px; }
    .hc-meta { font-size: 10px; }
    .tl-content { padding: 10px; }
    .tl-name { font-size: 12px; }
    .tl-date { font-size: 10px; }
  }
</style>