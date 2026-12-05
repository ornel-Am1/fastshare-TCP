<script>
  import { vueActive, notifsUnread } from "./stores.js";

  const items = [
    { id: "discovery", label: "Découverte" },
    { id: "notifications", label: "Notifs", badge: true },
    { id: "history", label: "Historique" },
    { id: "settings", label: "Paramètres" },
  ];

  function go(id) {
    vueActive.set(id);
  }
</script>

<nav class="icon-rail">
  {#each items as item, i}
    {#if i === 3}
      <div class="rail-divider"></div>
    {/if}
    <button
      class="rail-btn"
      class:active={$vueActive === item.id || (item.id === "discovery" && ["chat", "transfert", "periph"].includes($vueActive))}
      on:click={() => go(item.id)}
      title={item.label}
    >
      <span class="rail-icon">
        {#if item.id === "discovery"}
          <!-- Compass -->
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="12" cy="12" r="10"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/>
          </svg>
        {:else if item.id === "notifications"}
          <!-- Bell -->
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <path d="M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9"/><path d="M13.73 21a2 2 0 0 1-3.46 0"/>
          </svg>
        {:else if item.id === "history"}
          <!-- Clock -->
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/>
          </svg>
        {:else if item.id === "settings"}
    <!-- Settings / Sliders -->
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
      <line x1="4" y1="21" x2="4" y2="14"></line>
      <line x1="4" y1="10" x2="4" y2="3"></line>
      <line x1="12" y1="21" x2="12" y2="12"></line>
      <line x1="12" y1="8" x2="12" y2="3"></line>
      <line x1="20" y1="21" x2="20" y2="16"></line>
      <line x1="20" y1="12" x2="20" y2="3"></line>
      <line x1="1" y1="14" x2="7" y2="14"></line>
      <line x1="9" y1="8" x2="15" y2="8"></line>
      <line x1="17" y1="16" x2="23" y2="16"></line>
    </svg>
  {/if}
      </span>
      <span class="rail-text">{item.label}</span>
      {#if item.badge && $notifsUnread > 0}
        <span class="rail-badge">{$notifsUnread}</span>
      {/if}
    </button>
  {/each}
</nav>

<style>
  .icon-rail {
    width: var(--rail-w);
    flex-shrink: 0;
    background: var(--bg-rail);
    border-right: 1px solid #1a1a1a;
    display: flex;
    flex-direction: column;
    padding: 16px 0;
    gap: 4px;
    align-items: center;
    transition: width 0.2s ease, padding 0.2s ease;
  }

  .rail-btn {
    width: 72px;
    padding: 10px 0;
    border-radius: 10px;
    background: transparent;
    border: none;
    color: var(--text-dim);
    cursor: pointer;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    font-size: 10px;
    font-weight: 500;
    transition: all 0.15s;
    position: relative;
    font-family: inherit;
  }
  .rail-btn:hover { background: rgba(255, 255, 255, 0.06); color: var(--text); }
  .rail-btn.active { background: rgba(77, 208, 225, 0.15); color: var(--accent); }
  .rail-btn.active::before {
    content: '';
    position: absolute;
    left: -6px;
    top: 50%;
    transform: translateY(-50%);
    width: 3px;
    height: 24px;
    background: var(--accent);
    border-radius: 0 2px 2px 0;
  }

  .rail-icon {
    width: 22px;
    height: 22px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .rail-icon svg {
    width: 100%;
    height: 100%;
  }

  .rail-text { text-transform: uppercase; letter-spacing: 0.4px; }

  .rail-badge {
    position: absolute;
    top: 2px;
    right: 14px;
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    background: var(--accent);
    color: #000;
    font-size: 9px;
    font-weight: 700;
    border-radius: 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    font-family: "SF Mono", Monaco, monospace;
  }

  .rail-divider {
    height: 1px;
    background: #232323;
    margin: 8px auto;
    width: 40px;
  }

  /* ═══════════════ RESPONSIVE ═══════════════ */
  @media (max-width: 1200px) {
    .rail-btn { width: 64px; }
    .rail-icon { width: 20px; height: 20px; }
  }

  @media (max-width: 1000px) {
    .rail-btn { width: 56px; padding: 8px 0; }
    .rail-icon { width: 18px; height: 18px; }
    .rail-text { font-size: 9px; }
    .icon-rail { padding: 12px 0; }
    .rail-badge { right: 10px; }
  }

  @media (max-width: 800px) {
    .icon-rail { padding: 8px 0; }
    .rail-btn { width: 48px; padding: 8px 0; }
    .rail-icon { width: 18px; height: 18px; }
    .rail-text { font-size: 8px; letter-spacing: 0.2px; }
    .rail-btn.active::before { left: -4px; height: 18px; }
  }

  @media (max-width: 700px) {
    .rail-text { display: none; }
    .rail-btn { width: 46px; padding: 10px 0; gap: 0; }
    .rail-icon { width: 20px; height: 20px; }
    .rail-badge { top: 2px; right: 6px; font-size: 8px; min-width: 14px; height: 14px; }
  }
</style>
