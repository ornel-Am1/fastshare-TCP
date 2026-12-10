<script>
  import { vueActive, onboardingSlide } from "../lib/stores.js";

  const slides = [
    { icon: "wifi", title: "1. Connectez-vous au même réseau", text: "Pour que FastShare fonctionne, vos appareils doivent être connectés au <strong>même réseau Wi-Fi ou local</strong>. Une fois connectés, ils s'identifieront automatiquement." },
    { icon: "users", title: "2. Donnez votre accord", text: "La sécurité est notre priorité. Avant de pouvoir échanger, vous et votre pair devez <strong>accepter mutuellement la connexion</strong> en cliquant sur le bouton « Connexion » dans la liste des appareils." },
    { icon: "zap", title: "3. Profitez des fonctionnalités", text: "Une fois connectés, débloquez instantanément les trois outils principaux." },
    { icon: "globe", title: "4. Zéro serveur central", text: "FastShare est un vrai P2P : <strong>aucune donnée ne transite par un serveur tiers</strong>. Vos messages, vos fichiers et vos identités restent sur vos appareils." },
    { icon: "rocket", title: "Tout est prêt !", text: "Cliquez sur « Découverte » dans le menu de gauche pour voir les appareils à proximité et commencer à partager." },
  ];

  function prev() { if ($onboardingSlide > 0) onboardingSlide.update(n => n - 1); }
  function next() {
    if ($onboardingSlide < slides.length - 1) onboardingSlide.update(n => n + 1);
    else vueActive.set("discovery");
  }
</script>

{#snippet icon(name, s = 64)}
  <svg
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="1.5"
    stroke-linecap="round"
    stroke-linejoin="round"
    width={s}
    height={s}
    aria-hidden="true"
  >
    {#if name === "wifi"}
      <path d="M5 12.55a11 11 0 0 1 14.08 0"/>
      <path d="M1.42 9a16 16 0 0 1 21.16 0"/>
      <path d="M8.53 16.11a6 6 0 0 1 6.95 0"/>
      <line x1="12" y1="20" x2="12.01" y2="20"/>
    {:else if name === "users"}
      <path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/>
      <circle cx="9" cy="7" r="4"/>
      <path d="M23 21v-2a4 4 0 0 0-3-3.87"/>
      <path d="M16 3.13a4 4 0 0 1 0 7.75"/>
    {:else if name === "zap"}
      <polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/>
    {:else if name === "globe"}
      <circle cx="12" cy="12" r="10"/>
      <line x1="2" y1="12" x2="22" y2="12"/>
      <path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/>
    {:else if name === "rocket"}
      <path d="M4.5 16.5c-1.5 1.26-2 5-2 5s3.74-.5 5-2c.71-.84.7-2.13-.09-2.91a2.18 2.18 0 0 0-2.91-.09z"/>
      <path d="m12 15-3-3a22 22 0 0 1 2-3.95A12.88 12.88 0 0 1 22 2c0 2.72-.78 7.5-6 11a22.35 22.35 0 0 1-4 2z"/>
      <path d="M9 12H4s.55-3.03 2-4c1.62-1.08 5 0 5 0"/>
      <path d="M12 15v5s3.03-.55 4-2c1.08-1.62 0-5 0-5"/>
    {:else if name === "arrow-left"}
      <line x1="19" y1="12" x2="5" y2="12"/>
      <polyline points="12 19 5 12 12 5"/>
    {:else if name === "arrow-right"}
      <line x1="5" y1="12" x2="19" y2="12"/>
      <polyline points="12 5 19 12 12 19"/>
    {:else if name === "check"}
      <polyline points="20 6 9 17 4 12"/>
    {/if}
  </svg>
{/snippet}

<div class="onboarding-wrapper">
  <div class="onboarding-progress">
    {#each slides as _, i}
      <div class="progress-dot" class:active={i === $onboardingSlide}></div>
    {/each}
  </div>

  <button class="nav-btn-floating prev" on:click={prev} disabled={$onboardingSlide === 0} aria-label="Précédent">
    {@render icon("arrow-left", 24)}
  </button>
  <button class="nav-btn-floating next" on:click={next} aria-label={$onboardingSlide === slides.length - 1 ? "Terminer" : "Suivant"}>
    {@render icon($onboardingSlide === slides.length - 1 ? "check" : "arrow-right", 24)}
  </button>

  <div class="slides-container">
    {#each slides as s, i}
      <div class="slide" class:active={i === $onboardingSlide}>
        <div class="slide-icon">{@render icon(s.icon, 64)}</div>
        <h2>{s.title}</h2>
        <p>{@html s.text}</p>
      </div>
    {/each}
  </div>
</div>

<style>
  .onboarding-wrapper {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 40px 80px;
    background: radial-gradient(ellipse at center, rgba(77, 208, 225, 0.05) 0%, var(--bg) 70%);
    position: relative;
  }
  .onboarding-progress {
    position: absolute;
    top: 30px;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    gap: 10px;
  }
  .progress-dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--border-strong);
    transition: all 0.3s;
  }
  .progress-dot.active {
    background: var(--accent);
    box-shadow: 0 0 10px rgba(77, 208, 225, 0.6);
    transform: scale(1.2);
  }
  .slides-container {
    width: 100%;
    max-width: 700px;
    height: 420px;
    position: relative;
  }
  .slide {
    position: absolute;
    width: 100%;
    height: 100%;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 24px;
    padding: 40px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.4s ease;
  }
  .slide.active { opacity: 1; pointer-events: auto; }
  .slide-icon {
    color: var(--accent);
    margin-bottom: 24px;
    display: flex;
    justify-content: center;
  }
  .slide h2 { font-size: 26px; font-weight: 700; margin-bottom: 12px; }
  .slide p { font-size: 15px; color: var(--text-dim); line-height: 1.6; max-width: 500px; }

  .nav-btn-floating {
    position: absolute;
    top: 50%;
    transform: translateY(-50%);
    width: 50px;
    height: 50px;
    border-radius: 50%;
    background: var(--bg-panel);
    border: 1px solid var(--border-strong);
    color: var(--text-dim);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 10;
    transition: all 0.2s;
  }
  .nav-btn-floating:hover:not(:disabled) {
    background: var(--accent);
    color: #000;
    border-color: var(--accent);
  }
  .nav-btn-floating:disabled { opacity: 0.2; cursor: not-allowed; }
  .nav-btn-floating.prev { left: 20px; }
  .nav-btn-floating.next { right: 20px; }

  @media (max-width: 800px) {
    .onboarding-wrapper { padding: 30px 20px; }
    .slides-container {
      height: auto;
      min-height: 380px;
      max-width: 100%;
    }
    .slide { padding: 30px 24px; }
    .slide h2 { font-size: 22px; }
    .slide p { font-size: 14px; }
    .nav-btn-floating { width: 42px; height: 42px; }
    .nav-btn-floating.prev { left: 8px; }
    .nav-btn-floating.next { right: 8px; }
  }

  @media (max-width: 550px) {
    .onboarding-wrapper { padding: 20px 12px; }
    .slide { padding: 24px 18px; border-radius: 18px; }
    .slide-icon { margin-bottom: 16px; height: 60px; }
    .slide h2 { font-size: 18px; margin-bottom: 8px; }
    .slide p { font-size: 12.5px; margin-bottom: 20px; }
    .nav-btn-floating { width: 36px; height: 36px; }
  }
</style>
