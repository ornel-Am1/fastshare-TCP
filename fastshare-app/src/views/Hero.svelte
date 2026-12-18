<script>
  import { onMount } from "svelte";
  import {
    vueActive,
    moi,
    pairs,
    pairActif,
    transfertsActifs,
    nbActifs,
    notifs,
    unreadCounts,
    historique,
    toast,
  } from "../lib/stores.js";
  import { tauri } from "../lib/tauri.js";

  const MAX_PEERS = 4;
  const MAX_TRANSFERS = 4;
  const MAX_ACTIVITY = 5;
  const MAX_NOTIFS = 3;

  onMount(() => {
    if ($historique.length === 0) {
      tauri.historique
        .lister()
        .then((h) => {
          if (h && h.length) historique.set(h);
        })
        .catch(() => {});
    }
  });

  $: connected = $pairs.filter((p) => p.etat === "connected");

  $: recentPeers = [...$pairs]
    .sort((a, b) => {
      const ca = a.etat === "connected" ? 1 : 0;
      const cb = b.etat === "connected" ? 1 : 0;
      if (ca !== cb) return cb - ca;
      const ua = $unreadCounts[a.id] || 0;
      const ub = $unreadCounts[b.id] || 0;
      if (ua !== ub) return ub - ua;
      return a.nom.localeCompare(b.nom);
    })
    .slice(0, MAX_PEERS);

  $: activeTransfers = $transfertsActifs.slice(0, MAX_TRANSFERS);
  $: pausedCount = $transfertsActifs.filter((t) => t.etat === "pause" || t.enPause).length;

  $: totalDebit = $transfertsActifs.reduce((sum, t) => {
    if (!t.startedAt || !t.envoye) return sum;
    const sec = (Date.now() - t.startedAt) / 1000;
    return sec > 0.3 ? sum + t.envoye / 1048576 / sec : sum;
  }, 0);

  $: recentActivity = $historique.slice(0, MAX_ACTIVITY);
  $: unreadNotifs = $notifs.filter((n) => n.unread).slice(0, MAX_NOTIFS);

  $: hour = new Date().getHours();
  $: greeting = hour < 18 ? "Bonjour" : "Bonsoir";
  $: userName = $moi.pseudo || "à toi";

  function fmtSize(bytes) {
    if (!bytes || bytes <= 0) return "—";
    if (bytes < 1024) return `${bytes} o`;
    if (bytes < 1048576) return `${(bytes / 1024).toFixed(1)} Ko`;
    if (bytes < 1073741824) return `${(bytes / 1048576).toFixed(1)} Mo`;
    return `${(bytes / 1073741824).toFixed(2)} Go`;
  }

  function pct(t) {
    if (!t.total) return 0;
    return Math.min(100, Math.round((t.envoye / t.total) * 100));
  }

  function go(view) {
    vueActive.set(view);
  }

  function openPeer(p) {
    if (p.etat === "pending") {
      toast("Connexion en cours", `Patiente pendant la connexion à ${p.nom}.`, "info");
      return;
    }
    if (p.etat !== "connected") {
      toast("Pair non connecté", `Connecte ${p.nom} depuis la Découverte.`, "warning");
      vueActive.set("discovery");
      return;
    }
    unreadCounts.update((m) => ({ ...m, [p.id]: 0 }));
    pairActif.set(p);
    vueActive.set("chat");
  }

  function openTransfers() {
    // La page Transferts est propre au pair actif : sans pair connecté,
    // on renvoie vers la découverte au lieu d'ouvrir une console globale.
    const target =
      $pairActif && $pairActif.etat === "connected"
        ? $pairActif
        : connected[0];
    if (!target) {
      toast(
        "Aucun pair",
        "Connecte un appareil pour ouvrir la page Transferts de ce pair.",
        "warning"
      );
      vueActive.set("discovery");
      return;
    }
    pairActif.set(target);
    vueActive.set("transfert");
  }

  function typeLabel(type) {
    if (type === "sent") return "Envoyé";
    if (type === "received") return "Reçu";
    if (type === "failed") return "Échec";
    return type;
  }

  function fallbackIcon(type) {
    if (type === "sent") return "↑";
    if (type === "received") return "↓";
    return "!";
  }
</script>

