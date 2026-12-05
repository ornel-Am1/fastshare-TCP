<script>
  import { onMount } from "svelte";
  import { vueActive, moi, toast, APP_VERSION, linkEnAttente } from "../lib/stores.js";
  import { identite_creer, scanner, link_demander } from "../lib/api.js";

  let etape = "choix";
  let loading = false;

  let pseudoCreer = "alice";
  let appareils = [];
  let scanning = false;
  let scanError = "";
  let dernierScan = null;

  let appareilSelectionne = null;
  let attenteTimer = null;
  let succesTimer = null;

  async function creer() {
    if (!pseudoCreer.trim() || loading) return;
    loading = true;
    try {
      const info = await identite_creer(pseudoCreer.trim());
      moi.set({ ...info, port: 8443 });
      vueActive.set("hero");
    } catch (e) {
      toast("Erreur", String(e), "error");
    } finally {
      loading = false;
    }
  }

  async function scanAppareils() {
    if (scanning) return;
    scanning = true;
    scanError = "";
    appareils = [];
    try {
      const results = await scanner(3);
      dernierScan = new Date();
      if (!results || results.length === 0) {
        scanError = "Aucun appareil trouvé sur ce réseau.";
      } else {
        appareils = results;
      }
    } catch (e) {
      scanError = `Erreur de scan : ${e}`;
    } finally {
      scanning = false;
    }
  }

  async function selectionnerAppareil(appareil) {
    appareilSelectionne = appareil;
    etape = "attente";

    try {
      await link_demander(appareil.discovery_id);
    } catch (e) {
      toast("Erreur", `Envoi de la demande échoué : ${e}`, "error");
      etape = "lier";
      return;
    }

    attenteTimer = setTimeout(() => {
      if (etape === "attente") {
        etape = "succes";
        succesTimer = setTimeout(() => {
          if (etape === "succes") {
            toast("Connecté", "Ton compte a été lié à cet appareil", "success");
            vueActive.set("hero");
          }
        }, 1800);
      }
    }, 5000);
  }

  function annulerAttente() {
    if (attenteTimer) clearTimeout(attenteTimer);
    appareilSelectionne = null;
    etape = "lier";
  }

  function retour() {
    if (etape === "attente") { annulerAttente(); return; }
    if (etape === "succes") return;
    etape = "choix";
    appareils = [];
    scanError = "";
    dernierScan = null;
  }

  $: if (etape === "lier" && appareils.length === 0 && !scanning && !scanError) {
    scanAppareils();
  }

  onMount(() => {
    return () => {
      if (attenteTimer) clearTimeout(attenteTimer);
      if (succesTimer) clearTimeout(succesTimer);
    };
  });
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
    {#if name === "user-plus"}
      <path d="M16 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/>
      <circle cx="8.5" cy="7" r="4"/>
      <line x1="20" y1="8" x2="20" y2="14"/>
      <line x1="23" y1="11" x2="17" y2="11"/>
    {:else if name === "link"}
      <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/>
      <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>
    {:else if name === "shield"}
      <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/>
    {:else if name === "lightbulb"}
      <line x1="9" y1="18" x2="15" y2="18"/>
      <line x1="10" y1="22" x2="14" y2="22"/>
      <path d="M15.09 14c.18-.98.65-1.74 1.41-2.5A4.65 4.65 0 0 0 18 8 6 6 0 0 0 6 8c0 1 .23 2.23 1.5 3.5A4.61 4.61 0 0 1 8.91 14"/>
    {:else if name === "arrow-left"}
      <line x1="19" y1="12" x2="5" y2="12"/>
      <polyline points="12 19 5 12 12 5"/>
    {:else if name === "arrow-right"}
      <line x1="5" y1="12" x2="19" y2="12"/>
      <polyline points="12 5 19 12 12 19"/>
    {:else if name === "alert-circle"}
      <circle cx="12" cy="12" r="10"/>
      <line x1="12" y1="8" x2="12" y2="12"/>
      <line x1="12" y1="16" x2="12.01" y2="16"/>
    {:else if name === "check"}
      <polyline points="20 6 9 17 4 12"/>
    {:else if name === "refresh"}
      <path d="M21 12a9 9 0 11-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/>
      <path d="M21 3v5h-5"/>
    {:else if name === "radar"}
      <path d="M19.07 4.93A10 10 0 0 0 6.99 3.34"/>
      <path d="M4 6h.01"/>
      <path d="M2.29 9.62A10 10 0 1 0 21.31 8.35"/>
      <path d="M16.24 7.76A6 6 0 1 0 8.23 16.67"/>
      <path d="M12 18h.01"/>
      <path d="M17.99 11.66A6 6 0 0 1 15.77 16.67"/>
      <circle cx="12" cy="12" r="2"/>
      <path d="m13.41 10.59 5.66-5.66"/>
    {:else if name === "chevron-right"}
      <polyline points="9 18 15 12 9 6"/>
    {/if}
  </svg>
{/snippet}

<div class="identity-screen">
  <div class="identity-card" class:wide={etape === "lier"}>

    {#if etape === "choix"}
      <div class="logo-wrap">
        <div class="logo">⚡</div>
        <h1>Bienvenue sur FastShare</h1>
        <p class="subtitle">Choisis comment démarrer</p>
      </div>

      <div class="options">
        <button class="option-card" on:click={() => etape = "creer"}>
          <div class="oc-icon">{@render icon("user-plus", 22)}</div>
          <div class="oc-content">
            <div class="oc-title">Créer un compte</div>
            <div class="oc-desc">Première utilisation de FastShare</div>
          </div>
          <div class="oc-arrow">{@render icon("arrow-right", 18)}</div>
        </button>

        <button class="option-card" on:click={() => etape = "lier"}>
          <div class="oc-icon">{@render icon("link", 22)}</div>
          <div class="oc-content">
            <div class="oc-title">Se connecter à un compte</div>
            <div class="oc-desc">Sélectionner un appareil sur le réseau</div>
          </div>
          <div class="oc-arrow">{@render icon("arrow-right", 18)}</div>
        </button>
      </div>

      <div class="version">FastShare v{APP_VERSION}</div>

    {:else if etape === "creer"}
      <button class="back-btn" on:click={retour} aria-label="Retour">{@render icon("arrow-left", 14)}</button>

      <div class="logo-wrap">
        <div class="logo-sm">{@render icon("user-plus", 26)}</div>
        <h1>Créer un compte</h1>
        <p class="subtitle">Ta clé privée sera protégée par le keyring du système.</p>
      </div>

      <div class="field">
        <label for="pseudo-creer">Pseudo</label>
        <input
          id="pseudo-creer"
          type="text"
          bind:value={pseudoCreer}
          placeholder="ton pseudo"
          on:keydown={(e) => e.key === "Enter" && creer()}
        >
      </div>

      <div class="info-box">
        <span class="ico">{@render icon("shield", 16)}</span>
        <div class="txt">
          Ta clé privée sera stockée dans le <strong>keyring du système</strong>,
          déverrouillé par ton mot de passe de session.
        </div>
      </div>

      <button class="btn-primary" on:click={creer} disabled={loading || !pseudoCreer.trim()}>
        {loading ? "Création…" : "Créer mon identité"}
      </button>

    {:else if etape === "lier"}
      <button class="back-btn" on:click={retour} aria-label="Retour">{@render icon("arrow-left", 14)}</button>

      <div class="two-col">
        <div class="col-left">
          <div class="left-header">
            <h1>Se connecter à un compte</h1>
            <p class="left-subtitle">
              Choisis un appareil qui contient ton compte FastShare
            </p>
          </div>

          <section class="section-block">
            <div class="section-label">Prérequis</div>
            <div class="prereqs">
              <div class="prereq">
                <span class="check-icon">{@render icon("check", 14)}</span>
                <span class="prereq-text">FastShare ouvert sur l'appareil d'origine</span>
              </div>
              <div class="prereq">
                <span class="check-icon">{@render icon("check", 14)}</span>
                <span class="prereq-text">Les deux appareils sur le même réseau Wi-Fi</span>
              </div>
            </div>
          </section>

          <section class="section-block">
            <div class="section-label">Étapes</div>
            <div class="steps">
              <div class="step">
                <div class="step-num">1</div>
                <div class="step-content">
                  <div class="step-title">Sélectionne l'appareil</div>
                  <div class="step-desc">Clique sur l'appareil qui détient ton compte</div>
                </div>
              </div>
              <div class="step">
                <div class="step-num">2</div>
                <div class="step-content">
                  <div class="step-title">Accepte sur l'appareil d'origine</div>
                  <div class="step-desc">Une popup de confirmation apparaîtra sur l'autre appareil</div>
                </div>
              </div>
              <div class="step">
                <div class="step-num">3</div>
                <div class="step-content">
                  <div class="step-title">Connexion automatique</div>
                  <div class="step-desc">Ton compte sera déverrouillé ici une fois confirmé</div>
                </div>
              </div>
            </div>
          </section>

          <div class="scan-footer">
            <div class="scan-info">
              {#if scanning}
                <div class="scan-pulse"></div>
                <span>Recherche en cours…</span>
              {:else if scanError}
                <span class="scan-icon warn">{@render icon("alert-circle", 14)}</span>
                <span>Scan échoué</span>
              {:else if dernierScan}
                <span class="scan-icon success">{@render icon("check", 14)}</span>
                <span>
                  {appareils.length} appareil{appareils.length !== 1 ? "s" : ""}
                  {appareils.length !== 1 ? "trouvés" : "trouvé"}
                </span>
              {:else}
                <span>En attente…</span>
              {/if}
            </div>
            <button class="btn-rescan" on:click={scanAppareils} disabled={scanning}>
              {#if scanning}
                <span class="rescan-spinner"></span>
              {:else}
                {@render icon("refresh", 13)}
              {/if}
              <span>Rescanner</span>
            </button>
          </div>
        </div>

        <div class="col-right">
          <div class="col-right-header">
            <div class="crh-left">
              <span class="crh-title">Appareils sur le réseau</span>
            </div>
            <span class="crh-count">{appareils.length}</span>
          </div>

          <div class="appareils-scroll">
            {#if scanning}
              <div class="empty-right">
                <div class="big-spinner"></div>
                <div class="er-title">Recherche en cours…</div>
                <div class="er-desc">Détection des appareils FastShare à proximité</div>
              </div>
            {:else if scanError}
              <div class="empty-right">
                <div class="er-icon-wrap error">{@render icon("alert-circle", 36)}</div>
                <div class="er-title">Aucun appareil trouvé</div>
                <div class="er-desc">
                  Vérifie que l'appareil qui contient ton compte a FastShare ouvert
                  et que les deux appareils sont sur le même Wi-Fi.
                </div>
              </div>
            {:else if appareils.length === 0}
              <div class="empty-right">
                <div class="er-icon-wrap">{@render icon("radar", 36)}</div>
                <div class="er-title">Aucun appareil sur le réseau</div>
                <div class="er-desc">
                  Lance FastShare sur ton autre appareil et assure-toi que les deux sont sur le même Wi-Fi.
                </div>
              </div>
            {:else}
              {#each appareils as a}
                <button class="appareil-item" on:click={() => selectionnerAppareil(a)}>
                  <div class="appareil-avatar">
                    {a.pseudo[0].toUpperCase()}
                    <span class="online-dot"></span>
                  </div>
                  <div class="appareil-info">
                    <div class="appareil-name">{a.pseudo}</div>
                    <div class="appareil-addr">{a.adresse}</div>
                  </div>
                  <div class="appareil-arrow">{@render icon("chevron-right", 16)}</div>
                </button>
              {/each}
            {/if}
          </div>
        </div>
      </div>

    {:else if etape === "attente"}
      <button class="back-btn" on:click={retour} aria-label="Retour">{@render icon("arrow-left", 14)}</button>

      <div class="logo-wrap">
        <div class="logo-sm attente">{@render icon("link", 26)}</div>
        <h1>Demande envoyée</h1>
        <p class="subtitle">
          En attente de confirmation sur <strong>{appareilSelectionne.pseudo}</strong>
        </p>
      </div>

      <div class="attente-visual">
        <div class="pulse-ring"></div>
        <div class="pulse-ring delay-1"></div>
        <div class="pulse-ring delay-2"></div>
        <div class="attente-icon">{@render icon("link", 28)}</div>
      </div>

      <div class="attente-info">
        <span class="ico">{@render icon("lightbulb", 15)}</span>
        <div class="txt">
          Sur <strong>{appareilSelectionne.pseudo}</strong>, une popup apparaîtra.
          Clique sur <strong>"Accepter"</strong> pour confirmer la liaison.
        </div>
      </div>

      <button class="btn-secondary" on:click={annulerAttente}>
        Annuler la demande
      </button>

    {:else if etape === "succes"}
      <div class="logo-wrap">
        <div class="logo-sm succes">{@render icon("check", 26)}</div>
        <h1>Connexion réussie</h1>
        <p class="subtitle">
          Ton compte a été lié à cet appareil.<br>
          Redirection en cours…
        </p>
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
    max-width: 460px;
    background: var(--bg-panel);
    border: 1px solid var(--border-strong);
    border-radius: 18px;
    padding: 32px;
    box-shadow: 0 20px 60px rgba(0, 0, 0, 0.5);
    position: relative;
    transition: max-width 0.3s ease;
  }

  .identity-card.wide { max-width: 960px; padding: 36px 40px; }

  .back-btn {
    position: absolute;
    top: 20px;
    left: 20px;
    width: 30px;
    height: 30px;
    border-radius: 7px;
    background: transparent;
    border: 1px solid var(--border-strong);
    color: var(--text-dim);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: all 0.15s;
    z-index: 2;
  }
  .back-btn:hover { background: var(--bg-hover); border-color: var(--accent-dim); color: var(--accent); }

  .logo-wrap { text-align: center; margin-bottom: 28px; margin-top: 8px; }
  .logo {
    width: 60px; height: 60px; border-radius: 15px;
    background: linear-gradient(135deg, var(--accent), var(--accent-dim));
    display: flex; align-items: center; justify-content: center;
    font-size: 30px; margin: 0 auto 18px;
    box-shadow: 0 12px 32px rgba(77, 208, 225, 0.25);
  }
  .logo-sm {
    width: 52px; height: 52px; border-radius: 13px;
    background: rgba(77, 208, 225, 0.10);
    color: var(--accent);
    display: flex; align-items: center; justify-content: center;
    margin: 0 auto 16px;
  }
  .logo-sm.attente { animation: breathe 2s ease-in-out infinite; }
  @keyframes breathe { 0%, 100% { transform: scale(1); } 50% { transform: scale(1.05); } }
  .logo-sm.succes {
    color: var(--success);
    background: rgba(102, 187, 106, 0.12);
    border: 1px solid rgba(102, 187, 106, 0.3);
    animation: pop 0.5s ease;
  }
  @keyframes pop {
    0% { transform: scale(0.5); opacity: 0; }
    60% { transform: scale(1.15); opacity: 1; }
    100% { transform: scale(1); }
  }

  h1 { font-size: 20px; font-weight: 700; margin-bottom: 6px; letter-spacing: -0.3px; }
  .subtitle { font-size: 13px; color: var(--text-dim); line-height: 1.5; }

  .options { display: flex; flex-direction: column; gap: 10px; margin-bottom: 20px; }
  .option-card {
    display: flex; align-items: center; gap: 14px;
    padding: 16px 18px;
    background: var(--bg-elev); border: 1px solid var(--border-strong);
    border-radius: 12px; cursor: pointer; text-align: left;
    transition: all 0.2s; width: 100%; color: var(--text); font-family: inherit;
  }
  .option-card:hover {
    border-color: var(--accent-dim);
    transform: translateY(-2px);
    box-shadow: 0 8px 24px -8px rgba(77, 208, 225, 0.3);
    background: linear-gradient(135deg, rgba(77, 208, 225, 0.04) 0%, var(--bg-elev) 100%);
  }
  .oc-icon {
    width: 44px; height: 44px; border-radius: 10px;
    background: rgba(77, 208, 225, 0.10);
    color: var(--accent);
    display: flex; align-items: center; justify-content: center;
    flex-shrink: 0;
  }
  .oc-content { flex: 1; min-width: 0; }
  .oc-title { font-size: 15px; font-weight: 600; margin-bottom: 3px; }
  .oc-desc { font-size: 12px; color: var(--text-faint); }
  .oc-arrow {
    color: var(--text-faint);
    display: flex; align-items: center;
    transition: all 0.2s;
  }
  .option-card:hover .oc-arrow {
    color: var(--accent);
    transform: translateX(4px);
  }

  .field { margin-bottom: 16px; }
  .field label { display: block; font-size: 12px; color: var(--text-dim); margin-bottom: 7px; font-weight: 500; }
  .field input {
    width: 100%; background: var(--bg-elev); border: 1px solid var(--border-strong);
    color: var(--text); padding: 10px 13px; border-radius: 8px;
    font-size: 13px; outline: none; transition: all 0.15s; font-family: inherit;
  }
  .field input:focus { border-color: var(--accent-dim); box-shadow: 0 0 0 3px rgba(77, 208, 225, 0.08); }

  .info-box {
    display: flex; gap: 10px;
    padding: 12px 14px; border-radius: 9px; margin-bottom: 16px;
    background: rgba(77, 208, 225, 0.06);
    border: 1px solid rgba(77, 208, 225, 0.20);
    align-items: flex-start;
  }
  .info-box .ico { color: var(--accent); flex-shrink: 0; margin-top: 1px; display: flex; }
  .info-box .txt { font-size: 12px; line-height: 1.5; color: var(--text-dim); }

  .btn-primary {
    width: 100%; background: var(--accent); color: #000; border: none;
    padding: 12px; border-radius: 8px; font-weight: 600; font-size: 13px;
    cursor: pointer; font-family: inherit; transition: all 0.15s;
  }
  .btn-primary:hover:not(:disabled) { background: #5fdae9; box-shadow: 0 4px 20px rgba(77, 208, 225, 0.3); }
  .btn-primary:disabled { opacity: 0.4; cursor: not-allowed; }

  .btn-secondary {
    width: 100%; background: transparent; border: 1px solid var(--border-strong);
    color: var(--text); padding: 11px; border-radius: 8px; font-size: 13px;
    font-weight: 500; cursor: pointer; font-family: inherit;
    transition: all 0.15s; margin-top: 12px;
  }
  .btn-secondary:hover { background: var(--bg-hover); border-color: var(--accent-dim); color: var(--accent); }

  .two-col { display: grid; grid-template-columns: minmax(340px, 400px) 1fr; gap: 36px; align-items: stretch; }
  .col-left { display: flex; flex-direction: column; padding-top: 8px; }

  .left-header { margin-bottom: 24px; }
  .left-header h1 { font-size: 20px; font-weight: 700; margin-bottom: 6px; letter-spacing: -0.3px; }
  .left-subtitle { font-size: 12.5px; color: var(--text-dim); line-height: 1.5; }

  .section-block { margin-bottom: 24px; }
  .section-label {
    font-size: 10px; font-weight: 700; text-transform: uppercase;
    letter-spacing: 0.8px; color: var(--text-faint); margin-bottom: 12px;
  }

  .prereqs { display: flex; flex-direction: column; gap: 8px; }
  .prereq {
    display: flex; align-items: flex-start; gap: 10px;
    font-size: 12.5px; color: var(--text-dim); line-height: 1.5;
  }
  .check-icon { color: var(--success); flex-shrink: 0; margin-top: 2px; display: flex; }
  .prereq-text { flex: 1; }

  .steps { display: flex; flex-direction: column; gap: 16px; position: relative; }
  .step { display: flex; gap: 12px; align-items: flex-start; position: relative; }
  .step:not(:last-child)::before {
    content: ''; position: absolute; left: 11px; top: 26px; bottom: -14px;
    width: 1px; background: var(--border);
  }
  .step-num {
    width: 24px; height: 24px; border-radius: 50%;
    background: var(--bg-elev); border: 1px solid var(--border-strong);
    color: var(--text-dim);
    display: flex; align-items: center; justify-content: center;
    font-size: 11px; font-weight: 700;
    font-family: "SF Mono", Monaco, monospace;
    flex-shrink: 0; z-index: 1; transition: all 0.2s;
  }
  .step:hover .step-num { border-color: var(--accent-dim); color: var(--accent); }
  .step-content { flex: 1; min-width: 0; padding-top: 2px; }
  .step-title { font-size: 13px; font-weight: 600; color: var(--text); margin-bottom: 2px; line-height: 1.3; }
  .step-desc { font-size: 11.5px; color: var(--text-faint); line-height: 1.5; }

  .scan-footer {
    margin-top: auto; padding-top: 20px; border-top: 1px solid var(--border);
    display: flex; flex-direction: column; gap: 10px;
  }
  .scan-info { display: flex; align-items: center; gap: 8px; font-size: 11.5px; color: var(--text-dim); min-height: 20px; }
  .scan-pulse { width: 8px; height: 8px; border-radius: 50%; background: var(--accent); animation: pulse 1.2s ease-in-out infinite; flex-shrink: 0; }
  @keyframes pulse { 0%, 100% { opacity: 0.4; transform: scale(0.9); } 50% { opacity: 1; transform: scale(1.2); } }
  .scan-icon { display: flex; flex-shrink: 0; }
  .scan-icon.success { color: var(--success); }
  .scan-icon.warn { color: var(--warning); }

  .btn-rescan {
    display: flex; align-items: center; justify-content: center; gap: 8px;
    padding: 9px 14px;
    background: var(--bg-elev); border: 1px solid var(--border-strong);
    color: var(--text-dim); border-radius: 8px;
    font-size: 12px; font-weight: 500; font-family: inherit;
    cursor: pointer; transition: all 0.15s;
  }
  .btn-rescan:hover:not(:disabled) { background: var(--bg-hover); border-color: var(--accent-dim); color: var(--accent); }
  .btn-rescan:disabled { opacity: 0.6; cursor: wait; }
  .rescan-spinner {
    width: 12px; height: 12px;
    border: 2px solid currentColor; border-top-color: transparent;
    border-radius: 50%; animation: spin 0.8s linear infinite;
  }
  @keyframes spin { to { transform: rotate(360deg); } }

  .col-right {
    background: var(--bg-elev); border: 1px solid var(--border);
    border-radius: 12px; overflow: hidden;
    display: flex; flex-direction: column; min-height: 100%;
  }

  .col-right-header {
    padding: 14px 18px; border-bottom: 1px solid var(--border);
    display: flex; align-items: center; justify-content: space-between;
    background: rgba(0, 0, 0, 0.20); flex-shrink: 0;
  }
  .crh-left { display: flex; align-items: center; gap: 8px; }
  .crh-title {
    font-size: 10px; font-weight: 700; text-transform: uppercase;
    letter-spacing: 0.8px; color: var(--text-dim);
  }
  .crh-count {
    font-size: 10px; padding: 2px 8px;
    background: rgba(77, 208, 225, 0.15); color: var(--accent);
    border-radius: 10px; font-family: "SF Mono", Monaco, monospace; font-weight: 700;
  }

  .appareils-scroll { flex: 1; overflow-y: auto; padding: 10px; }

  .appareil-item {
    display: flex; align-items: center; gap: 14px;
    padding: 14px 16px;
    background: var(--bg-panel); border: 1px solid var(--border);
    border-radius: 10px; cursor: pointer; text-align: left;
    transition: all 0.15s; width: 100%; color: var(--text);
    font-family: inherit; margin-bottom: 8px;
  }
  .appareil-item:last-child { margin-bottom: 0; }
  .appareil-item:hover {
    border-color: var(--accent-dim);
    background: rgba(77, 208, 225, 0.04);
    transform: translateX(3px);
    box-shadow: 0 4px 12px -4px rgba(77, 208, 225, 0.2);
  }
  .appareil-avatar {
    width: 42px; height: 42px; border-radius: 50%;
    background: linear-gradient(135deg, #5e35b1, #ce93d8);
    color: #fff;
    display: flex; align-items: center; justify-content: center;
    font-weight: 700; font-size: 16px;
    flex-shrink: 0; position: relative;
  }
  .online-dot {
    position: absolute; bottom: 0; right: 0;
    width: 11px; height: 11px;
    background: var(--success); border-radius: 50%;
    border: 2px solid var(--bg-panel);
    box-shadow: 0 0 6px var(--success);
  }
  .appareil-info { flex: 1; min-width: 0; }
  .appareil-name { font-size: 14px; font-weight: 600; margin-bottom: 3px; }
  .appareil-addr {
    font-size: 11px; color: var(--text-faint);
    font-family: "SF Mono", Monaco, monospace;
  }
  .appareil-arrow {
    color: var(--text-faint);
    transition: all 0.15s; flex-shrink: 0;
    display: flex; align-items: center;
  }
  .appareil-item:hover .appareil-arrow {
    color: var(--accent);
    transform: translateX(3px);
  }

  .empty-right {
    display: flex; flex-direction: column; align-items: center; justify-content: center;
    padding: 60px 30px; text-align: center; min-height: 320px; height: 100%;
  }
  .er-icon-wrap {
    width: 56px; height: 56px; border-radius: 14px;
    background: var(--bg-panel); border: 1px solid var(--border);
    color: var(--text-faint);
    display: flex; align-items: center; justify-content: center;
    margin-bottom: 18px;
  }
  .er-icon-wrap.error {
    color: var(--warning);
    border-color: rgba(255, 167, 38, 0.25);
    background: rgba(255, 167, 38, 0.05);
  }
  .er-title { font-size: 13.5px; color: var(--text-dim); font-weight: 600; margin-bottom: 8px; }
  .er-desc { font-size: 11.5px; color: var(--text-faint); line-height: 1.6; max-width: 280px; }
  .big-spinner {
    width: 32px; height: 32px;
    border: 2.5px solid var(--border-strong); border-top-color: var(--accent);
    border-radius: 50%; animation: spin 1s linear infinite; margin-bottom: 16px;
  }

  .attente-visual {
    position: relative; display: flex; align-items: center; justify-content: center;
    height: 120px; margin: 24px 0 20px;
  }
  .attente-icon {
    width: 56px; height: 56px; border-radius: 50%;
    background: var(--bg-elev); border: 1px solid var(--border-strong);
    color: var(--accent);
    display: flex; align-items: center; justify-content: center;
    position: relative; z-index: 2;
  }
  .pulse-ring {
    position: absolute; width: 56px; height: 56px; border-radius: 50%;
    border: 1px solid rgba(77, 208, 225, 0.4);
    animation: pulseRing 2.5s ease-out infinite;
    z-index: 1;
  }
  .pulse-ring.delay-1 { animation-delay: 0.8s; }
  .pulse-ring.delay-2 { animation-delay: 1.6s; }
  @keyframes pulseRing {
    0% { transform: scale(1); opacity: 0.7; }
    100% { transform: scale(2.5); opacity: 0; }
  }

  .attente-info {
    display: flex; gap: 10px;
    padding: 12px 14px;
    background: rgba(77, 208, 225, 0.06);
    border: 1px solid rgba(77, 208, 225, 0.20);
    border-radius: 9px; margin-bottom: 8px; align-items: flex-start;
  }
  .attente-info .ico { color: var(--accent); flex-shrink: 0; margin-top: 1px; display: flex; }
  .attente-info .txt { font-size: 12px; line-height: 1.5; color: var(--text-dim); }

  .identity-card .logo-wrap { padding-top: 40px; }

  .version {
    text-align: center; font-size: 10px; color: var(--text-faint);
    font-family: "SF Mono", Monaco, monospace; padding-top: 8px;
  }

  @media (max-width: 900px) {
    .two-col { grid-template-columns: 1fr; gap: 24px; }
    .col-right { min-height: 300px; }
    .identity-card.wide { padding: 28px; }
  }

  @media (max-width: 600px) {
    .identity-screen { padding: 20px 12px; }
    .identity-card { padding: 24px 20px; border-radius: 14px; }
    .identity-card.wide { padding: 20px 16px; }
    .identity-card .logo { width: 52px; height: 52px; font-size: 26px; margin-bottom: 14px; }
    h1 { font-size: 18px; }
    .subtitle { font-size: 12.5px; }
    .left-header h1 { font-size: 17px; }
    .oc-icon { width: 40px; height: 40px; }
    .oc-title { font-size: 14px; }
    .oc-desc { font-size: 11.5px; }
    .option-card { padding: 14px; gap: 12px; }
    .step-title { font-size: 12.5px; }
    .step-desc { font-size: 11px; }
    .appareil-name { font-size: 13px; }
    .appareil-addr { font-size: 10px; }
    .appareil-avatar { width: 38px; height: 38px; font-size: 14px; }
    .attente-icon { width: 48px; height: 48px; }
    .pulse-ring { width: 48px; height: 48px; }
  }
</style>
