<script>
  import { vueActive, pairs, pairActif, toast } from "../lib/stores.js";

  const hub = [
    { icon: "message-square", title: "Chat", desc: "Discutez instantanément avec vos pairs.", view: "chat" },
    { icon: "upload", title: "Transfert", desc: "Envoyez des fichiers à grande vitesse.", view: "transfert" },
    { icon: "folder", title: "Périphérique", desc: "Explorez les dossiers distants.", view: "periph" },
  ];

  function openAction(view) {
    const connected = $pairs.find(p => p.etat === "connected");
    if (!connected) {
      const anyPair = $pairs[0];
      if (anyPair) {
        toast("Pair non connecté", `Connecte ${anyPair.nom} d'abord`, "warning");
      } else {
        toast("Aucun pair", "Lance un scan pour découvrir des appareils", "warning");
      }
      return;
    }
    pairActif.set(connected);
    vueActive.set(view);
  }
</script>

{#snippet icon(name, s = 22)}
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
    {#if name === "message-square"}
      <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>
    {:else if name === "upload"}
      <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>
      <polyline points="17 8 12 3 7 8"/>
      <line x1="12" y1="3" x2="12" y2="15"/>
    {:else if name === "folder"}
      <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>
    {:else if name === "lightbulb"}
      <line x1="9" y1="18" x2="15" y2="18"/>
      <line x1="10" y1="22" x2="14" y2="22"/>
      <path d="M15.09 14c.18-.98.65-1.74 1.41-2.5A4.65 4.65 0 0 0 18 8 6 6 0 0 0 6 8c0 1 .23 2.23 1.5 3.5A4.61 4.61 0 0 1 8.91 14"/>
    {:else if name === "refresh"}
      <path d="M21 12a9 9 0 11-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/>
      <path d="M21 3v5h-5"/>
    {/if}
  </svg>
{/snippet}

<div class="disc-v1">
  <div class="welcome-head">
    <h2>Prêt à partager ?</h2>
    <p>Sélectionne un appareil dans la liste à gauche ou choisis une action rapide.</p>
  </div>
  <div class="hub-grid">
    {#each hub as h}
      <button class="hub-card" on:click={() => openAction(h.view)}>
        <div class="icon-wrap">{@render icon(h.icon, 22)}</div>
        <h3>{h.title}</h3>
        <p>{h.desc}</p>
      </button>
    {/each}
  </div>
  {#if $pairs.length === 0}
    <div class="hint-empty">
      <span class="hint-icon">{@render icon("lightbulb", 14)}</span>
      <span>
        Aucun pair détecté. Clique sur
        <span class="hint-icon">{@render icon("refresh", 12)}</span>
        en haut à gauche pour scanner ton réseau.
      </span>
    </div>
  {/if}
</div>

<style>
  .disc-v1 {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 40px;
    overflow-y: auto;
    background: radial-gradient(ellipse at center, rgba(77, 208, 225, 0.03) 0%, var(--bg) 70%);
  }
  .welcome-head { text-align: center; margin-bottom: 40px; }
  .welcome-head h2 { font-size: 24px; font-weight: 600; margin-bottom: 8px; }
  .welcome-head p { font-size: 14px; color: var(--text-dim); }
  .hub-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 20px;
    max-width: 800px;
    width: 100%;
  }
  .hub-card {
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 16px;
    padding: 24px;
    text-align: left;
    cursor: pointer;
    color: var(--text);
    transition: all 0.2s;
    font-family: inherit;
  }
  .hub-card:hover {
    border-color: var(--accent);
    transform: translateY(-4px);
    box-shadow: 0 12px 30px -10px rgba(77, 208, 225, 0.3);
  }
  .icon-wrap {
    width: 44px;
    height: 44px;
    border-radius: 12px;
    background: rgba(77, 208, 225, 0.1);
    color: var(--accent);
    display: flex;
    align-items: center;
    justify-content: center;
    margin-bottom: 16px;
  }
  .hub-card h3 { font-size: 15px; font-weight: 600; margin-bottom: 6px; }
  .hub-card p { font-size: 12px; color: var(--text-dim); line-height: 1.5; }

  .hint-empty {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 32px;
    padding: 12px 20px;
    background: rgba(255, 167, 38, 0.08);
    border: 1px solid rgba(255, 167, 38, 0.2);
    border-radius: 10px;
    font-size: 12.5px;
    color: var(--warning);
    max-width: 500px;
    text-align: center;
    justify-content: center;
    line-height: 1.5;
  }
  .hint-icon {
    display: inline-flex;
    align-items: center;
    vertical-align: middle;
    margin: 0 2px;
  }

  @media (max-width: 900px) {
    .hub-grid {
      grid-template-columns: 1fr;
      gap: 12px;
      max-width: 400px;
    }
    .disc-v1 { padding: 30px 20px; }
    .welcome-head h2 { font-size: 20px; }
  }

  @media (max-width: 550px) {
    .disc-v1 { padding: 24px 12px; }
    .welcome-head { margin-bottom: 24px; }
    .hub-card { padding: 18px; }
    .hub-card h3 { font-size: 14px; }
    .hub-card p { font-size: 11.5px; }
    .icon-wrap { width: 38px; height: 38px; margin-bottom: 12px; }
  }
</style>
