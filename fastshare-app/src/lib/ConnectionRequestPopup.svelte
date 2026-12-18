<script>
  import { connectionRequests, toast } from "./stores.js";
  import { tauri } from "./tauri.js";

  let loading = false;

  $: current = $connectionRequests[0] || null;

  const intentLabels = {
    chat: { icon: "💬", label: "Discuter", desc: "veut ouvrir une conversation" },
    transfert: { icon: "📤", label: "Transfert", desc: "veut envoyer des fichiers" },
    periph: { icon: "📁", label: "Périphérique", desc: "veut accéder à tes fichiers" },
  };

  $: intentInfo = current && current.intent ? intentLabels[current.intent] || null : null;

  async function accepter() {
    if (loading || !current) return;
    loading = true;
    const conn_id = current.conn_id;
    try {
      await tauri.connection.accepter(conn_id);
      toast("Acceptée", `${current.pair_pseudo}`, "success");
    } catch (e) {
      toast("Erreur", String(e), "error");
    } finally {
      connectionRequests.update(list => list.filter(r => r.conn_id !== conn_id));
      loading = false;
    }
  }

  async function refuser() {
    if (loading || !current) return;
    loading = true;
    const conn_id = current.conn_id;
    try {
      await tauri.connection.refuser(conn_id);
      toast("Refusée", `${current.pair_pseudo}`, "info");
    } catch (e) {
      toast("Erreur", String(e), "error");
    } finally {
      connectionRequests.update(list => list.filter(r => r.conn_id !== conn_id));
      loading = false;
    }
  }

  async function accepterTout() {
    // Accepter toutes les demandes en attente
    const all = $connectionRequests;
    if (!all.length || loading) return;
    loading = true;
    try {
      for (const req of all) {
        await tauri.connection.accepter(req.conn_id).catch(() => {});
      }
      toast("Tout accepté", `${all.length} demande(s)`, "success");
    } finally {
      connectionRequests.set([]);
      loading = false;
    }
  }
</script>

{#if current}
  <div class="overlay">
    <div class="popup">
      <div class="popup-icon">
        {#if intentInfo}
          <span class="intent-big">{intentInfo.icon}</span>
        {:else}
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="28" height="28">
            <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/>
            <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>
          </svg>
        {/if}
      </div>

      <h2>Demande de connexion</h2>
      <p class="popup-desc">
        <strong>{current.pair_pseudo}</strong>
        {#if intentInfo}
          {intentInfo.desc} <span class="intent-badge">{intentInfo.label}</span>
        {:else}
          souhaite se connecter.
        {/if}
      </p>

      <div class="popup-info">
        <div class="info-row">
          <span class="ir-label">Appareil</span>
          <span class="ir-value">{current.pair_pseudo}</span>
        </div>
        {#if current.adresse}
          <div class="info-row">
            <span class="ir-label">Adresse</span>
            <span class="ir-value mono">{current.adresse}</span>
          </div>
        {/if}
        {#if intentInfo}
          <div class="info-row">
            <span class="ir-label">Permission</span>
            <span class="ir-value perm">{intentInfo.label}</span>
          </div>
        {/if}
      </div>

      {#if $connectionRequests.length > 1}
        <div class="queue-info">
          <span class="qi-icon">📋</span>
          <span>{$connectionRequests.length - 1} autre(s) demande(s) en attente</span>
        </div>
      {/if}

      <div class="popup-warning">
        <span class="pw-icon">⚠️</span>
        <span class="pw-text">
          N'accepte que si tu reconnais cet appareil.
        </span>
      </div>

      <div class="popup-actions">
        <button class="btn-refuser" on:click={refuser} disabled={loading}>Refuser</button>
        <button class="btn-accepter" on:click={accepter} disabled={loading}>
          {loading ? "…" : "Accepter"}
        </button>
      </div>

      {#if $connectionRequests.length > 1}
        <button class="btn-accept-all" on:click={accepterTout} disabled={loading}>
          ✓ Accepter toutes ({$connectionRequests.length})
        </button>
      {/if}
    </div>
  </div>
{/if}

<style>
  .overlay {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.75);
    backdrop-filter: blur(6px);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 10000;
    padding: 20px;
  }
  .popup {
    background: var(--bg-panel);
    border: 1px solid var(--border-strong);
    border-radius: 16px;
    padding: 32px;
    max-width: 440px;
    width: 100%;
    box-shadow: 0 30px 80px rgba(0, 0, 0, 0.7);
  }
  .popup-icon {
    width: 56px;
    height: 56px;
    border-radius: 14px;
    background: rgba(77, 208, 225, 0.12);
    color: var(--accent);
    display: flex;
    align-items: center;
    justify-content: center;
    margin: 0 auto 20px;
  }
  .intent-big { font-size: 28px; }
  h2 { font-size: 18px; font-weight: 700; text-align: center; margin-bottom: 8px; }
  .popup-desc { font-size: 13px; color: var(--text-dim); text-align: center; line-height: 1.5; margin-bottom: 20px; }
  .intent-badge {
    display: inline-block;
    padding: 1px 7px;
    background: rgba(77, 208, 225, 0.15);
    color: var(--accent);
    border-radius: 4px;
    font-size: 11px;
    font-weight: 600;
  }
  .popup-info {
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 12px 14px;
    margin-bottom: 16px;
  }
  .info-row { display: flex; justify-content: space-between; padding: 4px 0; font-size: 12px; }
  .ir-label { color: var(--text-faint); }
  .ir-value { color: var(--text); font-weight: 500; }
  .ir-value.mono { font-family: "SF Mono", Monaco, monospace; font-size: 11px; }
  .ir-value.perm { color: var(--accent); }
  .queue-info {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    background: rgba(77, 208, 225, 0.08);
    border: 1px solid rgba(77, 208, 225, 0.2);
    border-radius: 8px;
    font-size: 11.5px;
    color: var(--accent);
    margin-bottom: 12px;
  }
  .popup-warning {
    display: flex;
    gap: 10px;
    padding: 10px 12px;
    background: rgba(255, 167, 38, 0.06);
    border: 1px solid rgba(255, 167, 38, 0.2);
    border-radius: 8px;
    margin-bottom: 20px;
  }
  .pw-icon { font-size: 13px; }
  .pw-text { font-size: 11.5px; color: var(--text-dim); line-height: 1.5; }
  .popup-actions { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  .btn-refuser, .btn-accepter {
    padding: 11px;
    border-radius: 8px;
    font-weight: 600;
    font-size: 13px;
    cursor: pointer;
    font-family: inherit;
    border: 1px solid;
  }
  .btn-refuser { background: transparent; border-color: var(--border-strong); color: var(--text-dim); }
  .btn-refuser:hover:not(:disabled) { background: rgba(239, 83, 80, 0.08); border-color: rgba(239, 83, 80, 0.4); color: var(--error); }
  .btn-accepter { background: var(--accent); border-color: var(--accent); color: #000; }
  .btn-accepter:hover:not(:disabled) { background: #5fdae9; }
  .btn-accept-all {
    width: 100%;
    margin-top: 10px;
    padding: 9px;
    background: transparent;
    border: 1px solid var(--border-strong);
    color: var(--text-dim);
    border-radius: 8px;
    cursor: pointer;
    font-family: inherit;
    font-size: 12px;
    font-weight: 500;
  }
  .btn-accept-all:hover:not(:disabled) { background: var(--bg-hover); border-color: var(--success); color: var(--success); }
</style>
