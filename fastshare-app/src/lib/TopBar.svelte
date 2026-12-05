<script>
  import { createEventDispatcher } from "svelte";
  import { vueActive, moi, logoutCleanup, toast } from "./stores.js";
  import { logout as apiLogout } from "./api.js";

  const dispatch = createEventDispatcher();

  let menuOpen = false;
  let menuEl;

  function goHero() { vueActive.set("hero"); }
  function goSettings() {
    vueActive.set("settings");
    menuOpen = false;
  }

  function toggleMenu(e) {
    e.stopPropagation();
    menuOpen = !menuOpen;
  }

  function closeOnOutside(e) {
    if (menuOpen && menuEl && !menuEl.contains(e.target)) {
      menuOpen = false;
    }
  }

  function toggleSidebar() {
    dispatch("toggleSidebar");
  }

  async function handleLogout() {
    menuOpen = false;
    if (!confirm("Se déconnecter de FastShare ?\n\nTa session sera fermée. Ton compte reste sauvegardé sur disque.")) return;
    try {
      await apiLogout();
    } catch {
      // silencieux
    }
    logoutCleanup();
    toast("Déconnecté", "À bientôt !", "info");
  }
</script>

{#snippet icon(name, s = 15)}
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
    {#if name === "settings"}
      <circle cx="12" cy="12" r="3"/>
      <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"/>
    {:else if name === "log-out"}
      <path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/>
      <polyline points="16 17 21 12 16 7"/>
      <line x1="21" y1="12" x2="9" y2="12"/>
    {:else if name === "menu"}
      <line x1="3" y1="6" x2="21" y2="6"/>
      <line x1="3" y1="12" x2="21" y2="12"/>
      <line x1="3" y1="18" x2="21" y2="18"/>
    {/if}
  </svg>
{/snippet}

<svelte:window on:click={closeOnOutside} />

<div class="top-bar">
  <div class="top-left">
    <button class="hamburger" on:click={toggleSidebar} aria-label="Menu">
      {@render icon("menu", 18)}
    </button>

    <div class="app-title" on:click={goHero} role="button" tabindex="0" on:keydown={(e) => e.key === "Enter" && goHero()}>
      <div class="logo">⚡</div>
      <span class="brand-text">FastShare</span>
    </div>
  </div>

  <div class="user-menu" bind:this={menuEl}>
    <button class="user-profile" class:open={menuOpen} on:click={toggleMenu}>
      <div class="avatar">{$moi.pseudo ? $moi.pseudo[0].toUpperCase() : "?"}</div>
      <div class="user-name">{$moi.pseudo || "Invité"}</div>
      <svg class="chevron" class:open={menuOpen} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" width="12" height="12">
        <polyline points="6 9 12 15 18 9"/>
      </svg>
    </button>

    {#if menuOpen}
      <div class="dropdown">
        <button class="dd-item" on:click={goSettings}>
          <span class="dd-icon">{@render icon("settings", 15)}</span>
          <span class="dd-label">Paramètres</span>
        </button>
        <div class="dd-divider"></div>
        <button class="dd-item danger" on:click={handleLogout}>
          <span class="dd-icon">{@render icon("log-out", 15)}</span>
          <span class="dd-label">Se déconnecter</span>
        </button>
      </div>
    {/if}
  </div>
</div>

<style>
  .top-bar {
    height: var(--topbar-h);
    flex-shrink: 0;
    background: var(--bg-rail);
    border-bottom: 1px solid #1a1a1a;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 24px;
    position: relative;
    z-index: 100;
    transition: height 0.2s ease, padding 0.2s ease;
  }

  .top-left {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    flex: 1;
  }

  .hamburger {
    display: none;
    width: 36px;
    height: 36px;
    border-radius: 8px;
    background: transparent;
    border: 1px solid var(--border-strong);
    color: var(--text-dim);
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    transition: all 0.15s;
    cursor: pointer;
  }
  .hamburger:hover {
    background: var(--bg-hover);
    border-color: var(--accent-dim);
    color: var(--accent);
  }

  .app-title {
    display: flex;
    align-items: center;
    gap: 14px;
    cursor: pointer;
    transition: transform 0.1s;
    flex-shrink: 0;
  }
  .app-title:hover { transform: translateY(-2px); }

  .logo {
    width: 42px;
    height: 42px;
    border-radius: 12px;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 22px;
    color: #000;
    background: var(--accent);
    border: 3px solid #000;
    box-shadow: 6px 6px 0 #000;
    transition: all 0.1s;
    flex-shrink: 0;
  }
  .app-title:hover .logo {
    transform: translate(3px, 3px);
    box-shadow: 3px 3px 0 #000;
  }

  .brand-text {
    font-size: 28px;
    font-weight: 900;
    letter-spacing: 1px;
    text-transform: uppercase;
    font-family: "Trebuchet MS", "Arial Black", sans-serif;
    color: #fff;
    -webkit-text-stroke: 2px #000;
    text-shadow:
      1px 1px 0 #000, 2px 2px 0 #000, 3px 3px 0 #000,
      4px 4px 0 #000, 5px 5px 0 #000, 6px 6px 0 var(--accent);
    transition: all 0.1s;
    white-space: nowrap;
  }
  .app-title:hover .brand-text {
    transform: translate(2px, 2px);
    text-shadow:
      1px 1px 0 #000, 2px 2px 0 #000, 3px 3px 0 #000,
      4px 4px 0 var(--accent);
  }

  .user-menu {
    position: relative;
    flex-shrink: 0;
  }

  .user-profile {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 12px 6px 6px;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 24px;
    cursor: pointer;
    transition: all 0.2s;
    font-family: inherit;
    color: var(--text);
  }
  .user-profile:hover {
    background: var(--bg-hover);
    border-color: var(--border-strong);
  }
  .user-profile.open {
    background: var(--bg-hover);
    border-color: var(--accent-dim);
    box-shadow: 0 0 0 3px rgba(77, 208, 225, 0.08);
  }

  .avatar {
    width: 34px;
    height: 34px;
    border-radius: 50%;
    background: linear-gradient(135deg, #fff, var(--accent));
    color: #000;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 15px;
    font-weight: 700;
    flex-shrink: 0;
  }

  .user-name {
    font-size: 13.5px;
    font-weight: 600;
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .chevron {
    color: var(--text-dim);
    transition: transform 0.2s;
    margin-left: 2px;
    flex-shrink: 0;
  }
  .chevron.open {
    transform: rotate(180deg);
    color: var(--accent);
  }

  .dropdown {
    position: absolute;
    top: calc(100% + 8px);
    right: 0;
    min-width: 200px;
    background: #1a1a1c;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    padding: 6px;
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.6);
    animation: dropdownIn 0.15s ease;
    z-index: 1000;
  }
  @keyframes dropdownIn {
    from { opacity: 0; transform: translateY(-6px); }
    to { opacity: 1; transform: translateY(0); }
  }
  .dd-item {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 9px 12px;
    background: transparent;
    border: none;
    border-radius: 7px;
    color: var(--text);
    cursor: pointer;
    font-family: inherit;
    font-size: 13px;
    text-align: left;
    transition: all 0.15s;
  }
  .dd-item:hover {
    background: var(--bg-hover);
    color: var(--accent);
  }
  .dd-item.danger { color: var(--text-dim); }
  .dd-item.danger:hover {
    background: rgba(239, 83, 80, 0.10);
    color: var(--error);
  }
  .dd-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    flex-shrink: 0;
  }
  .dd-label { flex: 1; font-weight: 500; }
  .dd-divider {
    height: 1px;
    background: var(--border);
    margin: 4px 6px;
  }

  @media (max-width: 1000px) {
    .top-bar { padding: 0 18px; }
    .brand-text { font-size: 24px; -webkit-text-stroke: 1.5px #000; }
    .logo { width: 38px; height: 38px; font-size: 20px; }
  }

  @media (max-width: 800px) {
    .top-bar { padding: 0 14px; }
    .brand-text { font-size: 20px; -webkit-text-stroke: 1px #000; }
    .logo { width: 34px; height: 34px; font-size: 18px; border-width: 2.5px; box-shadow: 5px 5px 0 #000; }
    .avatar { width: 30px; height: 30px; font-size: 13px; }
    .user-name { font-size: 12.5px; max-width: 100px; }
  }

  @media (max-width: 700px) {
    .hamburger { display: flex; }
    .top-bar { padding: 0 12px; }
  }

  @media (max-width: 550px) {
    .brand-text { display: none; }
    .logo { width: 32px; height: 32px; font-size: 17px; }
    .user-name { display: none; }
    .user-profile { padding: 4px; border-radius: 50%; }
    .chevron { display: none; }
    .avatar { width: 32px; height: 32px; font-size: 14px; }
  }
</style>
