<script>
  import { vueActive, pairActif, toast } from "./stores.js";
  import { tauri } from "./tauri.js";

  $: currentPair = $pairActif;

  const vues = [
    { id: "chat", label: "Chat", icone: "💬" },
    { id: "transfert", label: "Transfert", icone: "📤" },
    { id: "periph", label: "Périphérique", icone: "📁" },
  ];

  async function aller(id) {
    if (!currentPair) return;

    // Si déconnecté, reconnecter d'abord
    if (currentPair.etat !== "connected") {
      try {
        await tauri.sessions.ouvrir(
          currentPair.account_id,
          currentPair.device_id,
          "transfert"
        );
      } catch (e) {
        toast("Erreur", `Reconnexion échouée : ${e.message || e}`, "error");
      }
      return;
    }

    pairActif.set(currentPair);
    vueActive.set(id);
  }
</script>

{#if currentPair}
<div class="pair-pills">
  {#each vues as v}
    <button
      class="pill"
      class:active={$vueActive === v.id}
      on:click={() => aller(v.id)}
      title={v.label}
    >
      <span class="pill-icon">{v.icone}</span>
      <span class="pill-label">{v.label}</span>
    </button>
  {/each}
</div>
{/if}

<style>
  .pair-pills {
    display: flex;
    gap: 6px;
    margin-left: 10px;
    flex-wrap: wrap;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border-radius: 8px;
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
    font-family: inherit;
    white-space: nowrap;
    border: 1px solid var(--border);
    background: var(--bg-elev);
    color: var(--text-dim);
    transition: all 0.15s;
  }
  .pill:hover {
    border-color: var(--border-strong);
    color: var(--text);
    background: var(--bg-hover);
  }
  .pill.active {
    background: rgba(77, 208, 225, 0.12);
    border-color: var(--accent-dim);
    color: var(--accent);
  }
  .pill-icon { font-size: 14px; }
  .pill-label { font-size: 12.5px; }
</style>
