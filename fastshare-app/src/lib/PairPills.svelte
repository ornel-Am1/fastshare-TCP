<script>
  import { vueActive, pairActif, toast, permissionsByPair } from "./stores.js";
  import { session_demander_perm } from "./api.js";

  let pending = { chat: false, transfert: false, periph: false };
  let requestedView = null;

  $: currentPair = $pairActif;
  $: perms = currentPair?.discovery_id ? ($permissionsByPair[currentPair.discovery_id] || { nas: false, transfert: false }) : { nas: false, transfert: false };
  $: canNas = perms.nas;
  $: canTransfert = perms.transfert;

  $: if (requestedView) {
    const view = requestedView;
    if ((view === "chat") || (view === "transfert" && canTransfert) || (view === "periph" && canNas)) {
      vueActive.set(view);
      pending = { chat: false, transfert: false, periph: false };
      requestedView = null;
    }
  }

  function stateFor(view) {
    if (view === "chat") return "ready";
    if (view === "transfert" && canTransfert) return "ready";
    if (view === "periph" && canNas) return "ready";
    if (pending[view]) return "pending";
    return "locked";
  }

  async function handleClick(view) {
    if (!currentPair) return;
    const state = stateFor(view);
    if (state === "ready") { vueActive.set(view); return; }
    if (state === "locked") {
      pending = { ...pending, [view]: true };
      requestedView = view;
      try { await session_demander_perm(view); toast("En attente", `Demande envoyée à ${currentPair.nom}…`, "info"); }
      catch (e) { pending = { ...pending, [view]: false }; requestedView = null; toast("Erreur", `Demande échouée : ${e}`, "error"); }
      return;
    }
    if (state === "pending") { pending = { ...pending, [view]: false }; requestedView = null; toast("Annulé", "Demande annulée", "info"); }
  }

  function labelFor(view, baseLabel) { return stateFor(view) === "pending" ? `${baseLabel} · attente…` : baseLabel; }
</script>

{#if currentPair}
<div class="pair-pills">
  <button class="status-pill {stateFor('chat')}" class:active={$vueActive === "chat"} on:click={() => handleClick("chat")}>
    <span class="dot"></span><span>{labelFor("chat", "Chat")}</span>
  </button>
  <button class="status-pill {stateFor('transfert')}" class:active={$vueActive === "transfert"} on:click={() => handleClick("transfert")}>
    <span class="dot"></span><span>{labelFor("transfert", "Transfert")}</span>
  </button>
  <button class="status-pill {stateFor('periph')}" class:active={$vueActive === "periph"} on:click={() => handleClick("periph")}>
    <span class="dot"></span><span>{labelFor("periph", "Périphérique")}</span>
  </button>
</div>
{/if}

<style>
.pair-pills { display: flex; gap: 8px; margin-left: 10px; flex-wrap: wrap; }
.status-pill { padding: 5px 12px; border-radius: 8px; font-size: 13px; font-weight: 500; cursor: pointer; display: flex; align-items: center; gap: 8px; font-family: inherit; transition: all 0.15s; white-space: nowrap; border: 1px solid; }
.status-pill .dot { width: 6px; height: 6px; border-radius: 50%; }
.status-pill.ready { background: rgba(102, 187, 106, 0.08); border-color: rgba(102, 187, 106, 0.4); color: var(--success); }
.status-pill.ready .dot { background: var(--success); }
.status-pill.ready:hover { background: rgba(102, 187, 106, 0.15); }
.status-pill.ready.active { background: rgba(102, 187, 106, 0.2); box-shadow: 0 0 12px rgba(102, 187, 106, 0.15); }
.status-pill.locked { background: rgba(239, 83, 80, 0.06); border-color: rgba(239, 83, 80, 0.3); color: var(--error); }
.status-pill.locked .dot { background: var(--error); }
.status-pill.pending { background: rgba(255, 167, 38, 0.1); border-color: var(--warning); color: var(--warning); }
.status-pill.pending .dot { background: var(--warning); }
</style>
