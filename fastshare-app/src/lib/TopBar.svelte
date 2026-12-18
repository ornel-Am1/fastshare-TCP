<script>
  import { createEventDispatcher, onMount } from "svelte";
  import {
    vueActive,
    moi,
    pairs,
    pairActif,
    transfertsActifs,
    debitReseau,
    statut,
    rafraichirStatut,
    mettreEnPause,
    reprendreTransfert,
    terminerTransfert,
    logoutCleanup,
    toast,
    compteCharge,
  } from "./stores.js";
  import { tauri } from "./tauri.js";

  const dispatch = createEventDispatcher();

  let menuOpen = false;
  let menuEl;
  let transfersOpen = false;
  let tfEl;

  const isTauri = typeof window !== "undefined" && !!window.__TAURI__;

  $: serverOn = $statut.serveur_actif;
  $: netState = !isTauri ? "mock" : serverOn ? "on" : "off";
  $: netLabel = !isTauri
    ? "Mode maquette"
    : serverOn
      ? "Serveur actif"
      : "Serveur inactif";
  $: netPort = isTauri && serverOn && $moi.port ? $moi.port : null;

  onMount(() => {
    rafraichirStatut();

    const onFocus = () => rafraichirStatut();
    const onVisible = () => {
      if (!document.hidden) rafraichirStatut();
    };
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onVisible);

    return () => {
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("visibilitychange", onVisible);
    };
  });

  function goHero() { vueActive.set("hero"); }
  function goSettings() {
    vueActive.set("settings");
    menuOpen = false;
    transfersOpen = false;
  }

  function toggleMenu(e) {
    e.stopPropagation();
    menuOpen = !menuOpen;
    transfersOpen = false;
  }

  function toggleTransfers(e) {
    e.stopPropagation();
    transfersOpen = !transfersOpen;
    menuOpen = false;
  }

  function closeOnOutside(e) {
    if (menuOpen && menuEl && !menuEl.contains(e.target)) {
      menuOpen = false;
    }
    if (transfersOpen && tfEl && !tfEl.contains(e.target)) {
      transfersOpen = false;
    }
  }

  function closeOnEscape(e) {
    if (e.key === "Escape") {
      menuOpen = false;
      transfersOpen = false;
    }
  }

  function fmtSize(bytes) {
    if (!bytes || bytes <= 0) return "—";
    if (bytes < 1024) return `${bytes} o`;
    if (bytes < 1048576) return `${(bytes / 1024).toFixed(1)} Ko`;
    if (bytes < 1073741824) return `${(bytes / 1048576).toFixed(1)} Mo`;
    return `${(bytes / 1073741824).toFixed(2)} Go`;
  }

  function fmtDebit(bps) {
    if (!bps || bps < 1) {
      return { valeur: "0", unite: "Mo/s", texte: "0 Mo/s" };
    }
    if (bps < 1024) {
      const v = String(Math.round(bps));
      return { valeur: v, unite: "o/s", texte: `${v} o/s` };
    }
    if (bps < 1048576) {
      const v = (bps / 1024).toFixed(1);
      return { valeur: v, unite: "Ko/s", texte: `${v} Ko/s` };
    }
    const v = (bps / 1048576).toFixed(1);
    return { valeur: v, unite: "Mo/s", texte: `${v} Mo/s` };
  }

  $: debit = fmtDebit($debitReseau.total);
  $: debitTitle =
    `Débit réseau — envoi ${fmtDebit($debitReseau.envoi).texte}` +
    ` · réception ${fmtDebit($debitReseau.reception).texte}`;

  // Le panneau ne montre que la relation avec le pair actif. Le débit de la
  // pastille reste, lui, un indicateur réseau global.
  $: transfertsPair = $pairActif
    ? $transfertsActifs.filter((t) => transferPair(t)?.id === $pairActif.id)
    : [];
  $: nbActifsPair = transfertsPair.length;

  function pct(t) {
    if (!t.total) return 0;
    return Math.min(100, Math.round((t.envoye / t.total) * 100));
  }

  function isPaused(t) {
    return t.etat === "pause" || t.enPause;
  }

  function transferPair(t) {
    const cible = (t.pair_pseudo || "").trim().toLowerCase();
    const correspond = (p) =>
      [p.nom, p.pseudo, p.device_id].some(
        (v) => (v || "").trim().toLowerCase() === cible
      );
    return $pairs.find(correspond) || ($pairActif && correspond($pairActif) ? $pairActif : null);
  }

  async function togglePause(t) {
    const paused = isPaused(t);
    if (paused) reprendreTransfert(t.nom, t.pair_pseudo);
    else mettreEnPause(t.nom, t.pair_pseudo);

    try {
      const pair = transferPair(t);
      if (paused) await tauri.fichiers.reprendre(pair?.id, t.nom);
      else await tauri.fichiers.pause(pair?.id, t.nom);
    } catch (e) {
      if (paused) mettreEnPause(t.nom, t.pair_pseudo);
      else reprendreTransfert(t.nom, t.pair_pseudo);
      toast("Erreur", `Pause/reprise : ${e.message || e}`, "error");
    }
  }

  async function cancelTransfer(t) {
    if (!confirm(`Annuler le transfert de « ${t.nom} » ?`)) return;
    try {
      const pair = transferPair(t);
      await tauri.fichiers.annuler(pair?.id, t.nom);
      terminerTransfert(t.nom, t.pair_pseudo, "annule");
      toast("Transfert annulé", t.nom, "warning");
    } catch (e) {
      toast("Erreur", `Annulation : ${e.message || e}`, "error");
    }
  }

  function openTransfersPage() {
    transfersOpen = false;
    if (!$pairActif) {
      toast(
        "Aucun pair",
        "Sélectionne un pair pour ouvrir sa page Transferts.",
        "warning"
      );
      vueActive.set("discovery");
      return;
    }
    if ($pairActif.etat !== "connected") {
      toast(
        "Pair non connecté",
        `Reconnecte ${$pairActif.nom} pour ouvrir sa page Transferts.`,
        "warning"
      );
      vueActive.set("discovery");
      return;
    }
    vueActive.set("transfert");
  }

  function toggleSidebar() {
    dispatch("toggleSidebar");
  }

  async function handleLogout() {
    menuOpen = false;
    if (!confirm("Se déconnecter de FastShare ?\n\nTa session sera fermée. Ton compte reste sauvegardé sur disque.")) return;
    try {
      await tauri.comptes.logout();
    } catch {
      // silencieux
    }
    logoutCleanup();
    compteCharge.set(false);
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
    {:else if name === "transfer"}
      <path d="M7 3v14"/>
      <polyline points="3 13 7 17 11 13"/>
      <path d="M17 21V7"/>
      <polyline points="13 11 17 7 21 11"/>
    {:else if name === "menu"}
      <line x1="3" y1="6" x2="21" y2="6"/>
      <line x1="3" y1="12" x2="21" y2="12"/>
      <line x1="3" y1="18" x2="21" y2="18"/>
    {:else if name === "activity"}
      <polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/>
    {/if}
  </svg>
{/snippet}

<svelte:window on:click={closeOnOutside} on:keydown={closeOnEscape} />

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

  <div class="top-right">
    <button
      class="net-pill {netState}"
      on:click={goSettings}
      title="État du serveur — ouvrir les paramètres réseau"
      aria-label={`${netLabel}${netPort ? " port " + netPort : ""}`}
    >
      <span class="net-dot"></span>
      <span class="net-text">{netLabel}</span>
      {#if netPort}<span class="net-port">{netPort}</span>{/if}
    </button>

    <div class="tf-menu" bind:this={tfEl}>
      <button
        class="tf-btn"
        class:open={transfersOpen}
        on:click={toggleTransfers}
        title="Transferts du pair actif"
        aria-haspopup="true"
        aria-expanded={transfersOpen}
      >
        {@render icon("transfer", 18)}
        {#if nbActifsPair > 0}
          <span class="tf-badge">{nbActifsPair}</span>
        {/if}
      </button>

      {#if transfersOpen}
        <div class="tpanel">
          <header class="tp-head">
            <strong>{$pairActif ? $pairActif.nom : "Transferts"}</strong>
            <span>{nbActifsPair} actif{nbActifsPair > 1 ? "s" : ""}</span>
          </header>

          {#if transfertsPair.length > 0}
            <div class="tp-list">
              {#each transfertsPair as t (t.uid || t.nom + ":" + t.pair_pseudo)}
                <div class="tp-item">
                  <div class="tp-top">
                    <span class="tp-name" title={t.nom}>{t.nom}</span>
                    <span class="tp-pct">{pct(t)}%</span>
                  </div>
                  <div class="tp-bar">
                    <span style:width="{pct(t)}%"></span>
                  </div>
                  <div class="tp-meta">
                    <span class="tp-dir" class:recv={t.sens === "reception"}>
                      {t.sens === "envoi" ? "Envoi" : "Réception"} · {t.pair_pseudo}
                    </span>
                    <span>{fmtSize(t.envoye)} / {t.total ? fmtSize(t.total) : "?"}</span>
                  </div>
                  <div class="tp-actions">
                    {#if t.sens === "envoi"}
                      <button class="tp-btn" on:click={() => togglePause(t)}>
                        {isPaused(t) ? "▶ Reprendre" : "⏸ Pause"}
                      </button>
                    {/if}
                    <button class="tp-btn danger" on:click={() => cancelTransfer(t)}>
                      Annuler
                    </button>
                  </div>
                </div>
              {/each}
            </div>
          {:else}
            <div class="tp-empty">
              {$pairActif
                ? "Aucun transfert en cours avec ce pair."
                : "Aucun pair sélectionné."}
            </div>
          {/if}

          <button class="tp-foot" on:click={openTransfersPage}>
            {$pairActif ? "Ouvrir la page Transferts" : "Choisir un pair"}
          </button>
        </div>
      {/if}
    </div>

    <button
      class="speed-pill"
      class:idle={$debitReseau.total < 1}
      on:click={openTransfersPage}
      title={debitTitle}
      aria-label={`Débit réseau ${debit.texte}. Ouvrir les transferts.`}
    >
      <span class="sp-icon">{@render icon("activity", 14)}</span>
      <span class="sp-value">{debit.valeur}</span>
      <span class="sp-unit">{debit.unite}</span>
    </button>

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

  .top-right {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
    min-width: 0;
  }

  /* ── Pastille réseau ─────────────────────────────────── */
  .net-pill {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 6px 11px;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: var(--bg-panel);
    color: var(--text-dim);
    font-size: 11.5px;
    font-weight: 500;
    font-family: inherit;
    white-space: nowrap;
    transition: background 0.15s, border-color 0.15s, color 0.15s;
  }
  .net-pill:hover {
    background: var(--bg-hover);
    border-color: var(--border-strong);
    color: var(--text);
  }
  .net-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--text-faint);
    flex-shrink: 0;
  }
  .net-pill.on .net-dot {
    background: var(--success);
    box-shadow: 0 0 0 3px rgba(102, 187, 106, 0.15);
  }
  .net-pill.off .net-dot {
    background: var(--error);
    box-shadow: 0 0 0 3px rgba(239, 83, 80, 0.12);
  }
  .net-pill.mock .net-dot {
    background: var(--warning);
    box-shadow: 0 0 0 3px rgba(255, 167, 38, 0.12);
  }
  .net-port {
    font-family: "SF Mono", Monaco, monospace;
    font-size: 10.5px;
    color: var(--text-faint);
  }
  .net-pill.on .net-port { color: var(--success); }

  /* ── Centre de transferts ────────────────────────────── */
  .tf-menu {
    position: relative;
    flex-shrink: 0;
  }
  .tf-btn {
    position: relative;
    width: 38px;
    height: 38px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: var(--bg-panel);
    color: var(--text-dim);
    display: flex;
    align-items: center;
    justify-content: center;
    transition: background 0.15s, border-color 0.15s, color 0.15s;
  }
  .tf-btn:hover,
  .tf-btn.open {
    background: var(--bg-hover);
    border-color: var(--accent-dim);
    color: var(--accent);
  }
  .tf-badge {
    position: absolute;
    top: -5px;
    right: -5px;
    min-width: 17px;
    height: 17px;
    padding: 0 4px;
    border-radius: 9px;
    background: var(--accent);
    color: #00171a;
    font-size: 10px;
    font-weight: 700;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 2px solid var(--bg-rail);
  }
  .tpanel {
    position: absolute;
    top: calc(100% + 8px);
    right: 0;
    width: 340px;
    max-width: calc(100vw - 28px);
    max-height: min(440px, 62vh);
    display: flex;
    flex-direction: column;
    background: #1a1a1c;
    border: 1px solid var(--border-strong);
    border-radius: 12px;
    box-shadow: 0 14px 44px rgba(0, 0, 0, 0.6);
    animation: dropdownIn 0.15s ease;
    z-index: 1000;
    overflow: hidden;
  }
  .tp-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 12px 14px;
    border-bottom: 1px solid var(--border);
  }
  .tp-head strong { font-size: 13px; font-weight: 600; }
  .tp-head > span { font-size: 10.5px; color: var(--text-faint); }
  .tp-list {
    overflow-y: auto;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .tp-item {
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: 9px;
    padding: 9px 10px;
  }
  .tp-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 5px;
  }
  .tp-name {
    font-size: 12px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tp-pct {
    font-size: 10.5px;
    font-family: "SF Mono", Monaco, monospace;
    color: var(--accent);
    font-weight: 600;
    flex-shrink: 0;
  }
  .tp-bar {
    height: 4px;
    background: var(--bg);
    border-radius: 2px;
    overflow: hidden;
    margin-bottom: 5px;
  }
  .tp-bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    border-radius: 2px;
    transition: width 0.2s linear;
  }
  .tp-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 10px;
    color: var(--text-faint);
    font-family: "SF Mono", Monaco, monospace;
    margin-bottom: 7px;
  }
  .tp-meta span:first-child {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tp-dir.recv { color: var(--magenta); }
  .tp-actions { display: flex; gap: 6px; }
  .tp-btn {
    flex: 1;
    padding: 4px 8px;
    border-radius: 6px;
    border: 1px solid var(--border-strong);
    background: transparent;
    color: var(--text-dim);
    font-size: 10.5px;
    font-family: inherit;
    transition: background 0.15s, border-color 0.15s, color 0.15s;
  }
  .tp-btn:hover {
    color: var(--accent);
    border-color: var(--accent-dim);
    background: rgba(77, 208, 225, 0.06);
  }
  .tp-btn.danger:hover {
    color: var(--error);
    border-color: rgba(239, 83, 80, 0.4);
    background: rgba(239, 83, 80, 0.08);
  }
  .tp-empty {
    padding: 22px 14px;
    text-align: center;
    font-size: 11.5px;
    color: var(--text-faint);
  }
  .tp-foot {
    padding: 10px 14px;
    border: none;
    border-top: 1px solid var(--border);
    background: transparent;
    color: var(--accent);
    font-size: 11.5px;
    font-weight: 500;
    text-align: center;
    transition: background 0.15s;
  }
  .tp-foot:hover { background: var(--bg-hover); }

  /* ── Débit réseau (top-right, avant le profil) ────────── */
  .speed-pill {
    display: inline-flex;
    align-items: baseline;
    gap: 5px;
    padding: 6px 11px;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: var(--bg-panel);
    color: var(--accent);
    white-space: nowrap;
    flex-shrink: 0;
    transition: background 0.15s, border-color 0.15s, color 0.15s;
  }
  .speed-pill:hover {
    background: var(--bg-hover);
    border-color: var(--accent-dim);
  }
  .speed-pill.idle {
    color: var(--text-faint);
  }
  .speed-pill.idle:hover {
    color: var(--text-dim);
    border-color: var(--border-strong);
  }
  .sp-icon {
    align-self: center;
    opacity: 0.75;
    flex-shrink: 0;
  }
  .sp-value {
    font-family: "SF Mono", Monaco, monospace;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: -0.2px;
  }
  .sp-unit {
    font-family: "SF Mono", Monaco, monospace;
    font-size: 9.5px;
    color: var(--text-faint);
    font-weight: 500;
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
    .net-text, .net-port { display: none; }
    .net-pill { padding: 7px; }
    .top-right { gap: 6px; }
    .speed-pill { padding: 6px 9px; }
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
    .sp-icon { display: none; }
    .speed-pill { padding: 6px 8px; gap: 4px; }
    .sp-value { font-size: 11.5px; }
    .sp-unit { font-size: 9px; }
  }
</style>