{#snippet icon(name, s = 16)}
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
    {#if name === "send"}
      <line x1="22" y1="2" x2="11" y2="13"/>
      <polygon points="22 2 15 22 11 13 2 9 22 2"/>
    {:else if name === "radar"}
      <circle cx="12" cy="12" r="2"/>
      <path d="M12 2a10 10 0 0 1 10 10"/>
      <path d="M12 6a6 6 0 0 1 6 6"/>
      <path d="M4.93 19.07a10 10 0 0 1 0-14.14"/>
    {:else if name === "clock"}
      <circle cx="12" cy="12" r="10"/>
      <polyline points="12 6 12 12 16 14"/>
    {:else if name === "book"}
      <path d="M2 3h6a4 4 0 0 1 4 4v14a3 3 0 0 0-3-3H2z"/>
      <path d="M22 3h-6a4 4 0 0 0-4 4v14a3 3 0 0 1 3-3h7z"/>
    {:else if name === "users"}
      <path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/>
      <circle cx="9" cy="7" r="4"/>
      <path d="M23 21v-2a4 4 0 0 0-3-3.87"/>
      <path d="M16 3.13a4 4 0 0 1 0 7.75"/>
    {:else if name === "activity"}
      <polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/>
    {:else if name === "bell"}
      <path d="M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9"/>
      <path d="M13.73 21a2 2 0 0 1-3.46 0"/>
    {:else if name === "file"}
      <path d="M13 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"/>
      <polyline points="13 2 13 9 20 9"/>
    {:else if name === "arrow-right"}
      <line x1="5" y1="12" x2="19" y2="12"/>
      <polyline points="12 5 19 12 12 19"/>
    {:else if name === "zap"}
      <polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/>
    {/if}
  </svg>
{/snippet}

<div class="dash">
  <header class="dash-head">
    <div class="greeting">
      <h1>{greeting}, {userName}</h1>
      <p>
        {#if connected.length > 0}
          {connected.length} pair{connected.length > 1 ? "s" : ""} connecté{connected.length > 1 ? "s" : ""}
        {:else}
          Aucun pair connecté
        {/if}
        <span class="sep">·</span>
        {#if $nbActifs > 0}
          {$nbActifs} transfert{$nbActifs > 1 ? "s" : ""} en cours
        {:else}
          aucun transfert en cours
        {/if}
      </p>
    </div>

    <div class="quick">
      <button class="qa primary" on:click={openTransfers}>
        {@render icon("send", 15)}
        <span>Envoyer un fichier</span>
      </button>
      <button class="qa" on:click={() => go("discovery")}>
        {@render icon("radar", 15)}
        <span>Scanner</span>
      </button>
      <button class="qa" on:click={() => go("history")}>
        {@render icon("clock", 15)}
        <span>Historique</span>
      </button>
      <button class="qa" on:click={() => go("onboarding")}>
        {@render icon("book", 15)}
        <span>Tutoriel</span>
      </button>
    </div>
  </header>

  {#if $pairs.length === 0}
    <section class="welcome">
      <div class="welcome-logo">⚡</div>
      <div class="welcome-text">
        <h2>Bienvenue sur FastShare</h2>
        <p>
          Ton réseau local n'a pas encore été scanné. Lance une détection pour
          trouver les appareils autour de toi, ou suis le tutoriel guidé.
        </p>
      </div>
      <div class="welcome-actions">
        <button class="qa primary" on:click={() => go("discovery")}>
          {@render icon("radar", 15)}
          <span>Scanner mon réseau</span>
        </button>
        <button class="qa" on:click={() => go("onboarding")}>
          {@render icon("book", 15)}
          <span>Tutoriel</span>
        </button>
      </div>
    </section>
  {/if}

  <section class="stats" aria-label="Aperçu de l'activité">
    <button class="stat" on:click={() => go("discovery")}>
      <span class="stat-label">Pairs connectés</span>
      <span class="stat-value accent">{connected.length}</span>
      <span class="stat-sub">sur {$pairs.length} connu{$pairs.length > 1 ? "s" : ""}</span>
    </button>

    <button class="stat" on:click={openTransfers}>
      <span class="stat-label">Transferts actifs</span>
      <span class="stat-value">{$nbActifs}</span>
      <span class="stat-sub">
        {pausedCount > 0 ? `${pausedCount} en pause` : "file d'envoi"}
      </span>
    </button>

    <button class="stat" on:click={openTransfers}>
      <span class="stat-label">Débit</span>
      <span class="stat-value success">{totalDebit.toFixed(1)}</span>
      <span class="stat-sub">Mo/s</span>
    </button>

    <button class="stat" on:click={() => go("history")}>
      <span class="stat-label">Fichiers</span>
      <span class="stat-value warning">{$historique.length}</span>
      <span class="stat-sub">dans l'historique</span>
    </button>
  </section>

  <div class="grid">
    <article class="card">
      <header class="card-head">
        <h2>Transferts en cours</h2>
        <button class="link" on:click={openTransfers}>
          Tout voir {@render icon("arrow-right", 12)}
        </button>
      </header>

      {#if activeTransfers.length > 0}
        <div class="tr-list">
          {#each activeTransfers as t (t.nom + ":" + t.pair_pseudo)}
            <div class="tr-row">
              <span class="tr-icon" class:recv={t.sens === "reception"}>
                {@render icon("file", 15)}
              </span>
              <div class="tr-main">
                <div class="tr-top">
                  <span class="tr-name" title={t.nom}>{t.nom}</span>
                  <span class="tr-pct">{pct(t)}%</span>
                </div>
                <div class="bar">
                  <span style:width="{pct(t)}%"></span>
                </div>
                <div class="tr-meta">
                  <span>{t.sens === "envoi" ? "Envoi" : "Réception"} · {t.pair_pseudo}</span>
                  <span>{fmtSize(t.envoye)} / {t.total ? fmtSize(t.total) : "?"}</span>
                </div>
              </div>
            </div>
          {/each}
        </div>
      {:else}
        <div class="empty">
          {@render icon("send", 22)}
          <p>Aucun transfert en cours.</p>
          <button class="link" on:click={openTransfers}>Envoyer un fichier</button>
        </div>
      {/if}
    </article>

    <article class="card">
      <header class="card-head">
        <h2>Pairs</h2>
        <span class="head-count">{connected.length} en ligne</span>
      </header>

      {#if recentPeers.length > 0}
        <div class="peer-list">
          {#each recentPeers as p (p.id)}
            {@const unread = $unreadCounts[p.id] || 0}
            <button class="peer-row" on:click={() => openPeer(p)} title={`Ouvrir ${p.nom}`}>
              <span class="avatar">{p.initiale || (p.nom ? p.nom[0].toUpperCase() : "?")}</span>
              <span class="peer-info">
                <span class="peer-name">{p.nom}</span>
                <span class="peer-sub">
                  <span class="dot" class:on={p.etat === "connected"}></span>
                  {p.etat === "connected" ? "Connecté" : p.etat === "pending" ? "Connexion…" : "Hors ligne"}
                </span>
              </span>
              {#if unread > 0}
                <span class="unread">{unread}</span>
              {/if}
            </button>
          {/each}
        </div>
      {:else}
        <div class="empty">
          {@render icon("users", 22)}
          <p>Aucun pair découvert pour l'instant.</p>
          <button class="link" on:click={() => go("discovery")}>Scanner le réseau</button>
        </div>
      {/if}
    </article>

    <article class="card">
      <header class="card-head">
        <h2>Activité récente</h2>
        <button class="link" on:click={() => go("history")}>
          Historique {@render icon("arrow-right", 12)}
        </button>
      </header>

      {#if recentActivity.length > 0}
        <div class="act-list">
          {#each recentActivity as h (h.id)}
            <div class="act-row">
              <span class="act-icon" class:sent={h.type === "sent"} class:recv={h.type === "received"} class:fail={h.type === "failed"}>
                {h.icon || fallbackIcon(h.type)}
              </span>
              <span class="act-main">
                <span class="act-name" title={h.nom}>{h.nom}</span>
                <span class="act-meta">{h.date} · {h.pair}</span>
              </span>
              <span class="tag" class:sent={h.type === "sent"} class:recv={h.type === "received"} class:fail={h.type === "failed"}>
                {typeLabel(h.type)}
              </span>
            </div>
          {/each}
        </div>
      {:else}
        <div class="empty">
          {@render icon("clock", 22)}
          <p>Aucune activité enregistrée.</p>
        </div>
      {/if}
    </article>

    <article class="card">
      <header class="card-head">
        <h2>Notifications</h2>
        <button class="link" on:click={() => go("notifications")}>
          Tout voir {@render icon("arrow-right", 12)}
        </button>
      </header>

      {#if unreadNotifs.length > 0}
        <div class="notif-list">
          {#each unreadNotifs as n (n.id)}
            <button class="notif-row" on:click={() => go("notifications")}>
              <span class="n-icon">{n.icon || "•"}</span>
              <span class="n-text">{@html n.text}</span>
              <span class="n-dot" aria-label="Non lu"></span>
            </button>
          {/each}
        </div>
      {:else}
        <div class="empty">
          {@render icon("bell", 22)}
          <p>Tout est lu.</p>
          <button class="link" on:click={() => go("notifications")}>Ouvrir les notifications</button>
        </div>
      {/if}
    </article>
  </div>
</div>

<style>
  .dash {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 24px 26px 30px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    background: radial-gradient(ellipse at 20% 0%, rgba(77, 208, 225, 0.05) 0%, var(--bg) 55%);
  }

  .dash-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 18px;
    flex-wrap: wrap;
  }

  .greeting h1 {
    font-size: 22px;
    font-weight: 600;
    letter-spacing: -0.4px;
    margin-bottom: 4px;
  }

  .greeting p {
    font-size: 12.5px;
    color: var(--text-dim);
  }

  .sep {
    color: var(--text-faint);
    margin: 0 4px;
  }

  .quick {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .qa {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 9px 13px;
    border-radius: 9px;
    border: 1px solid var(--border);
    background: var(--bg-panel);
    color: var(--text-dim);
    font-size: 12px;
    font-weight: 500;
    transition: background 0.15s, color 0.15s, border-color 0.15s;
  }

  .qa:hover {
    background: var(--bg-hover);
    color: var(--text);
    border-color: var(--border-strong);
  }

  .qa.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: #00171a;
    font-weight: 600;
  }

  .qa.primary:hover {
    background: #5fdae9;
    border-color: #5fdae9;
    color: #00171a;
  }

  .welcome {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 16px;
    border-radius: 13px;
    border: 1px solid rgba(77, 208, 225, 0.22);
    background: linear-gradient(135deg, rgba(77, 208, 225, 0.08), rgba(77, 208, 225, 0.02));
    flex-wrap: wrap;
  }

  .welcome-logo {
    width: 42px;
    height: 42px;
    border-radius: 12px;
    background: var(--accent);
    color: #00171a;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 21px;
    flex-shrink: 0;
  }

  .welcome-text {
    flex: 1;
    min-width: 200px;
  }

  .welcome-text h2 {
    font-size: 14px;
    font-weight: 600;
    margin-bottom: 3px;
  }

  .welcome-text p {
    font-size: 11.5px;
    color: var(--text-dim);
    line-height: 1.5;
    max-width: 560px;
  }

  .welcome-actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .stats {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
  }

  .stat {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    text-align: left;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 13px 15px;
    transition: border-color 0.15s, background 0.15s;
  }

  .stat:hover {
    background: var(--bg-elev);
    border-color: var(--border-strong);
  }

  .stat-label {
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.55px;
    color: var(--text-faint);
    font-weight: 600;
  }

  .stat-value {
    font-size: 24px;
    font-weight: 700;
    line-height: 1.1;
    font-variant-numeric: tabular-nums;
  }

  .stat-value.accent { color: var(--accent); }
  .stat-value.success { color: var(--success); }
  .stat-value.warning { color: var(--warning); }

  .stat-sub {
    font-size: 11px;
    color: var(--text-faint);
  }

  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr);
    gap: 14px;
    align-items: start;
  }

  .card {
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 14px;
    padding: 15px 16px 16px;
    min-width: 0;
  }

  .card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 12px;
  }

  .card-head h2 {
    font-size: 12.5px;
    font-weight: 600;
    letter-spacing: 0.1px;
  }

  .head-count {
    font-size: 10.5px;
    color: var(--text-faint);
  }

  .link {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    background: transparent;
    border: none;
    color: var(--text-faint);
    font-size: 11px;
    padding: 2px;
    transition: color 0.15s;
  }

  .link:hover {
    color: var(--accent);
  }

  .tr-list,
  .peer-list,
  .act-list,
  .notif-list {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .tr-row {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 9px 10px;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: 10px;
    min-width: 0;
  }

  .tr-icon {
    width: 28px;
    height: 28px;
    border-radius: 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    background: rgba(77, 208, 225, 0.1);
    color: var(--accent);
  }

  .tr-icon.recv {
    background: rgba(206, 147, 216, 0.1);
    color: var(--magenta);
  }

  .tr-main {
    flex: 1;
    min-width: 0;
  }

  .tr-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 5px;
  }

  .tr-name {
    font-size: 12px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tr-pct {
    font-size: 10.5px;
    font-family: "SF Mono", Monaco, monospace;
    color: var(--accent);
    font-weight: 600;
    flex-shrink: 0;
  }

  .bar {
    height: 4px;
    background: var(--bg);
    border-radius: 2px;
    overflow: hidden;
    margin-bottom: 5px;
  }

  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    border-radius: 2px;
    transition: width 0.2s linear;
  }

  .tr-meta {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-size: 10.5px;
    color: var(--text-faint);
    font-family: "SF Mono", Monaco, monospace;
  }

  .tr-meta span:first-child {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .peer-row {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 7px 8px;
    border: 1px solid transparent;
    border-radius: 9px;
    background: transparent;
    text-align: left;
    transition: background 0.15s, border-color 0.15s;
  }

  .peer-row:hover {
    background: var(--bg-elev);
    border-color: var(--border);
  }

  .avatar {
    width: 32px;
    height: 32px;
    border-radius: 50%;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    font-size: 12px;
    font-weight: 700;
    color: #00171a;
    background: linear-gradient(135deg, var(--accent), var(--accent-dim));
  }

  .peer-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }

  .peer-name {
    font-size: 12.5px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .peer-sub {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 10.5px;
    color: var(--text-faint);
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--text-faint);
    flex-shrink: 0;
  }

  .dot.on {
    background: var(--success);
  }

  .unread {
    min-width: 18px;
    height: 18px;
    padding: 0 5px;
    border-radius: 9px;
    background: var(--accent);
    color: #00171a;
    font-size: 10px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .act-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 4px;
    min-width: 0;
  }

  .act-icon {
    width: 26px;
    height: 26px;
    border-radius: 7px;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    font-size: 12px;
    background: var(--bg-elev);
    border: 1px solid var(--border);
  }

  .act-icon.sent { color: var(--accent); }
  .act-icon.recv { color: var(--magenta); }
  .act-icon.fail { color: var(--error); }

  .act-main {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }

  .act-name {
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .act-meta {
    font-size: 10.5px;
    color: var(--text-faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tag {
    font-size: 9.5px;
    font-weight: 600;
    padding: 2px 7px;
    border-radius: 999px;
    flex-shrink: 0;
    background: var(--bg-elev);
    color: var(--text-faint);
    border: 1px solid var(--border);
  }

  .tag.sent { color: var(--accent); border-color: rgba(77, 208, 225, 0.3); }
  .tag.recv { color: var(--magenta); border-color: rgba(206, 147, 216, 0.3); }
  .tag.fail { color: var(--error); border-color: rgba(239, 83, 80, 0.3); }

  .notif-row {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    width: 100%;
    text-align: left;
    padding: 8px;
    border: 1px solid transparent;
    border-radius: 9px;
    background: transparent;
    transition: background 0.15s, border-color 0.15s;
  }

  .notif-row:hover {
    background: var(--bg-elev);
    border-color: var(--border);
  }

  .n-icon {
    flex-shrink: 0;
    font-size: 13px;
    line-height: 1.4;
  }

  .n-text {
    flex: 1;
    min-width: 0;
    font-size: 11.5px;
    color: var(--text-dim);
    line-height: 1.45;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .n-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
    flex-shrink: 0;
    margin-top: 5px;
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 20px 10px;
    color: var(--text-faint);
    text-align: center;
  }

  .empty p {
    font-size: 11.5px;
  }

  @media (max-width: 1100px) {
    .stats { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .grid { grid-template-columns: 1fr; }
  }

  @media (max-width: 700px) {
    .dash { padding: 16px 14px 22px; gap: 12px; }
    .greeting h1 { font-size: 19px; }
    .quick { width: 100%; }
    .qa { flex: 1 1 auto; justify-content: center; }
    .stat-value { font-size: 21px; }
    .card { padding: 13px; }
  }
</style>
