<script>
  import { vueActive } from "../lib/stores.js";

  const features = [
    { icon: "message-square", title: "Chat instantané", desc: "Discutez en temps réel avec vos pairs sans serveur externe." },
    { icon: "zap", title: "Transfert ultra-rapide", desc: "Profitez de la vitesse de votre réseau local." },
    { icon: "folder", title: "Accès Périphérique", desc: "Naviguez dans les dossiers partagés de vos pairs." },
    { icon: "globe", title: "Zéro serveur central", desc: "Aucune donnée ne transite par un tiers." },
    { icon: "shield", title: "Fiabilité absolue", desc: "Chaque fichier est vérifié (BLAKE3) pour arriver intact." },
    { icon: "sliders", title: "Contrôle total", desc: "Vous décidez qui peut voir, lire ou modifier vos dossiers." },
  ];
</script>

{#snippet icon(name, s = 28)}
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
    {:else if name === "zap"}
      <polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/>
    {:else if name === "folder"}
      <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>
    {:else if name === "globe"}
      <circle cx="12" cy="12" r="10"/>
      <line x1="2" y1="12" x2="22" y2="12"/>
      <path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/>
    {:else if name === "shield"}
      <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/>
    {:else if name === "sliders"}
      <line x1="4" y1="21" x2="4" y2="14"/>
      <line x1="4" y1="10" x2="4" y2="3"/>
      <line x1="12" y1="21" x2="12" y2="12"/>
      <line x1="12" y1="8" x2="12" y2="3"/>
      <line x1="20" y1="21" x2="20" y2="16"/>
      <line x1="20" y1="12" x2="20" y2="3"/>
      <line x1="1" y1="14" x2="7" y2="14"/>
      <line x1="9" y1="8" x2="15" y2="8"/>
      <line x1="17" y1="16" x2="23" y2="16"/>
    {:else if name === "rocket"}
      <path d="M4.5 16.5c-1.5 1.26-2 5-2 5s3.74-.5 5-2c.71-.84.7-2.13-.09-2.91a2.18 2.18 0 0 0-2.91-.09z"/>
      <path d="m12 15-3-3a22 22 0 0 1 2-3.95A12.88 12.88 0 0 1 22 2c0 2.72-.78 7.5-6 11a22.35 22.35 0 0 1-4 2z"/>
      <path d="M9 12H4s.55-3.03 2-4c1.62-1.08 5 0 5 0"/>
      <path d="M12 15v5s3.03-.55 4-2c1.08-1.62 0-5 0-5"/>
    {/if}
  </svg>
{/snippet}

<div class="fastshare-hero">
  <div class="hero-logo">⚡</div>
  <h1>Bienvenue sur FastShare</h1>
  <p class="subtitle">
    FastShare est votre solution de partage de fichiers P2P ultra-rapide et sécurisée.
    Connectez-vous directement aux appareils de votre réseau local.
  </p>
  <button class="tutorial-btn" on:click={() => vueActive.set("onboarding")}>
    {@render icon("rocket", 16)}
    <span>Commencer le tutoriel</span>
  </button>
  <div class="features-grid">
    {#each features as f}
      <div class="feature-card">
        <span class="icon">{@render icon(f.icon, 28)}</span>
        <h3>{f.title}</h3>
        <p>{f.desc}</p>
      </div>
    {/each}
  </div>
</div>

<style>
  .fastshare-hero {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    flex: 1;
    padding: 40px 20px;
    text-align: center;
    background: radial-gradient(ellipse at center, rgba(77, 208, 225, 0.05) 0%, var(--bg) 70%);
    overflow-y: auto;
  }
  .hero-logo {
    width: 80px;
    height: 80px;
    border-radius: 20px;
    background: linear-gradient(135deg, var(--accent), var(--accent-dim));
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 40px;
    color: #000;
    margin-bottom: 24px;
    box-shadow: 0 12px 40px rgba(77, 208, 225, 0.3);
  }
  h1 { font-size: 28px; font-weight: 600; margin-bottom: 12px; letter-spacing: -0.5px; }
  .subtitle {
    font-size: 15px;
    color: var(--text-dim);
    max-width: 540px;
    line-height: 1.6;
    margin-bottom: 30px;
  }
  .tutorial-btn {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    background: var(--accent);
    color: #000;
    border: none;
    padding: 12px 28px;
    border-radius: 8px;
    font-size: 15px;
    font-weight: 700;
    cursor: pointer;
    margin-bottom: 40px;
    box-shadow: 0 4px 20px rgba(77, 208, 225, 0.3);
    transition: all 0.2s;
    font-family: inherit;
  }
  .tutorial-btn:hover {
    background: #5fdae9;
    transform: translateY(-2px);
    box-shadow: 0 6px 25px rgba(77, 208, 225, 0.5);
  }
  .features-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 16px;
    max-width: 900px;
    width: 100%;
  }
  .feature-card {
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 14px;
    padding: 22px;
    text-align: left;
    transition: all 0.3s;
    cursor: default;
  }
  .feature-card:hover {
    transform: translateY(-4px);
    border-color: var(--accent);
    box-shadow: 0 12px 30px -10px rgba(77, 208, 225, 0.3);
  }
  .feature-card .icon {
    display: inline-flex;
    align-items: center;
    color: var(--accent);
    margin-bottom: 14px;
  }
  .feature-card h3 { font-size: 14px; font-weight: 600; margin-bottom: 6px; }
  .feature-card p { font-size: 12.5px; color: var(--text-dim); line-height: 1.5; }

  @media (max-width: 1000px) {
    .features-grid {
      grid-template-columns: repeat(2, 1fr);
    }
  }

  @media (max-width: 700px) {
    .fastshare-hero { padding: 30px 16px; }
    .hero-logo { width: 64px; height: 64px; font-size: 32px; margin-bottom: 18px; }
    h1 { font-size: 22px; }
    .subtitle { font-size: 13.5px; margin-bottom: 24px; }
    .tutorial-btn { padding: 10px 22px; font-size: 13.5px; margin-bottom: 30px; }
    .features-grid {
      grid-template-columns: 1fr;
      gap: 12px;
    }
    .feature-card { padding: 18px; }
    .feature-card h3 { font-size: 13.5px; }
    .feature-card p { font-size: 12px; }
  }
</style>
