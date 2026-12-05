<script>
  import { pairs, pairActif } from "./stores.js";

  const isTauri = typeof window.__TAURI__ !== "undefined";
</script>

<div class="debug">
  <div class="line">
    <span class="k">mode</span>
    <span class:ok={isTauri} class:ko={!isTauri}>
      {isTauri ? "TAURI ✓" : "MOCK ✗"}
    </span>
  </div>
  {#each $pairs as p}
    <div class="line">
      <span class="k">{p.nom}</span>
      <span class="v">{p.etat}</span>
    </div>
  {/each}
  <div class="line">
    <span class="k">actif</span>
    <span class="v">{$pairActif?.nom || "—"}</span>
  </div>
  <div class="line">
    <span class="k">perms</span>
    <span class="v">
      transfert:?
      nas:?
    </span>
  </div>
</div>

<style>
  .debug {
    position: fixed;
    bottom: 8px;
    left: 8px;
    background: rgba(0, 0, 0, 0.85);
    border: 1px solid #333;
    border-radius: 6px;
    padding: 6px 10px;
    font-family: "SF Mono", Monaco, monospace;
    font-size: 10px;
    z-index: 99999;
    pointer-events: none;
    line-height: 1.6;
  }
  .line { display: flex; gap: 8px; }
  .k { color: #888; min-width: 50px; }
  .v { color: #e8e8e8; }
  .ok { color: #66bb6a; font-weight: 700; }
  .ko { color: #ef5350; font-weight: 700; }
</style>
