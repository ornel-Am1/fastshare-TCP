<script>
  import { onMount } from "svelte";
  import {
    comptes, chargementComptes, erreurComptes, rafraichirComptes,
  } from "../lib/stores/comptes.js";
  import { compteCharge, moi } from "../lib/stores/auth.js";
  import { vueActive, toast } from "../lib/stores/ui.js";
  import { tauri } from "../lib/tauri.js";

  let creation = false;
  let nouveauPseudo = "";
  let enCours = false;
  let cheminEnCours = "";

  async function connecter(c) {
    if (enCours) return;
    enCours = true;
    cheminEnCours = c.chemin;
    erreurComptes.set(null);
    try {
      const info = await tauri.comptes.charger(c.chemin);
      moi.set({ ...info, port: 8443 });
      compteCharge.set(true);
      toast("Connecté", `Bienvenue ${info.pseudo}`, "success");
      vueActive.set("hero");
    } catch (e) {
      erreurComptes.set(e.message || String(e));
      toast("Échec", e.message || String(e), "error");
    } finally {
      enCours = false;
      cheminEnCours = "";
    }
  }

  async function creer() {
    if (!nouveauPseudo.trim() || enCours) return;
    enCours = true;
    erreurComptes.set(null);
    try {
      const info = await tauri.comptes.creer(nouveauPseudo.trim());
      moi.set({ ...info, port: 8443 });
      compteCharge.set(true);
      toast("Compte créé", `Bienvenue ${info.pseudo}`, "success");
      vueActive.set("hero");
    } catch (e) {
      erreurComptes.set(e.message || String(e));
      toast("Échec", e.message || String(e), "error");
    } finally {
      enCours = false;
    }
  }

  function annulerCreation() {
    creation = false;
    nouveauPseudo = "";
    erreurComptes.set(null);
  }

  function initiale(p) { return p ? p[0].toUpperCase() : "?"; }

  onMount(rafraichirComptes);
</script>

