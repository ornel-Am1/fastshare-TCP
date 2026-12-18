<script>
  import { onMount, onDestroy } from "svelte";
  import { get } from "svelte/store";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import {
  vueActive, moi, linkRequest, compteCharge,
  pairs, pairActif, setPairEtat, mergePairs,
  forcerToutAccorde, historique,
} from "./lib/stores.js";
  import { tauri } from "./lib/tauri.js";
  import { initEvents } from "./lib/events.js";

  import Rail from "./lib/Rail.svelte";
  import TopBar from "./lib/TopBar.svelte";
  import Sidebar from "./lib/Sidebar.svelte";
  import Toasts from "./lib/Toasts.svelte";
  import LinkRequestPopup from "./lib/LinkRequestPopup.svelte";
  import ConnectionRequestPopup from "./lib/ConnectionRequestPopup.svelte";

  import Identity from "./views/Identity.svelte";
  import Hero from "./views/Hero.svelte";
  import Onboarding from "./views/Onboarding.svelte";
  import Discovery from "./views/Discovery.svelte";
  import Chat from "./views/Chat.svelte";
  import Transfert from "./views/Transfert.svelte";
  import Periph from "./views/Periph.svelte";
  import History from "./views/History.svelte";
  import Notifications from "./views/Notifications.svelte";
  import SelectionCompte from "./views/SelectionCompte.svelte";
  import Settings from "./views/Settings.svelte";

  let ready = false;
  let sidebarOpen = false;
  let lastVue = $vueActive;

  // FIX-P1-03 : au logout, on force une vue neutre
  $: if (!$compteCharge) vueActive.set("hero");

  $: isIdentity = $vueActive === "identity";
  $: isPeerView = ["chat", "transfert", "periph"].includes($vueActive);

  // Auto-ferme la sidebar quand on change de vue (mode mobile)
  $: if ($vueActive !== lastVue) {
    console.log('[DEBUG] Vue changée vers :', $vueActive);
    if (sidebarOpen) sidebarOpen = false;
    lastVue = $vueActive;
  }

  function toggleSidebar() {
    sidebarOpen = !sidebarOpen;
  }

  onMount(async () => {
    // Diagnostic : vérifier si Tauri est détecté
    const isTauri = typeof window.__TAURI__ !== "undefined";
    console.log(`[FastShare] mode: ${isTauri ? "TAURI ✓" : "MOCK ✗ (backend Rust inactif)"}`);
    // 1. Attendre les fonts (évite FOUT)
    try {
      if (document.fonts && document.fonts.ready) {
        await document.fonts.ready;
      }
    } catch {}

    // 2. Charger le compte si existant
    try {
      const info = await tauri.comptes.info();
      if (info) {
        moi.set({ ...info, port: 8443 });
        vueActive.set("hero");
        compteCharge.set(true);
      }
    } catch {
      // premier lancement
    }

    // 3. Installer les listeners Tauri
    if (typeof window.__TAURI__ !== "undefined") {
      try {
        await initEvents();
      await restaurerEtatDepuisBackend();
      } catch (e) {
        console.error("[events]", e);
      }
    }

    // ⚡ Fermeture propre : envoyer Bye à toutes les sessions
    try {
      const appWindow = getCurrentWindow();
      const unlisten = await appWindow.onCloseRequested(async (event) => {
        event.preventDefault();
        console.log("[app] Fermeture : envoi Bye à toutes les sessions...");
        try {
          await tauri.sessions.fermerToutes();
        } catch (e) {
          console.warn("[app] fermer sessions :", e);
        }
        await appWindow.destroy();
      });
      onDestroy(() => { if (unlisten) unlisten(); });
    } catch (e) {
      console.warn("[app] onCloseRequested non disponible :", e);
    }

    // 4. Attendre 2 frames (layout stable) puis révéler
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        ready = true;
        document.body.classList.add("app-ready");
      });
    });

    // 4. Mock : hook pour simuler popup link en dev
    if (typeof window.__TAURI__ === "undefined") {
      window.__mockLinkRequest = () => {
        linkRequest.set({
          pair_pseudo: "alice",
          adresse: "192.168.1.44:8443",
        });
      };
    }
  });


/**
 * Restaure l'état des sessions, paires, permissions et historique
 * depuis le backend. Appelé au démarrage (après F5 / HMR).
 */
