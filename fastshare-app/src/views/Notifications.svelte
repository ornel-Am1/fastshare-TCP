<script>
  import { notifs, notifsUnread, markNotifRead, markAllNotifsRead, clearNotifs } from "../lib/stores.js";

  $: grouped = (() => {
    const groups = { today: [], yesterday: [], older: [] };
    $notifs.forEach(n => groups[n.date] ? groups[n.date].push(n) : groups.older.push(n));
    return groups;
  })();

  const labels = { today: "AUJOURD'HUI", yesterday: "HIER", older: "PLUS ANCIEN" };

  function markRead(id) {
    markNotifRead(id);
  }
</script>

{#snippet icon(name, s = 22)}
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
    {#if name === "bell"}
      <path d="M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9"/>
      <path d="M13.73 21a2 2 0 0 1-3.46 0"/>
    {:else if name === "bell-off"}
      <path d="M18.36 6.64A6 6 0 0 0 6.74 5.5"/>
      <path d="M6.74 5.5A6 6 0 0 0 6 8c0 7-3 9-3 9h15.5"/>
      <path d="M13.73 21a2 2 0 0 1-3.46 0"/>
      <line x1="3" y1="3" x2="21" y2="21"/>
    {/if}
  </svg>
{/snippet}

<div class="notifs-page">
  <div class="notifs">
    <h1>
      <span class="h1-icon">{@render icon("bell", 22)}</span>
      Notifications
      {#if $notifsUnread > 0}
        <span class="badge-count accent">{$notifsUnread}</span>
      {/if}
    </h1>
    <div class="notif-actions">
      <p class="sub">Événements récents de ton réseau</p>
      <div class="notif-btns">
        {#if $notifs.length > 0}
          <button class="notif-btn" on:click={markAllNotifsRead} disabled={$notifsUnread === 0} title="Tout marquer comme lu">
            ✓ Tout lire
          </button>
          <button class="notif-btn danger" on:click={() => { if (confirm("Effacer toutes les notifications ?")) clearNotifs(); }} title="Effacer">
            🗑 Vider
          </button>
        {/if}
      </div>
    </div>

    {#each Object.entries(grouped) as [k, items]}
      {#if items.length > 0}
        <div class="notifs-group">
          <div class="notifs-group-header">
            <span class="gh-label">{labels[k]}</span>
            <span class="gh-count">{items.length}</span>
          </div>
          {#each items as n (n.id)}
            <button class="notif-item" class:unread={n.unread} on:click={() => markRead(n.id)}>
              <div class="n-icon-wrap" class:unread={n.unread}>
                <span class="n-icon">{n.icon}</span>
              </div>
              <div class="n-content">
                <div class="n-text">{@html n.text}</div>
                <div class="n-time">{n.time}</div>
              </div>
              {#if n.unread}
                <div class="n-badge">Nouveau</div>
              {/if}
            </button>
          {/each}
        </div>
      {/if}
    {/each}

    {#if $notifs.length === 0}
      <div class="empty">
        <div class="ep-icon">{@render icon("bell-off", 56)}</div>
        <div class="ep-title">Aucune notification</div>
        <div class="ep-desc">Les événements récents apparaîtront ici.</div>
      </div>
    {/if}

    <p class="footer">Les notifications ne sont pas persistées.</p>
  </div>
</div>

<style>
  .notifs-page {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
  }
  .notifs {
    width: 100%;
    max-width: 780px;
    margin: 0 auto;
    padding: 28px 40px;
  }
  h1 {
    font-size: 22px;
    font-weight: 700;
    margin-bottom: 6px;
    letter-spacing: -0.3px;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .h1-icon { display: flex; align-items: center; color: var(--accent); }
  .sub { font-size: 13px; color: var(--text-dim); margin-bottom: 24px; }

  .notif-actions {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 24px;
  flex-wrap: wrap;
}
.notif-actions .sub { margin-bottom: 0; }
.notif-btns { display: flex; gap: 6px; }
.notif-btn {
  padding: 6px 12px;
  background: var(--bg-elev);
  border: 1px solid var(--border-strong);
  color: var(--text-dim);
  border-radius: 6px;
  cursor: pointer;
  font-size: 11.5px;
  font-family: inherit;
  font-weight: 500;
  transition: all 0.15s;
}
.notif-btn:hover:not(:disabled) {
  background: var(--bg-hover);
  border-color: var(--accent-dim);
  color: var(--accent);
}
.notif-btn:disabled { opacity: 0.4; cursor: not-allowed; }
.notif-btn.danger:hover:not(:disabled) {
  border-color: var(--error);
  color: var(--error);
  background: rgba(239, 83, 80, 0.08);
}
.badge-count {
  font-size: 11px;
  padding: 2px 8px;
  background: rgba(255, 255, 255, 0.06);
  color: var(--text-dim);
  border-radius: 10px;
  font-family: "SF Mono", Monaco, monospace;
  font-weight: 600;
  margin-left: 6px;
}
.badge-count.accent {
  background: rgba(77, 208, 225, 0.15);
  color: var(--accent);
}

.notifs-group { margin-bottom: 28px; }
  .notifs-group-header {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 10px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--border);
  }
  .gh-label {
    font-size: 10.5px;
    color: var(--text-faint);
    font-weight: 700;
    letter-spacing: 0.8px;
  }
  .gh-count {
    font-size: 10px;
    padding: 1px 6px;
    background: var(--bg-elev);
    border-radius: 8px;
    color: var(--text-dim);
    font-family: "SF Mono", Monaco, monospace;
    font-weight: 600;
  }

  .notif-item {
    width: 100%;
    display: flex;
    align-items: flex-start;
    gap: 14px;
    padding: 14px 16px;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 10px;
    margin-bottom: 8px;
    cursor: pointer;
    text-align: left;
    transition: all 0.18s;
    position: relative;
  }
  .notif-item:hover {
    background: var(--bg-hover);
    border-color: var(--border-strong);
    transform: translateY(-1px);
  }
  .notif-item.unread {
    border-left: 3px solid var(--accent);
    background: linear-gradient(90deg, rgba(77, 208, 225, 0.03) 0%, var(--bg-panel) 30%);
  }

  .n-icon-wrap {
    width: 38px;
    height: 38px;
    border-radius: 10px;
    background: var(--bg-elev);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    transition: all 0.2s;
  }
  .n-icon-wrap.unread {
    background: rgba(77, 208, 225, 0.12);
    box-shadow: 0 0 12px rgba(77, 208, 225, 0.15);
  }
  .n-icon { font-size: 18px; }

  .n-content { flex: 1; min-width: 0; }
  .n-text {
    font-size: 13.5px;
    line-height: 1.5;
    margin-bottom: 4px;
    color: var(--text);
  }
  .notif-item.unread .n-text { font-weight: 500; }
  .n-time {
    font-size: 11px;
    color: var(--text-faint);
    font-family: "SF Mono", Monaco, monospace;
  }

  .n-badge {
    position: absolute;
    top: 12px;
    right: 14px;
    font-size: 9px;
    padding: 2px 7px;
    background: var(--accent);
    color: #000;
    border-radius: 8px;
    font-weight: 700;
    letter-spacing: 0.3px;
  }

  .empty {
    text-align: center;
    padding: 80px 40px;
  }
  .ep-icon {
    color: var(--text-faint);
    opacity: 0.25;
    margin-bottom: 16px;
    display: flex;
    justify-content: center;
  }
  .ep-title {
    font-size: 15px;
    font-weight: 600;
    color: var(--text-dim);
    margin-bottom: 6px;
  }
  .ep-desc { font-size: 12px; color: var(--text-faint); }
  .footer {
    text-align: center;
    font-size: 11px;
    color: var(--text-faint);
    margin-top: 32px;
    padding-top: 20px;
    border-top: 1px solid var(--border);
  }

  @media (max-width: 800px) {
    .notifs { padding: 20px 24px; }
    h1 { font-size: 20px; }
    .notif-item { padding: 12px 14px; }
  }
  @media (max-width: 550px) {
    .notifs { padding: 16px 12px; }
    h1 { font-size: 18px; }
    .notif-item { padding: 10px 12px; gap: 10px; }
    .n-icon-wrap { width: 32px; height: 32px; }
    .n-icon { font-size: 15px; }
    .n-text { font-size: 12.5px; }
    .n-time { font-size: 10px; }
    .n-badge { font-size: 8px; padding: 1px 5px; top: 8px; right: 10px; }
  }
</style>