{#snippet icon(name, s = 16)}
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"
       stroke-linecap="round" stroke-linejoin="round" width={s} height={s} aria-hidden="true">
    {#if name === "alert-circle"}
      <circle cx="12" cy="12" r="10"/>
      <line x1="12" y1="8" x2="12" y2="12"/>
      <line x1="12" y1="16" x2="12.01" y2="16"/>
    {:else if name === "refresh"}
      <path d="M21 12a9 9 0 11-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/>
      <path d="M21 3v5h-5"/>
    {:else if name === "user-plus"}
      <path d="M16 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/>
      <circle cx="8.5" cy="7" r="4"/>
      <line x1="20" y1="8" x2="20" y2="14"/>
      <line x1="23" y1="11" x2="17" y2="11"/>
    {:else if name === "chevron-right"}
      <polyline points="9 18 15 12 9 6"/>
    {:else if name === "arrow-left"}
      <line x1="19" y1="12" x2="5" y2="12"/>
      <polyline points="12 19 5 12 12 5"/>
    {:else if name === "shield"}
      <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/>
    {/if}
  </svg>
{/snippet}

<div class="identity-screen">
  <div class="identity-card" class:wide={!creation}>

    {#if creation}
      <button class="back-btn" on:click={annulerCreation} aria-label="Retour">
        {@render icon("arrow-left", 14)}
      </button>

      <div class="logo-wrap">
        <div class="logo-sm">{@render icon("user-plus", 26)}</div>
        <h1>Créer un compte</h1>
        <p class="subtitle">Choisis un pseudo, c'est tout.</p>
      </div>

      {#if $erreurComptes}
        <div class="alert">
          <span class="alert-icon">{@render icon("alert-circle", 16)}</span>
          <span>{$erreurComptes}</span>
        </div>
      {/if}

      <form class="form" on:submit|preventDefault={creer}>
        <div class="field">
          <label for="new-pseudo">Pseudo</label>
          <input
            id="new-pseudo"
            type="text"
            placeholder="alice"
            bind:value={nouveauPseudo}
            disabled={enCours}
            autocomplete="off"
            autofocus
          />
          <span class="field-hint">
            Ce pseudo sera visible sur le réseau local.
          </span>
        </div>

        <div class="info-box">
          <span class="ico">{@render icon("shield", 16)}</span>
          <div class="txt">
            Ta clé privée sera stockée dans <code>~/.fastshare/</code>.
            Protège l'accès à ta machine.
          </div>
        </div>

        {#if enCours}
          <div class="unlock-info">
            <span class="spinner-sm"></span>
            <span>Génération de la clé Ed25519…</span>
          </div>
        {/if}

        <div class="actions">
          <button type="button" class="btn-secondary" on:click={annulerCreation} disabled={enCours}>
            Annuler
          </button>
          <button type="submit" class="btn-primary" disabled={!nouveauPseudo.trim() || enCours}>
            {#if enCours}
              <span class="spinner"></span>
              <span>Création…</span>
            {:else}
              <span>Créer mon compte</span>
            {/if}
          </button>
        </div>
      </form>

    {:else}
      <div class="two-col">

        <!-- COLONNE GAUCHE : BIENVENUE + ANIMATIONS -->
        <div class="col-left">
          <div class="welcome">
            <div class="welcome-logo">⚡</div>
            <h1>Bienvenue sur FastShare</h1>
            <p class="welcome-tagline">
              Partage instantané entre tes appareils.
            </p>
          </div>

          
          <div class="features-list">
            <div class="feature-item">
              <div class="feature-icon">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"
                     stroke-linecap="round" stroke-linejoin="round" width="20" height="20">
                  <circle cx="12" cy="12" r="3"/>
                  <circle cx="12" cy="3" r="1.5"/>
                  <circle cx="12" cy="21" r="1.5"/>
                  <circle cx="3" cy="12" r="1.5"/>
                  <circle cx="21" cy="12" r="1.5"/>
                  <path d="M12 6v3"/>
                  <path d="M12 15v3"/>
                  <path d="M6 12h3"/>
                  <path d="M15 12h3"/>
                </svg>
              </div>
              <div class="feature-content">
                <div class="feature-title">Découverte automatique</div>
                <div class="feature-desc">Tes appareils se trouvent tout seuls sur le réseau</div>
              </div>
            </div>

            <div class="feature-item">
              <div class="feature-icon">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"
                     stroke-linecap="round" stroke-linejoin="round" width="20" height="20">
                  <path d="M13 2L3 14h9l-1 8 10-12h-9l1-8z"/>
                </svg>
              </div>
              <div class="feature-content">
                <div class="feature-title">Transferts instantanés</div>
                <div class="feature-desc">Glisse un fichier, il arrive en un éclair</div>
              </div>
            </div>

            <div class="feature-item">
              <div class="feature-icon">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"
                     stroke-linecap="round" stroke-linejoin="round" width="20" height="20">
                  <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/>
                </svg>
              </div>
              <div class="feature-content">
                <div class="feature-title">100% local</div>
                <div class="feature-desc">Aucun serveur, aucune donnée ne sort de ton réseau</div>
              </div>
            </div>
          </div>

        </div>

        <!-- COLONNE DROITE : COMPTES -->
        <div class="col-right">
          <div class="col-header">
            <div class="header-left">
              <h2>Choisir un compte</h2>
              {#if !$chargementComptes}
                <span class="count-badge">{$comptes.length}</span>
              {/if}
            </div>
            <button
              class="refresh-btn"
              class:spinning={$chargementComptes}
              on:click={rafraichirComptes}
              disabled={$chargementComptes || enCours}
              title="Rafraîchir la liste"
            >
              {#if $chargementComptes}
                <span class="rescan-spinner"></span>
              {:else}
                {@render icon("refresh", 14)}
              {/if}
            </button>
          </div>

          {#if $erreurComptes}
            <div class="alert inline">
              <span class="alert-icon">{@render icon("alert-circle", 14)}</span>
              <span>{$erreurComptes}</span>
            </div>
          {/if}

          <div class="accounts-scroll">
            {#if $chargementComptes}
              <div class="skeleton"></div>
              <div class="skeleton"></div>
              <div class="skeleton"></div>
            {:else if $comptes.length === 0}
              <div class="empty">
                <div class="empty-icon">📭</div>
                <div class="empty-title">Aucun compte</div>
                <div class="empty-desc">Crée ton premier compte pour commencer.</div>
              </div>
            {:else}
              {#each $comptes as c (c.chemin)}
                <button
                  class="compte-item"
                  class:active={cheminEnCours === c.chemin}
                  class:invalide={!c.est_valide}
                  on:click={() => connecter(c)}
                  disabled={enCours}
                >
                  <div class="ci-avatar">{initiale(c.pseudo)}</div>
                  <div class="ci-info">
                    <div class="ci-name">
                      {c.pseudo}
                      {#if !c.est_valide}<span class="warn">⚠</span>{/if}
                    </div>
                    <div class="ci-id">{c.account_id.slice(0, 16)}…</div>
                  </div>
                  {#if cheminEnCours === c.chemin}
                    <span class="rescan-spinner"></span>
                  {:else}
                    <div class="ci-arrow">{@render icon("chevron-right", 14)}</div>
                  {/if}
                </button>
              {/each}
            {/if}
          </div>

          <button
            class="create-btn"
            on:click={() => { creation = true; erreurComptes.set(null); }}
            disabled={enCours}
          >
            {@render icon("user-plus", 14)}
            <span>Créer un nouveau compte</span>
          </button>
        </div>
      </div>
    {/if}

  </div>
</div>

<style>
  .identity-screen {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
    min-height: 0;
    overflow-y: auto;
    padding: 40px 20px;
    background: radial-gradient(ellipse at center, rgba(77, 208, 225, 0.05) 0%, var(--bg) 70%);
  }
  .identity-card {
    width: 100%;
    max-width: 480px;
    background: var(--bg-panel);
    border: 1px solid var(--border-strong);
    border-radius: 18px;
    padding: 32px;
    box-shadow: 0 20px 60px rgba(0, 0, 0, 0.5);
    position: relative;
    transition: max-width 0.3s ease;
  }
  .identity-card.wide { max-width: 1080px; padding: 44px 52px; }

  .back-btn {
    position: absolute; top: 20px; left: 20px;
    width: 30px; height: 30px; border-radius: 7px;
    background: transparent; border: 1px solid var(--border-strong);
    color: var(--text-dim); cursor: pointer;
    display: flex; align-items: center; justify-content: center;
    transition: all 0.15s; z-index: 2;
  }
  .back-btn:hover { background: var(--bg-hover); border-color: var(--accent-dim); color: var(--accent); }

  .logo-wrap { text-align: center; margin-bottom: 28px; margin-top: 8px; }
  .logo-sm {
    width: 52px; height: 52px; border-radius: 13px;
    background: rgba(77, 208, 225, 0.10); color: var(--accent);
    display: flex; align-items: center; justify-content: center;
    margin: 0 auto 16px;
  }
  h1 { font-size: 20px; font-weight: 700; margin-bottom: 6px; letter-spacing: -0.3px; }
  .subtitle { font-size: 13px; color: var(--text-dim); line-height: 1.5; }

  .alert {
    display: flex; align-items: center; gap: 10px;
    padding: 10px 14px; margin-bottom: 18px;
    background: rgba(239, 83, 80, 0.08);
    border: 1px solid rgba(239, 83, 80, 0.3);
    border-radius: 9px; color: var(--error);
    font-size: 12.5px; line-height: 1.4;
  }
  .alert.inline { margin-bottom: 12px; font-size: 12px; padding: 8px 12px; }
  .alert-icon { display: flex; flex-shrink: 0; }

  .form { display: flex; flex-direction: column; gap: 14px; }
  .field { display: flex; flex-direction: column; gap: 7px; }
  .field label { font-size: 12px; font-weight: 600; color: var(--text); }
  .field input {
    width: 100%; background: var(--bg-elev);
    border: 1px solid var(--border-strong);
    color: var(--text); padding: 10px 13px;
    border-radius: 9px; font-size: 13.5px;
    outline: none; transition: all 0.15s; font-family: inherit;
  }
  .field input:focus { border-color: var(--accent-dim); box-shadow: 0 0 0 3px rgba(77, 208, 225, 0.08); }
  .field-hint { font-size: 11px; color: var(--text-faint); line-height: 1.4; }

  .info-box {
    display: flex; gap: 10px; padding: 12px 14px;
    border-radius: 9px; background: rgba(77, 208, 225, 0.06);
    border: 1px solid rgba(77, 208, 225, 0.20); align-items: flex-start;
  }
  .info-box .ico { color: var(--accent); flex-shrink: 0; margin-top: 1px; display: flex; }
  .info-box .txt { font-size: 12px; line-height: 1.5; color: var(--text-dim); }
  .info-box code {
    background: var(--bg); padding: 1px 5px; border-radius: 3px;
    font-family: "SF Mono", Monaco, monospace; font-size: 11px;
  }

  .actions { display: flex; gap: 10px; margin-top: 8px; }
  .btn-primary {
    display: inline-flex; align-items: center; justify-content: center;
    gap: 8px; background: var(--accent); color: #000; border: none;
    padding: 11px 20px; border-radius: 9px; font-weight: 600;
    font-size: 13px; cursor: pointer; font-family: inherit;
    transition: all 0.15s; flex: 1;
  }
  .btn-primary:hover:not(:disabled) { background: #5fdae9; box-shadow: 0 4px 20px rgba(77, 208, 225, 0.3); }
  .btn-primary:disabled { opacity: 0.4; cursor: not-allowed; }
  .btn-secondary {
    padding: 11px 20px; background: transparent;
    border: 1px solid var(--border-strong); color: var(--text);
    border-radius: 9px; font-size: 13px; font-weight: 500;
    cursor: pointer; font-family: inherit; transition: all 0.15s;
  }
  .btn-secondary:hover:not(:disabled) { background: var(--bg-hover); border-color: var(--accent-dim); color: var(--accent); }
  .btn-secondary:disabled { opacity: 0.4; cursor: not-allowed; }

  .spinner {
    width: 14px; height: 14px; border: 2px solid currentColor;
    border-top-color: transparent; border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  .spinner-sm {
    width: 11px; height: 11px; border: 2px solid currentColor;
    border-top-color: transparent; border-radius: 50%;
    animation: spin 0.7s linear infinite; flex-shrink: 0;
  }
  @keyframes spin { to { transform: rotate(360deg); } }

  .unlock-info {
    display: flex; align-items: center; gap: 8px;
    padding: 8px 12px; margin-top: 10px;
    background: rgba(77, 208, 225, 0.06);
    border: 1px solid rgba(77, 208, 225, 0.2);
    border-radius: 8px; font-size: 11.5px;
    color: var(--accent); line-height: 1.4;
  }

  .two-col {
    display: grid; grid-template-columns: 1fr 1.1fr;
    gap: 48px; align-items: stretch; min-height: 460px;
  }
  .col-left {
    display: flex; flex-direction: column;
    padding-top: 8px; min-width: 0;
  }
  .welcome { margin-bottom: 24px; }
  .welcome-logo {
    width: 64px; height: 64px; border-radius: 16px;
    background: linear-gradient(135deg, var(--accent), var(--accent-dim));
    display: flex; align-items: center; justify-content: center;
    font-size: 32px; color: #000; margin-bottom: 24px;
    box-shadow: 0 12px 40px rgba(77, 208, 225, 0.3);
  }
  .welcome h1 { font-size: 28px; font-weight: 700; letter-spacing: -0.5px; margin-bottom: 12px; line-height: 1.2; }
  .welcome-tagline { font-size: 14px; color: var(--text-dim); line-height: 1.6; max-width: 380px; }

  /* ═══════════ COLONNE DROITE ═══════════ */
  .col-right {
    display: flex; flex-direction: column; min-height: 0;
    background: var(--bg-elev); border: 1px solid var(--border);
    border-radius: 14px; padding: 20px;
  }
  .col-header {
    display: flex; align-items: center; justify-content: space-between;
    gap: 12px; margin-bottom: 16px; flex-shrink: 0;
  }
  .header-left { display: flex; align-items: center; gap: 10px; }
  .col-header h2 { font-size: 16px; font-weight: 700; letter-spacing: -0.2px; }
  .count-badge {
    font-size: 10.5px; font-family: "SF Mono", Monaco, monospace;
    font-weight: 600; padding: 2px 8px;
    background: rgba(77, 208, 225, 0.15); color: var(--accent);
    border-radius: 10px;
  }
  .refresh-btn {
    width: 32px; height: 32px; flex-shrink: 0;
    display: flex; align-items: center; justify-content: center;
    background: var(--bg-panel); border: 1px solid var(--border-strong);
    border-radius: 8px; color: var(--text-dim); cursor: pointer;
    transition: all 0.15s;
  }
  .refresh-btn:hover:not(:disabled) { background: var(--bg-hover); border-color: var(--accent-dim); color: var(--accent); }
  .refresh-btn:disabled { opacity: 0.6; cursor: wait; }
  .refresh-btn svg { transition: transform 0.15s; }
  .refresh-btn.spinning svg { animation: spin 0.9s linear infinite; }
  .rescan-spinner {
    width: 12px; height: 12px; border: 2px solid currentColor;
    border-top-color: transparent; border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  .accounts-scroll {
    flex: 1; overflow-y: auto;
    display: flex; flex-direction: column; gap: 8px;
    padding-right: 4px; margin-bottom: 16px;
    min-height: 180px; max-height: 320px;
  }
  .compte-item {
    display: flex; align-items: center; gap: 12px;
    padding: 11px 14px; background: var(--bg-panel);
    border: 1px solid var(--border); border-radius: 10px;
    cursor: pointer; text-align: left; color: var(--text);
    font-family: inherit; transition: all 0.15s;
    width: 100%; flex-shrink: 0;
  }
  .compte-item:hover:not(:disabled) {
    border-color: var(--accent-dim);
    background: rgba(77, 208, 225, 0.04);
    transform: translateX(2px);
  }
  .compte-item.active {
    background: rgba(77, 208, 225, 0.08);
    border-color: var(--accent-dim);
    box-shadow: 0 0 0 1px var(--accent-dim);
  }
  .compte-item.invalide { opacity: 0.55; }
  .compte-item:disabled { cursor: wait; }

  .ci-avatar {
    width: 38px; height: 38px; border-radius: 10px;
    background: linear-gradient(135deg, #fff, var(--accent));
    color: #000; display: flex; align-items: center; justify-content: center;
    font-weight: 700; font-size: 15px; flex-shrink: 0;
  }
  .ci-info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .ci-name {
    font-size: 13.5px; font-weight: 600;
    display: flex; align-items: center; gap: 6px;
  }
  .ci-name .warn { color: var(--warning); font-size: 11px; }
  .ci-id {
    font-size: 10.5px; font-family: "SF Mono", Monaco, monospace;
    color: var(--text-faint); overflow: hidden;
    text-overflow: ellipsis; white-space: nowrap;
  }
  .ci-arrow {
    color: var(--text-faint); flex-shrink: 0;
    display: flex; align-items: center; transition: all 0.15s;
  }
  .compte-item:hover:not(:disabled) .ci-arrow { color: var(--accent); transform: translateX(2px); }

  .empty {
    text-align: center; padding: 32px 20px;
    background: var(--bg-panel); border: 1px dashed var(--border-strong);
    border-radius: 10px;
  }
  .empty-icon { font-size: 32px; margin-bottom: 10px; opacity: 0.6; }
  .empty-title { font-size: 13px; font-weight: 600; color: var(--text-dim); margin-bottom: 4px; }
  .empty-desc { font-size: 11.5px; color: var(--text-faint); line-height: 1.5; }

  .skeleton {
    height: 62px; border-radius: 10px;
    background: linear-gradient(90deg, var(--bg-panel) 0%, var(--bg-hover) 50%, var(--bg-panel) 100%);
    background-size: 200% 100%;
    animation: shimmer 1.4s linear infinite;
  }
  @keyframes shimmer { to { background-position: -200% 0; } }

  .create-btn {
    display: flex; align-items: center; justify-content: center;
    gap: 8px; width: 100%; padding: 12px 16px;
    margin-top: auto; background: transparent;
    border: 1px dashed var(--border-strong);
    border-radius: 10px; color: var(--text-dim);
    font-size: 12.5px; font-weight: 500; font-family: inherit;
    cursor: pointer; transition: all 0.15s; flex-shrink: 0;
  }
  .create-btn:hover:not(:disabled) {
    border-color: var(--accent-dim); color: var(--accent);
    background: rgba(77, 208, 225, 0.04);
  }
  .create-btn:disabled { opacity: 0.5; cursor: not-allowed; }


  /* ═══════════ FEATURES LIST ═══════════ */
  .features-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: auto;
    padding-top: 8px;
  }

  .feature-item {
    display: flex;
    align-items: flex-start;
    gap: 14px;
    padding: 14px 16px;
    border-radius: 10px;
    transition: all 0.2s;
  }

  .feature-item:hover {
    background: rgba(77, 208, 225, 0.03);
  }

  .feature-icon {
    width: 36px;
    height: 36px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(77, 208, 225, 0.08);
    border: 1px solid rgba(77, 208, 225, 0.15);
    border-radius: 9px;
    color: var(--accent);
    transition: all 0.2s;
  }

  .feature-item:hover .feature-icon {
    background: rgba(77, 208, 225, 0.15);
    border-color: var(--accent-dim);
    transform: scale(1.05);
  }

  .feature-content {
    flex: 1;
    min-width: 0;
    padding-top: 2px;
  }

  .feature-title {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--text);
    margin-bottom: 3px;
    letter-spacing: -0.1px;
  }

  .feature-desc {
    font-size: 12px;
    color: var(--text-dim);
    line-height: 1.5;
  }


  /* ═══════════ HERO VISUAL ═══════════ */
  .hero-visual {
    margin-top: auto;
    padding: 24px;
    background: linear-gradient(180deg, rgba(77,208,225,0.04) 0%, transparent 100%);
    border: 1px solid rgba(77,208,225,0.12);
    border-radius: 16px;
    text-align: center;
  }

  .hero-svg {
    width: 100%;
    max-width: 320px;
    height: auto;
    margin-bottom: 20px;
  }

  .hero-caption-title {
    font-size: 14px;
    font-weight: 700;
    color: var(--text);
    margin-bottom: 4px;
    letter-spacing: -0.2px;
  }

  .hero-caption-desc {
    font-size: 12px;
    color: var(--text-dim);
  }

  @media (max-width: 900px) {
    .identity-card.wide { max-width: 640px; padding: 32px 28px; }
    .two-col { grid-template-columns: 1fr; gap: 28px; min-height: auto; }
    .welcome h1 { font-size: 22px; }
    .welcome-logo { width: 52px; height: 52px; font-size: 26px; margin-bottom: 18px; }
    .animations {
      flex-direction: row;
      flex-wrap: wrap;
      margin-top: 0;
    }
    .anim-card {
      flex: 1 1 calc(33% - 8px);
      min-width: 140px;
    }
  }
  @media (max-width: 600px) {
    .identity-screen { padding: 20px 12px; }
    .identity-card { padding: 24px 20px; border-radius: 14px; }
    .identity-card.wide { padding: 20px 16px; }
    .accounts-scroll { max-height: 220px; }
    .animations { flex-direction: column; }
    .anim-card { flex: 1 1 100%; }
  }
</style>