async function restaurerEtatDepuisBackend() {
  try {
    console.log("[app] Restauration de l'état depuis le backend...");

    // 1. Sessions actives → pairs + pairActif + permissions
    const sessionsActives = await tauri.sessions.actives();
    console.log(`[app] ${sessionsActives.length} session(s) active(s)`);

    for (const s of sessionsActives) {
      try {
        const info = await tauri.sessions.info(s.device_id);
        if (!info) continue;

        let pair = get(pairs).find(p => p.id === s.device_id);
        if (!pair) {
          pair = {
            id: s.device_id,
            nom: s.pseudo,
            device_id: s.device_id,
            account_id: s.account_id,
            adresse: "",
            etat: "connected",
            initiale: s.pseudo ? s.pseudo[0].toUpperCase() : "?",
            couleur: ["bob", "charlie", "alice"][get(pairs).length % 3],
          };
          pairs.update(list => [...list, pair]);
        } else {
          setPairEtat(pair.id, "connected");
        }

        forcerToutAccorde(s.device_id);

        if (!get(pairActif)) {
          pairActif.set(pair);
        }

        console.log(`[app] Session restaurée : ${s.pseudo}`);
      } catch (e) {
        console.warn(`[app] Session ${s.device_id} : ${e.message || e}`);
      }
    }

    // 2. Charger l'historique
    try {
      const hist = await tauri.historique.lister();
      if (hist && hist.length > 0) {
        historique.set(hist);
        console.log(`[app] Historique : ${hist.length} entrée(s)`);
      }
    } catch (e) {
      console.warn("[app] Historique non chargé :", e);
    }

    // 3. Lancer un scan initial
    try {
      const pairsScan = await tauri.visibilite.scanner(2);
      if (pairsScan && pairsScan.length > 0) {
        mergePairs(pairsScan);
        console.log(`[app] Scan initial : ${pairsScan.length} pair(s)`);
      }
    } catch (e) {
      console.warn("[app] Scan initial échoué :", e);
    }

    console.log("[app] ✅ État restauré");
  } catch (e) {
    console.error("[app] ❌ Restauration échouée :", e);
  }
}

</script>

{#if !$compteCharge}
  <SelectionCompte />
{:else if isIdentity}
  <Identity />
{:else}
  <div class="app-shell" class:ready>
    <TopBar on:toggleSidebar={toggleSidebar} />

    <div class="app-body">
      <Rail />

      <!-- Overlay pour mobile -->
      {#if sidebarOpen}
        <button class="sidebar-overlay" on:click={() => sidebarOpen = false} aria-label="Fermer le panneau"></button>
      {/if}

      <div class="sidebar-wrapper" class:open={sidebarOpen}>
        <Sidebar />
      </div>

      <main class="main-content">
  {#if $vueActive === "hero"}
    <Hero />
  {:else if $vueActive === "onboarding"}
    <Onboarding />
  {:else if $vueActive === "discovery"}
    <Discovery />
  {:else if $vueActive === "chat"}
    <Chat />
  {:else if $vueActive === "transfert"}
    <Transfert />
  {:else if $vueActive === "periph"}
    <Periph />
  {:else if $vueActive === "history"}
    <History />
  {:else if $vueActive === "notifications"}
    <Notifications />
  {:else if $vueActive === "settings"}
    <Settings />
  {:else}
    <Hero />
  {/if}
</main>
    </div>
  </div>
{/if}

<Toasts />
<LinkRequestPopup />
<ConnectionRequestPopup />

<style>
  .app-shell {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    min-height: 0;
    overflow: hidden;
  }

  .app-body {
    flex: 1;
    display: flex;
    min-height: 0;
    min-width: 0;
    position: relative;
  }

  /* Force les enfants directs (rail, sidebar-wrapper, main) à prendre la hauteur */
  .app-body > :global(*) {
    height: 100%;
    min-height: 0;
  }

  .sidebar-wrapper {
    width: var(--sidebar-w);
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
    overflow: hidden;
    transition: width 0.2s ease;
  }

  /* Force l'enfant à remplir toute la hauteur */
  .sidebar-wrapper > :global(*) {
    flex: 1;
    min-height: 0;
    width: 100%;
    overflow: hidden;
  }

  .main-content {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--bg);
    margin: var(--main-margin);
    border-radius: var(--main-radius);
    overflow: hidden;
    border: 1px solid var(--border);
    transition: margin 0.2s ease, border-radius 0.2s ease;
  }

  .main-content > :global(*) {
    flex: 1;
    min-height: 0;
    min-width: 0;
  }

  .sidebar-overlay {
    display: none;
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.6);
    backdrop-filter: blur(2px);
    z-index: 90;
    border: none;
    padding: 0;
    cursor: default;
  }

  /* ═══════════════ RESPONSIVE : < 700px ═══════════════ */
  @media (max-width: 700px) {
    .sidebar-overlay {
      display: block;
      top: var(--topbar-h);
    }

    .sidebar-wrapper {
      position: fixed;
      left: var(--rail-w);
      top: var(--topbar-h);
      bottom: 0;
      width: calc(100vw - var(--rail-w));
      max-width: 340px;
      z-index: 100;
      transform: translateX(-100%);
      transition: transform 0.25s cubic-bezier(0.16, 1, 0.3, 1);
      box-shadow: 4px 0 20px rgba(0, 0, 0, 0.4);
    }

    .sidebar-wrapper.open {
      transform: translateX(0);
    }

    .main-content {
      margin-left: 0;
    }
  }
</style>
