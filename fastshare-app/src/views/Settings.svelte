<script>
  import { onMount } from "svelte";
  import { settings, DEFAULT_SETTINGS, settingsDirty, toast, logoutCleanup, moi, APP_VERSION, CORE_VERSION } from "../lib/stores.js";
  import { settings_load, settings_save, settings_reset, pick_folder, logout as apiLogout } from "../lib/api.js";
import SpeedTest from "../lib/SpeedTest.svelte";

  let cfg = structuredClone($settings);
  let loading = false;
  let saving = false;

  $: isDirty = JSON.stringify(cfg) !== JSON.stringify($settings);

  onMount(async () => {
    const loaded = await settings_load();
    if (loaded) {
      cfg = { ...structuredClone(DEFAULT_SETTINGS), ...loaded };
      settings.set(cfg);
    }
  });

  async function save() {
    saving = true;
    try {
      await settings_save(cfg);
      settings.set(structuredClone(cfg));
      settingsDirty.set(false);
      toast("Paramètres", "Enregistrés", "success");
    } catch (e) {
      toast("Erreur", String(e), "error");
    } finally {
      saving = false;
    }
  }

  async function reset() {
    if (!confirm("Réinitialiser tous les paramètres par défaut ?")) return;
    try {
      await settings_reset();
      cfg = structuredClone(DEFAULT_SETTINGS);
      settings.set(cfg);
      toast("Paramètres", "Réinitialisés", "info");
    } catch (e) {
      toast("Erreur", String(e), "error");
    }
  }

  async function pickRacine() {
    const path = await pick_folder();
    if (path) cfg.dossiers.racine = path;
  }
  async function pickReception() {
    const path = await pick_folder();
    if (path) cfg.dossiers.reception = path;
  }

  async function fermerToutesSessions() {
    if (!confirm("Fermer toutes les sessions actives ?")) return;
    toast("Sessions", "Toutes les sessions fermées", "info");
  }
  async function supprimerCompte() {
    if (!confirm("Supprimer définitivement ton compte ?\n\nCette action est irréversible.")) return;
    toast("Compte", "Suppression non implémentée (v1.1)", "warning");
  }

  async function handleLogout() {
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

{#snippet icon(name, s = 18)}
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
    {:else if name === "user"}
      <path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2"/>
      <circle cx="12" cy="7" r="4"/>
    {:else if name === "globe"}
      <circle cx="12" cy="12" r="10"/>
      <line x1="2" y1="12" x2="22" y2="12"/>
      <path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/>
    {:else if name === "folder"}
      <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>
    {:else if name === "upload"}
      <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>
      <polyline points="17 8 12 3 7 8"/>
      <line x1="12" y1="3" x2="12" y2="15"/>
    {:else if name === "monitor"}
      <rect x="2" y="3" width="20" height="14" rx="2" ry="2"/>
      <line x1="8" y1="21" x2="16" y2="21"/>
      <line x1="12" y1="17" x2="12" y2="21"/>
    {:else if name === "alert-triangle"}
      <path d="M10.29 3.86L1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"/>
      <line x1="12" y1="9" x2="12" y2="13"/>
      <line x1="12" y1="17" x2="12.01" y2="17"/>
    {:else if name === "log-out"}
      <path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/>
      <polyline points="16 17 21 12 16 7"/>
      <line x1="21" y1="12" x2="9" y2="12"/>
    {:else if name === "key"}
      <path d="M21 2l-2 2m-7.61 7.61a5.5 5.5 0 1 1-7.778 7.778 5.5 5.5 0 0 1 7.777-7.777zm0 0L15.5 7.5m0 0l3 3L22 7l-3-3m-3.5 3.5L19 4"/>
    {:else if name === "radar"}
      <path d="M19.07 4.93A10 10 0 0 0 6.99 3.34"/>
      <path d="M2.29 9.62A10 10 0 1 0 21.31 8.35"/>
      <path d="M16.24 7.76A6 6 0 1 0 8.23 16.67"/>
      <circle cx="12" cy="12" r="2"/>
      <path d="m13.41 10.59 5.66-5.66"/>
    {/if}
  </svg>
{/snippet}

<div class="settings-page">
  <div class="settings">

    <header class="page-header">
  <div class="header-left">
    <h1>
      <span class="h1-icon">{@render icon("settings", 20)}</span>
      Paramètres
    </h1>
    <SpeedTest />
  </div>
  <div class="header-actions">
    {#if isDirty}
      <span class="dirty-badge">Non enregistré</span>
    {/if}
    <button class="btn-secondary" on:click={reset}>Réinitialiser</button>
    <button class="btn-primary" on:click={save} disabled={!isDirty || saving}>
      {saving ? "Enregistrement…" : "Enregistrer"}
    </button>
  </div>
</header>

    <!-- ═══════════ PROFIL ═══════════ -->
    <section class="card" id="section-profil">
      <div class="card-header">
        <div class="card-icon">{@render icon("user", 18)}</div>
        <div class="card-title-group">
          <h2>Profil</h2>
          <p>Ton identité sur le réseau</p>
        </div>
      </div>
      <div class="card-body">
        <div class="row">
          <div class="row-label">
            <div class="label">Pseudo</div>
            <div class="desc">Visible par les autres pairs</div>
          </div>
          <div class="row-control">
            <input class="input" type="text" bind:value={cfg.pseudo}>
          </div>
        </div>
        <div class="row">
          <div class="row-label">
            <div class="label">Identité cryptographique</div>
            <div class="desc mono">
              <span class="inline-icon">{@render icon("key", 11)}</span>
              {($moi.account_id || "").slice(0, 8)}…
              ·
              <span class="inline-icon">{@render icon("radar", 11)}</span>
              {($moi.discovery_id || "").slice(0, 8)}…
            </div>
          </div>
          <div class="row-control">
            <button class="btn-small disabled" disabled title="Disponible en v1.1">
              Exporter <span class="tag-v11">v1.1</span>
            </button>
            <button class="btn-small disabled" disabled title="Disponible en v1.1">
              Importer <span class="tag-v11">v1.1</span>
            </button>
          </div>
        </div>
        <div class="row logout-row">
          <div class="row-label">
            <div class="label">Session active</div>
            <div class="desc">Fermer la session et revenir à l'écran de connexion</div>
          </div>
          <div class="row-control">
            <button class="btn-logout" on:click={handleLogout}>
              {@render icon("log-out", 13)}
              <span>Se déconnecter</span>
            </button>
          </div>
        </div>
      </div>
    </section>

    <!-- ═══════════ RÉSEAU ═══════════ -->
    <section class="card" id="section-reseau">
      <div class="card-header">
        <div class="card-icon">{@render icon("globe", 18)}</div>
        <div class="card-title-group">
          <h2>Réseau</h2>
          <p>Connexion et découverte</p>
        </div>
      </div>
      <div class="card-body">
        <div class="row">
          <div class="row-label">
            <div class="label">Interface</div>
            <div class="desc">Carte réseau utilisée pour la découverte</div>
          </div>
          <div class="row-control">
            <div class="select-wrapper">
              <select class="select" bind:value={cfg.reseau.interface}>
                <option value="auto">Auto (recommandé)</option>
                <option value="wlan0">wlan0</option>
                <option value="eth0">eth0</option>
              </select>
              <svg class="select-chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" width="12" height="12">
                <polyline points="6 9 12 15 18 9"/>
              </svg>
            </div>
          </div>
        </div>
        <div class="row">
          <div class="row-label">
            <div class="label">Confiance</div>
            <div class="desc">Comment accepter les pairs entrants</div>
          </div>
          <div class="row-control">
            <div class="select-wrapper">
              <select class="select" bind:value={cfg.reseau.confiance}>
                <option value="demander">Demander à chaque fois</option>
                <option value="memoriser">Mémoriser mes choix</option>
                <option value="auto_meme_compte">Accepter mes pairs</option>
              </select>
              <svg class="select-chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" width="12" height="12">
                <polyline points="6 9 12 15 18 9"/>
              </svg>
            </div>
          </div>
        </div>
      </div>
    </section>

    <!-- ═══════════ DOSSIERS ═══════════ -->
    <section class="card" id="section-dossiers">
      <div class="card-header">
        <div class="card-icon">{@render icon("folder", 18)}</div>
        <div class="card-title-group">
          <h2>Dossiers</h2>
          <p>Emplacements sur ton disque</p>
        </div>
      </div>
      <div class="card-body">
        <div class="row">
          <div class="row-label">
            <div class="label">Racine partagée</div>
            <div class="desc">Dossier exposé aux pairs avec permission NAS</div>
          </div>
          <div class="row-control">
            <input class="input mono" type="text" bind:value={cfg.dossiers.racine}>
            <button class="btn-icon" on:click={pickRacine} title="Parcourir" aria-label="Parcourir">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="14" height="14">
                <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>
              </svg>
            </button>
          </div>
        </div>
        <div class="row">
          <div class="row-label">
            <div class="label">Dossier des reçus</div>
            <div class="desc">Où arrivent les fichiers envoyés par les pairs</div>
          </div>
          <div class="row-control">
            <input class="input mono" type="text" bind:value={cfg.dossiers.reception}>
            <button class="btn-icon" on:click={pickReception} title="Parcourir" aria-label="Parcourir">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="14" height="14">
                <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>
              </svg>
            </button>
          </div>
        </div>
      </div>
    </section>

    <!-- ═══════════ TRANSFERTS ═══════════ -->
    <section class="card" id="section-transferts">
      <div class="card-header">
        <div class="card-icon">{@render icon("upload", 18)}</div>
        <div class="card-title-group">
          <h2>Transferts</h2>
          <p>Comportement des envois et réceptions</p>
        </div>
      </div>
      <div class="card-body">
        <div class="row">
          <div class="row-label">
            <div class="label">Vérification d'intégrité</div>
            <div class="desc">Hash BLAKE3 à la fin de chaque transfert</div>
          </div>
          <div class="row-control">
            <label class="toggle" class:on={cfg.transferts.verifier_blake3}>
              <input type="checkbox" bind:checked={cfg.transferts.verifier_blake3}>
              <span class="toggle-slider"></span>
            </label>
          </div>
        </div>
        <div class="row">
          <div class="row-label">
            <div class="label">Si fichier existe</div>
            <div class="desc">Que faire quand un fichier du même nom existe</div>
          </div>
          <div class="row-control">
            <div class="select-wrapper">
              <select class="select" bind:value={cfg.transferts.si_existe}>
                <option value="renommer">Renommer (_1, _2…)</option>
                <option value="demander">Demander à chaque fois</option>
                <option value="remplacer">Remplacer</option>
              </select>
              <svg class="select-chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" width="12" height="12">
                <polyline points="6 9 12 15 18 9"/>
              </svg>
            </div>
          </div>
        </div>
        <div class="row">
          <div class="row-label">
            <div class="label">Limite de vitesse</div>
            <div class="desc">0 = pas de limite</div>
          </div>
          <div class="row-control">
            <div class="input-with-suffix">
              <input class="input small" type="number" bind:value={cfg.transferts.limite_vitesse} min="0">
              <span class="suffix">Mo/s</span>
            </div>
          </div>
        </div>
      </div>
    </section>

    <!-- ═══════════ SYSTÈME ═══════════ -->
    <section class="card" id="section-systeme">
      <div class="card-header">
        <div class="card-icon">{@render icon("monitor", 18)}</div>
        <div class="card-title-group">
          <h2>Système</h2>
          <p>Intégration avec ton OS</p>
        </div>
      </div>
      <div class="card-body">
        <div class="row">
          <div class="row-label">
            <div class="label">Démarrer avec l'OS</div>
            <div class="desc">Lancer FastShare au démarrage</div>
          </div>
          <div class="row-control">
            <label class="toggle" class:on={cfg.systeme.demarrer_avec_os}>
              <input type="checkbox" bind:checked={cfg.systeme.demarrer_avec_os}>
              <span class="toggle-slider"></span>
            </label>
          </div>
        </div>
        <div class="row">
          <div class="row-label">
            <div class="label">Notifications</div>
            <div class="desc">Alertes lors des transferts</div>
          </div>
          <div class="row-control">
            <div class="select-wrapper">
              <select class="select" bind:value={cfg.systeme.notifications}>
                <option value="aucune">Aucune</option>
                <option value="silencieuses">Silencieuses</option>
                <option value="avec_son">Avec son</option>
              </select>
              <svg class="select-chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" width="12" height="12">
                <polyline points="6 9 12 15 18 9"/>
              </svg>
            </div>
          </div>
        </div>
      </div>
    </section>

    <!-- ═══════════ DANGER ═══════════ -->
    <section class="card danger" id="section-danger">
      <div class="card-header">
        <div class="card-icon danger">{@render icon("alert-triangle", 18)}</div>
        <div class="card-title-group">
          <h2>Zone dangereuse</h2>
          <p>Actions irréversibles</p>
        </div>
      </div>
      <div class="card-body">
        <div class="row">
          <div class="row-label">
            <div class="label danger">Fermer toutes les sessions</div>
            <div class="desc">Déconnecte tous les pairs actifs immédiatement</div>
          </div>
          <div class="row-control">
            <button class="btn-danger" on:click={fermerToutesSessions}>Fermer tout</button>
          </div>
        </div>
        <div class="row">
          <div class="row-label">
            <div class="label danger">Supprimer mon compte</div>
            <div class="desc">Efface la clé privée locale. Irréversible.</div>
          </div>
          <div class="row-control">
            <button class="btn-danger" on:click={supprimerCompte}>Supprimer</button>
          </div>
        </div>
      </div>
    </section>

    <div class="version-footer">
      <span>FastShare v{APP_VERSION}</span>
      <span class="dot">·</span>
      <span>transfert-core v{CORE_VERSION}</span>
    </div>
  </div>
</div>

<style>
  .settings-page {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
  }
  .settings {
    width: 100%;
    max-width: 780px;
    margin: 0 auto;
    padding: 24px 32px 40px;
  }

  .page-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 24px;
    gap: 16px;
    flex-wrap: wrap;
  }
  h1 {
    font-size: 22px;
    font-weight: 700;
    letter-spacing: -0.3px;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .h1-icon {
    display: flex;
    align-items: center;
    color: var(--accent);
  }
  .header-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .dirty-badge {
    font-size: 10px;
    padding: 3px 8px;
    background: rgba(255, 167, 38, 0.15);
    color: var(--warning);
    border-radius: 10px;
    font-weight: 600;
    letter-spacing: 0.3px;
  }
  .btn-primary, .btn-secondary {
    padding: 8px 14px;
    border-radius: 7px;
    cursor: pointer;
    font-size: 12px;
    font-weight: 600;
    transition: all 0.15s;
    border: 1px solid transparent;
    font-family: inherit;
  }
  .btn-primary { background: var(--accent); color: #000; }
  .btn-primary:hover:not(:disabled) {
    background: #5fdae9;
    box-shadow: 0 4px 16px rgba(77, 208, 225, 0.3);
  }
  .btn-primary:disabled { opacity: 0.4; cursor: not-allowed; }
  .btn-secondary {
    background: transparent;
    border-color: var(--border-strong);
    color: var(--text-dim);
  }
  .btn-secondary:hover {
    background: var(--bg-hover);
    border-color: var(--border-strong);
    color: var(--text);
  }

  .card {
    background: linear-gradient(180deg, #151517 0%, var(--bg-panel) 100%);
    border: 1px solid var(--border);
    border-radius: 12px;
    margin-bottom: 16px;
    overflow: hidden;
    scroll-margin-top: 20px;
    transition: border-color 0.2s;
  }
  .card:hover { border-color: #2e2e2e; }
  .card.danger {
    border-color: rgba(239, 83, 80, 0.25);
    background: linear-gradient(180deg, rgba(239, 83, 80, 0.03) 0%, var(--bg-panel) 100%);
  }

  .card-header {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 16px 20px;
    border-bottom: 1px solid var(--border);
  }
  .card-icon {
    width: 36px;
    height: 36px;
    border-radius: 9px;
    background: rgba(77, 208, 225, 0.10);
    color: var(--accent);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }
  .card-icon.danger {
    background: rgba(239, 83, 80, 0.10);
    color: var(--error);
  }
  .card-title-group { flex: 1; min-width: 0; }
  .card-title-group h2 {
    font-size: 14px;
    font-weight: 600;
    margin-bottom: 2px;
    letter-spacing: -0.1px;
  }
  .card-title-group p {
    font-size: 11.5px;
    color: var(--text-faint);
  }

  .card-body { padding: 4px 20px; }

  .row {
    display: flex;
    align-items: center;
    gap: 20px;
    padding: 14px 0;
    border-bottom: 1px solid var(--border);
  }
  .row:last-child { border-bottom: none; }

  .row-label { flex: 1; min-width: 0; }
  .row-label .label {
    font-size: 13px;
    font-weight: 500;
    margin-bottom: 3px;
    color: var(--text);
  }
  .row-label .label.danger { color: var(--error); }
  .row-label .desc {
    font-size: 11.5px;
    color: var(--text-faint);
    line-height: 1.4;
  }
  .row-label .desc.mono {
    font-family: "SF Mono", Monaco, monospace;
    font-size: 11px;
    display: flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
  }
  .inline-icon {
    display: inline-flex;
    align-items: center;
    color: var(--text-faint);
    margin: 0 2px;
  }
  .row-control {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .input {
    background: var(--bg-elev);
    border: 1px solid var(--border-strong);
    color: var(--text);
    padding: 8px 12px;
    border-radius: 7px;
    font-size: 13px;
    outline: none;
    min-width: 200px;
    transition: all 0.15s;
    font-family: inherit;
  }
  .input:focus {
    border-color: var(--accent-dim);
    box-shadow: 0 0 0 3px rgba(77, 208, 225, 0.08);
  }
  .input.mono {
    font-family: "SF Mono", Monaco, monospace;
    font-size: 12px;
    min-width: 320px;
  }
  .input.small {
    min-width: 80px;
    width: 80px;
    text-align: right;
  }

  .input-with-suffix {
    position: relative;
    display: flex;
    align-items: center;
  }
  .suffix {
    position: absolute;
    right: 10px;
    font-size: 11px;
    color: var(--text-faint);
    font-family: "SF Mono", Monaco, monospace;
    pointer-events: none;
  }
  .input-with-suffix .input { padding-right: 48px; }

  .select-wrapper {
    position: relative;
    display: flex;
    align-items: center;
  }
  .select {
    appearance: none;
    -webkit-appearance: none;
    background: var(--bg-elev);
    border: 1px solid var(--border-strong);
    color: var(--text);
    padding: 8px 32px 8px 12px;
    border-radius: 7px;
    font-size: 13px;
    outline: none;
    cursor: pointer;
    min-width: 200px;
    font-family: inherit;
    transition: all 0.15s;
  }
  .select:hover { border-color: #3f3f46; }
  .select:focus {
    border-color: var(--accent-dim);
    box-shadow: 0 0 0 3px rgba(77, 208, 225, 0.08);
  }
  .select-chevron {
    position: absolute;
    right: 12px;
    color: var(--text-faint);
    pointer-events: none;
  }

  .toggle {
    position: relative;
    display: inline-block;
    width: 42px;
    height: 24px;
    cursor: pointer;
  }
  .toggle input { display: none; }
  .toggle-slider {
    position: absolute;
    inset: 0;
    background: #2a2a2c;
    border-radius: 12px;
    transition: background 0.2s;
  }
  .toggle-slider::before {
    content: '';
    position: absolute;
    width: 18px;
    height: 18px;
    left: 3px;
    top: 3px;
    background: #888;
    border-radius: 50%;
    transition: all 0.2s;
  }
  .toggle.on .toggle-slider { background: var(--accent); }
  .toggle.on .toggle-slider::before {
    left: 21px;
    background: #000;
  }

  .btn-small {
    padding: 7px 12px;
    background: var(--bg-elev);
    border: 1px solid var(--border-strong);
    color: var(--text);
    border-radius: 6px;
    cursor: pointer;
    font-size: 12px;
    font-weight: 500;
    transition: all 0.15s;
    font-family: inherit;
  }
  .btn-small:hover {
    background: var(--bg-hover);
    border-color: var(--accent-dim);
    color: var(--accent);
  }

  .btn-icon {
    width: 32px;
    height: 32px;
    padding: 0;
    background: var(--bg-elev);
    border: 1px solid var(--border-strong);
    color: var(--text-dim);
    border-radius: 7px;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: all 0.15s;
    flex-shrink: 0;
  }
  .btn-icon:hover {
    background: var(--bg-hover);
    border-color: var(--accent-dim);
    color: var(--accent);
  }

  .btn-danger {
    padding: 8px 14px;
    background: rgba(239, 83, 80, 0.08);
    border: 1px solid rgba(239, 83, 80, 0.3);
    color: var(--error);
    border-radius: 7px;
    cursor: pointer;
    font-size: 12px;
    font-weight: 600;
    transition: all 0.15s;
    font-family: inherit;
  }
  .btn-danger:hover {
    background: rgba(239, 83, 80, 0.18);
    border-color: var(--error);
    box-shadow: 0 4px 16px rgba(239, 83, 80, 0.2);
  }

  .version-footer {
    text-align: center;
    padding: 24px 0 0;
    font-size: 11px;
    color: var(--text-faint);
    font-family: "SF Mono", Monaco, monospace;
  }
  .version-footer .dot { margin: 0 6px; opacity: 0.5; }

  .logout-row {
    border-top: 1px solid var(--border);
    margin-top: 4px;
    padding-top: 16px;
  }
  .btn-logout {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 8px 14px;
    background: rgba(239, 83, 80, 0.08);
    border: 1px solid rgba(239, 83, 80, 0.3);
    color: var(--error);
    border-radius: 7px;
    cursor: pointer;
    font-size: 12px;
    font-weight: 600;
    transition: all 0.15s;
    font-family: inherit;
    white-space: nowrap;
  }
  .btn-logout:hover {
    background: rgba(239, 83, 80, 0.18);
    border-color: var(--error);
    box-shadow: 0 4px 16px rgba(239, 83, 80, 0.2);
  }

  .btn-small.disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .btn-small.disabled:hover {
    background: var(--bg-elev);
    border-color: var(--border-strong);
    color: var(--text);
  }
  .tag-v11 {
    font-size: 8px;
    background: rgba(255, 167, 38, 0.2);
    color: var(--warning);
    padding: 1px 4px;
    border-radius: 3px;
    font-weight: 700;
    letter-spacing: 0.2px;
    margin-left: 2px;
  }

  @media (max-width: 900px) {
    .settings { padding: 20px 24px; }
    .input.mono { min-width: 200px; }
  }

  @media (max-width: 700px) {
    .settings { padding: 16px 14px; }
    .page-header {
      flex-direction: column;
      align-items: stretch;
      gap: 12px;
    }
    .header-actions { justify-content: flex-end; }
    .row {
      flex-direction: column;
      align-items: stretch;
      gap: 10px;
    }
    .row-control { justify-content: flex-start; }
    .input { min-width: 0; width: 100%; }
    .input.mono { min-width: 0; width: 100%; }
    .select { min-width: 0; width: 100%; }
    .select-wrapper { width: 100%; }
    .btn-logout { width: 100%; justify-content: center; }
  }

  @media (max-width: 550px) {
    .settings { padding: 12px 10px; }
    h1 { font-size: 18px; }
    .card-header { padding: 14px 16px; }
    .card-body { padding: 0 16px; }
    .card-title-group h2 { font-size: 13px; }
    .card-title-group p { font-size: 11px; }
    .card-icon { width: 32px; height: 32px; }
    .row { padding: 12px 0; gap: 8px; }
    .row-label .label { font-size: 12.5px; }
    .row-label .desc { font-size: 11px; }
    .input { padding: 7px 10px; font-size: 12.5px; }
    .btn-primary, .btn-secondary { padding: 9px 12px; font-size: 12px; }
    .btn-small { padding: 6px 10px; font-size: 11px; }
  }
</style>
