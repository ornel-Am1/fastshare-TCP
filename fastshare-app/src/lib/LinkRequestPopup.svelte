<script>
  import { linkRequest, toast } from "./stores.js";
  import { link_accepter, link_refuser } from "./api.js";

  let loading = false;

  async function accepter() {
    if (loading) return;
    loading = true;
    try {
      await link_accepter();
      toast("Liaison acceptée", "L'appareil distant est maintenant connecté", "success");
    } catch (e) {
      toast("Erreur", `Acceptation échouée : ${e}`, "error");
    } finally {
      linkRequest.set(null);
      loading = false;
    }
  }

  async function refuser() {
    if (loading) return;
    loading = true;
    try {
      await link_refuser();
      toast("Demande refusée", "L'appareil distant a été notifié", "info");
    } catch (e) {
      toast("Erreur", `Refus échoué : ${e}`, "error");
    } finally {
      linkRequest.set(null);
      loading = false;
    }
  }
</script>

{#if $linkRequest}
  <div class="overlay">
    <div class="popup">
      <div class="popup-icon">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="28" height="28">
          <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/>
          <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>
        </svg>
      </div>

      <h2>Demande de liaison</h2>
      <p class="popup-desc">
        <strong>{$linkRequest.pair_pseudo || "Un appareil"}</strong> souhaite se connecter à ton compte FastShare.
      </p>

      <div class="popup-info">
        <div class="info-row">
          <span class="ir-label">Appareil</span>
          <span class="ir-value">{$linkRequest.pair_pseudo}</span>
        </div>
        {#if $linkRequest.adresse}
          <div class="info-row">
            <span class="ir-label">Adresse</span>
            <span class="ir-value mono">{$linkRequest.adresse}</span>
          </div>
        {/if}
      </div>

      <div class="popup-warning">
        <span class="pw-icon">⚠️</span>
        <span class="pw-text">
          N'accepte que si tu as lancé une demande de liaison depuis cet appareil.
        </span>
      </div>

      <div class="popup-actions">
        <button class="btn-refuser" on:click={refuser} disabled={loading}>
          Refuser
        </button>
        <button class="btn-accepter" on:click={accepter} disabled={loading}>
          {loading ? "…" : "Accepter"}
        </button>
      </div>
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
    animation: fadeIn 0.2s ease;
  }
  @keyframes fadeIn {
    from { opacity: 0; }
    to { opacity: 1; }
  }

  .popup {
    background: var(--bg-panel);
    border: 1px solid var(--border-strong);
    border-radius: 16px;
    padding: 32px;
    max-width: 420px;
    width: 100%;
    box-shadow: 0 30px 80px rgba(0, 0, 0, 0.7);
    animation: slideUp 0.3s cubic-bezier(0.16, 1, 0.3, 1);
  }
  @keyframes slideUp {
    from { transform: translateY(20px) scale(0.95); opacity: 0; }
    to { transform: translateY(0) scale(1); opacity: 1; }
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

  h2 {
    font-size: 18px;
    font-weight: 700;
    text-align: center;
    margin-bottom: 8px;
    letter-spacing: -0.3px;
  }

  .popup-desc {
    font-size: 13px;
    color: var(--text-dim);
    text-align: center;
    line-height: 1.5;
    margin-bottom: 20px;
  }

  .popup-info {
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 12px 14px;
    margin-bottom: 16px;
  }
  .info-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 4px 0;
    font-size: 12px;
  }
  .ir-label { color: var(--text-faint); }
  .ir-value { color: var(--text); font-weight: 500; }
  .ir-value.mono {
    font-family: "SF Mono", Monaco, monospace;
    font-size: 11px;
  }

  .popup-warning {
    display: flex;
    gap: 10px;
    padding: 10px 12px;
    background: rgba(255, 167, 38, 0.06);
    border: 1px solid rgba(255, 167, 38, 0.2);
    border-radius: 8px;
    margin-bottom: 20px;
    align-items: flex-start;
  }
  .pw-icon { font-size: 13px; flex-shrink: 0; margin-top: 1px; }
  .pw-text {
    font-size: 11.5px;
    color: var(--text-dim);
    line-height: 1.5;
  }

  .popup-actions {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .btn-refuser, .btn-accepter {
    padding: 11px;
    border-radius: 8px;
    font-weight: 600;
    font-size: 13px;
    cursor: pointer;
    font-family: inherit;
    transition: all 0.15s;
    border: 1px solid;
  }
  .btn-refuser {
    background: transparent;
    border-color: var(--border-strong);
    color: var(--text-dim);
  }
  .btn-refuser:hover:not(:disabled) {
    background: rgba(239, 83, 80, 0.08);
    border-color: rgba(239, 83, 80, 0.4);
    color: var(--error);
  }
  .btn-accepter {
    background: var(--accent);
    border-color: var(--accent);
    color: #000;
  }
  .btn-accepter:hover:not(:disabled) {
    background: #5fdae9;
    border-color: #5fdae9;
    box-shadow: 0 4px 20px rgba(77, 208, 225, 0.3);
  }
  .btn-refuser:disabled, .btn-accepter:disabled {
    opacity: 0.5;
    cursor: wait;
  }

  /* Fix position au démarrage */
  .overlay {
    width: 100vw;
    height: 100vh;
    will-change: opacity;
  }

  @media (max-width: 550px) {
    .popup {
      padding: 24px 20px;
    }
    .popup-icon {
      width: 48px;
      height: 48px;
      margin-bottom: 16px;
    }
    h2 { font-size: 17px; }
    .popup-desc { font-size: 12.5px; }
    .popup-actions {
      grid-template-columns: 1fr;
    }
    .btn-refuser, .btn-accepter {
      padding: 12px;
    }
  }
</style>
