<script>
  import { toast } from "../lib/stores.js";
  import { lancer_benchmark_rafale } from "../lib/api.js";

  let isHolding = false;
  let speed = 0; 
  let displaySpeed = 0; 
  let maxSpeed = 0;
  let timer = null;

  // L'angle va de -120 (0 Mo/s) à +120 (300 Mo/s)
  $: angle = -120 + (Math.min(speed, 300) / 300) * 240;
  
  // L'aiguille de traînée (fantôme) suit le même angle, 
  // mais avec un délai CSS plus long pour créer un effet de sillage.
  $: trailAngle = angle; 

  async function startBurst() {
    if (isHolding) return;
    isHolding = true;
    speed = 0;
    displaySpeed = 0;
    maxSpeed = 0;
    toast("Analyse", "Maintiens pour envoyer des données en rafale...", "info");

    const loop = async () => {
      if (!isHolding) return;
      try {
        // On envoie des paquets de 10 Mo en rafale
        const s = await lancer_benchmark_rafale(10); 
        speed = s;
        displaySpeed = s.toFixed(1);
        if (s > maxSpeed) maxSpeed = s;
      } catch (e) {
        console.error("[SpeedTest] Erreur:", e);
      }
      if (isHolding) {
        timer = setTimeout(loop, 150); // Intervalle entre les rafales
      }
    };
    loop();
  }

  function stopBurst() {
    if (!isHolding) return;
    isHolding = false;
    if (timer) clearTimeout(timer);
    
    // On garde le pic affiché pendant 1,5s puis on remet l'aiguille à 0
    setTimeout(() => {
      speed = 0;
      displaySpeed = 0;
    }, 1500);
    
    toast("Analyse", `Pic de vitesse : ${maxSpeed.toFixed(1)} Mo/s`, "success");
  }
</script>

<div class="speedtest-widget">
  <div class="gauge-container">
    <svg viewBox="0 0 200 120" class="gauge">
      <!-- Définition de l'ombre portée (Corrigée) -->
      <defs>
        <filter id="shadow" x="-50%" y="-50%" width="200%" height="200%">
          <feDropShadow dx="2" dy="5" stdDeviation="3" flood-color="rgba(0,0,0,0.6)"/>
        </filter>
      </defs>

      <!-- Arc de fond -->
      <path d="M 30 100 A 70 70 0 0 1 170 100" fill="none" stroke="var(--bg-elev)" stroke-width="12" stroke-linecap="round" />
      
      <!-- Graduations -->
      {#each Array(6) as _, i}
        <line x1="100" y1="30" x2="100" y2="38" stroke="var(--text-faint)" stroke-width="2" transform="rotate({-120 + i * 48}, 100, 100)" />
      {/each}

      <!-- Aiguille de traînée (Sillage / Motion Blur) -->
      <g 
        style="transform-origin: 100px 100px; transform: rotate({trailAngle}deg); transition: transform 1.5s cubic-bezier(0.2, 0.8, 0.2, 1); opacity: 0.2;"
      >
        <line x1="100" y1="100" x2="100" y2="45" stroke="var(--accent)" stroke-width="5" stroke-linecap="round" />
      </g>

      <!-- Aiguille principale (Rapide et précise) -->
      <g 
        style="transform-origin: 100px 100px; transform: rotate({angle}deg); transition: transform 0.2s cubic-bezier(0.2, 0.8, 0.2, 1);"
      >
        <!-- L'ombre est appliquée directement sur la ligne et le cercle -->
        <line x1="100" y1="100" x2="100" y2="45" stroke="var(--accent)" stroke-width="3" stroke-linecap="round" filter="url(#shadow)" />
        <circle cx="100" cy="100" r="7" fill="var(--accent)" filter="url(#shadow)" />
      </g>

      <!-- Valeur au centre -->
      <text x="100" y="80" text-anchor="middle" font-size="20" font-weight="bold" fill="var(--text)">{displaySpeed}</text>
      <text x="100" y="95" text-anchor="middle" font-size="10" fill="var(--text-faint)">Mo/s</text>
    </svg>
  </div>

  <button 
    class="btn-test {isHolding ? 'active' : ''}" 
    on:mousedown={startBurst} 
    on:mouseup={stopBurst} 
    on:mouseleave={stopBurst}
    on:touchstart={(e) => { e.preventDefault(); startBurst(); }}
    on:touchend={stopBurst}
    on:touchcancel={stopBurst}
    disabled={false}
  >
    {isHolding ? "En cours d'envoi..." : "Maintenir pour accélérer"}
  </button>
  
  {#if maxSpeed > 0}
    <div style="font-size: 12px; color: var(--accent); margin-top: 10px; font-weight: 600;">
      Pic : {maxSpeed.toFixed(1)} Mo/s
    </div>
  {/if}
</div>

<style>
.speedtest-widget {
  display: flex;
  align-items: center;
  gap: 15px;
  background: var(--bg-elev);
  padding: 8px 16px;
  border-radius: 12px;
  border: 1px solid var(--border-strong);
  box-shadow: 0 4px 12px rgba(0,0,0,0.2);
}
.gauge-container {
  width: 80px;
  flex-shrink: 0;
}
.gauge { width: 100%; height: auto; overflow: visible; }
.st-controls {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 6px;
}
.btn-test {
  background: var(--accent);
  color: #000;
  border: none;
  padding: 6px 14px;
  border-radius: 6px;
  font-weight: 600;
  font-size: 11px;
  cursor: pointer;
  font-family: inherit;
  transition: all 0.1s;
}
.btn-test.active { background: #fff; transform: scale(0.96); }
.st-peak { font-size: 11px; color: var(--accent); font-weight: 600; }
</style>