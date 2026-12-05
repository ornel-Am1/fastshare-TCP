<script>
import { onMount, onDestroy } from "svelte";
import { vueActive, pairActif, toast, transferts, updateActifs, updateTermines, permissionsByPair } from "../lib/stores.js";
import { pick_files, envoyer_fichier, envoyer_path, path_is_dir, ouvrir_dossier, ouvrir_fichier, annuler_transfert, pause_transfert, reprendre_transfert } from "../lib/api.js";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import PairPills from "../lib/PairPills.svelte";

$: pair = $pairActif || { id: "", nom: "?", initiale: "?", couleur: "alice" };
$: hasPermission = pair?.discovery_id
  ? ($permissionsByPair[pair.discovery_id]?.transfert || false)
  : false;

// MULTI-SESSION : On filtre les transferts qui appartiennent à CE pair
$: activeTransfers = $transferts.actifs.filter(t => !t.pair_pseudo || t.pair_pseudo === pair.nom);
$: completedTransfers = $transferts.termines.filter(t => !t.pair_pseudo || t.pair_pseudo === pair.nom);

$: actifs = activeTransfers.length;
$: enAttente = activeTransfers.filter(t => t.envoye === 0).length;
$: debit = activeTransfers.reduce((sum, t) => {
  const sec = (Date.now() - t.startedAt) / 1000;
  return sec > 0.3 && t.envoye > 0 ? sum + (t.envoye / 1048576) / sec : sum;
}, 0);
$: termines = completedTransfers.filter(t => t.ok).length;

function fmtSize(bytes) {
  if (!bytes || bytes <= 0) return "—";
  if (bytes < 1024) return `${bytes} o`;
  if (bytes < 1048576) return `${(bytes / 1024).toFixed(1)} Ko`;
  if (bytes < 1073741824) return `${(bytes / 1048576).toFixed(1)} Mo`;
  return `${(bytes / 1073741824).toFixed(2)} Go`;
}

function pct(t) {
  if (!t.total) return 0;
  return Math.min(100, Math.round((t.envoye / t.total) * 100));
}

function getParentFolder(nom) {
  const parts = nom.split("/");
  return parts.length > 1 ? parts[0] : null;
}

function toggleExpand(t) {
  updateActifs(list => list.map(x => (x.nom === t.nom && x.estDossier && x.pair_pseudo === t.pair_pseudo) ? { ...x, expanded: !x.expanded } : x));
  updateTermines(list => list.map(x => (x.nom === t.nom && x.estDossier && x.pair_pseudo === t.pair_pseudo) ? { ...x, expanded: !x.expanded } : x));
}

function upsertProgress(p) {
  const parent = getParentFolder(p.nom);
  updateActifs(list => {
    if (parent) {
      const folderIdx = list.findIndex(t => t.nom === parent && t.estDossier && t.sens === p.sens && t.pair_pseudo === p.pair_pseudo);
      if (folderIdx >= 0) {
        return list.map((t, i) => {
          if (i !== folderIdx) return t;
          const oldChild = (t.children || []).find(c => c.nom === p.nom);
          const newChild = { ...(oldChild || { nom: p.nom, envoye: 0, total: 0, done: false }), envoye: p.envoye, total: p.total };
          const children = (t.children || []).filter(c => c.nom !== p.nom).concat(newChild);
          const envoye = children.reduce((a, c) => a + (c.envoye || 0), 0);
          const total = children.reduce((a, c) => a + (c.total || 0), 0);
          return { ...t, children, envoye, total };
        });
      }
      return [...list, {
        nom: parent, estDossier: true, sens: p.sens,
        envoye: p.envoye, total: p.total, pair_pseudo: p.pair_pseudo,
        startedAt: Date.now(), expanded: false,
        children: [{ nom: p.nom, envoye: p.envoye, total: p.total, done: false }],
      }];
    }
    const idx = list.findIndex(t => t.nom === p.nom && t.sens === p.sens && t.pair_pseudo === p.pair_pseudo);
    if (idx >= 0) {
      return list.map((t, i) => i === idx ? { ...t, envoye: p.envoye, total: p.total } : t);
    }
    return [...list, {
      nom: p.nom, envoye: p.envoye, total: p.total, sens: p.sens, pair_pseudo: p.pair_pseudo,
      startedAt: Date.now(), estDossier: false,
    }];
  });
}

function onFichierRecu(ev) {
  const p = ev.detail;
  updateActifs(list => list.filter(t => !(t.nom === p.nom && t.sens === "reception" && t.pair_pseudo === p.pair_pseudo)));
  updateTermines(list => [{ nom: p.nom, chemin: p.chemin, sens: "reception", total: p.taille || 0, ok: !!p.hash_ok, at: Date.now(), pair_pseudo: p.pair_pseudo }, ...list]);
}

function onFichierEnvoye(ev) {
  const p = ev.detail;
  const parent = getParentFolder(p.nom);
  if (parent) {
    updateActifs(list => list.map(t => {
      if (!t.estDossier || t.nom !== parent || t.pair_pseudo !== p.pair_pseudo) return t;
      return {
        ...t,
        children: (t.children || []).map(c => c.nom === p.nom ? { ...c, done: true } : c),
      };
    }));
    return;
  }
  const existant = $transferts.actifs.find(t => t.nom === p.nom && t.sens === "envoi" && t.pair_pseudo === p.pair_pseudo);
  if (!existant) return;
  updateActifs(list => list.filter(t => !(t.nom === p.nom && t.sens === "envoi" && t.pair_pseudo === p.pair_pseudo)));
  updateTermines(list => [{ ...existant, at: Date.now(), ok: true }, ...list]);
}

async function pick() {
  if (!hasPermission) {
    toast("Erreur", "Transfert non accordé par le pair", "error");
    return;
  }
  try {
    const files = await pick_files();
    if (!files || files.length === 0) return;
    await sendPaths(files);
  } catch (e) {
    toast("Erreur", `Sélection échouée : ${e}`, "error");
  }
}

function _prog(e) { upsertProgress(e.detail); }
function _recu(e) { onFichierRecu(e); }
function _envoye(e) { onFichierEnvoye(e); }
function _annule(e) { onFichierAnnule(e); }
function _en_pause(e) { onFichierEnPause(e); }
function _repris(e) { onFichierRepris(e); }

onMount(() => {
  window.addEventListener("fs-progression", _prog);
  window.addEventListener("fs-fichier-recu", _recu);
  window.addEventListener("fs-fichier-envoye", _envoye);
  window.addEventListener("fs-fichier-annule", _annule);
  window.addEventListener("fs-fichier-en-pause", _en_pause);
  window.addEventListener("fs-fichier-repris", _repris);
});

onDestroy(() => {
  window.removeEventListener("fs-progression", _prog);
  window.removeEventListener("fs-fichier-recu", _recu);
  window.removeEventListener("fs-fichier-envoye", _envoye);
  window.removeEventListener("fs-fichier-annule", _annule);
  window.removeEventListener("fs-fichier-en-pause", _en_pause);
  window.removeEventListener("fs-fichier-repris", _repris);
});

async function sendPaths(paths) {
  if (!hasPermission) {
    toast("Erreur", "Transfert non accordé par le pair", "error");
    return;
  }
  for (const path of paths) {
    const nom = path.split(/[\\/]/).pop();
    let estDossier = false;
    try { estDossier = await path_is_dir(path); } catch {}
    
    updateActifs(list => [...list, {
      nom, chemin: path, estDossier, envoye: 0, total: 0, sens: "envoi", startedAt: Date.now(), pair_pseudo: pair.nom
    }]);

    try {
      await envoyer_path(path, pair.discovery_id);
    } catch (e) {
      toast("Erreur", `${nom}: ${e}`, "error");
      updateActifs(list => list.filter(t => !(t.nom === nom && t.sens === "envoi" && t.pair_pseudo === pair.nom)));
      updateTermines(list => [{ nom, chemin: path, estDossier, sens: "envoi", total: 0, ok: false, at: Date.now(), erreur: String(e), pair_pseudo: pair.nom }, ...list]);
    }
  }
}

let isDragging = false;
let unlistenDragDrop = null;

onMount(async () => {
  try {
    unlistenDragDrop = await getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === 'over') {
        isDragging = true;
      } else if (event.payload.type === 'drop') {
        isDragging = false;
        const paths = event.payload.paths || [];
        if (paths.length > 0) {
          sendPaths(paths);
        }
      } else if (event.payload.type === 'leave') {
        isDragging = false;
      }
    });
  } catch (e) {
    console.warn("[drag-drop] non disponible:", e);
  }
});

onDestroy(() => {
  if (unlistenDragDrop) unlistenDragDrop();
});

function retirerTransfert(t, termine) {
  if (termine) {
    updateTermines(list => list.filter(x => x.at !== t.at));
  } else {
    updateActifs(list => list.filter(x => !(x.nom === t.nom && x.sens === t.sens && x.pair_pseudo === t.pair_pseudo)));
  }
}

async function ouvrirDossierTauri(chemin) {
  try { await ouvrir_dossier(chemin); }
  catch (e) { toast("Erreur", `Ouvrir dossier : ${e}`, "error"); }
}

async function ouvrirFichierTauri(chemin) {
  try { await ouvrir_fichier(chemin); }
  catch (e) { toast("Erreur", `Ouvrir fichier : ${e}`, "error"); }
}

async function retryTransfert(t) {
  if (!t.chemin) {
    toast("Erreur", "Chemin source inconnu", "error");
    return;
  }
  updateTermines(list => list.filter(x => x.at !== t.at));
  updateActifs(list => [...list, {
    nom: t.nom, chemin: t.chemin, estDossier: t.estDossier,
    envoye: 0, total: 0, sens: "envoi", startedAt: Date.now(), pair_pseudo: t.pair_pseudo
  }]);
  try {
    await envoyer_path(t.chemin, pair.discovery_id);
  } catch (e) {
    toast("Erreur", `${t.nom}: ${e}`, "error");
    updateActifs(list => list.filter(x => !(x.nom === t.nom && x.sens === "envoi" && x.pair_pseudo === t.pair_pseudo)));
    updateTermines(list => [{ ...t, ok: false, erreur: String(e), at: Date.now() }, ...list]);
  }
}

function onFichierAnnule(ev) {
  const p = ev.detail;
  const existant = $transferts.actifs.find(t => t.nom === p.nom && t.pair_pseudo === p.pair_pseudo);
  if (!existant) return;
  updateActifs(list => list.filter(t => !(t.nom === p.nom && t.pair_pseudo === p.pair_pseudo)));
  updateTermines(list => [{ ...existant, ok: false, annule: true, at: Date.now() }, ...list]);
}

async function annulerTransfert(t) {
  if (!confirm(`Annuler le transfert de "${t.nom}" ?`)) return;
  try {
    await annuler_transfert(t.nom, pair.discovery_id);
  } catch (e) {
    toast("Erreur", `Annulation échouée : ${e}`, "error");
  }
}

function onFichierEnPause(ev) {
  const p = ev.detail;
  updateActifs(list => list.map(t => (t.nom === p.nom && t.pair_pseudo === p.pair_pseudo) ? { ...t, enPause: true } : t));
}

function onFichierRepris(ev) {
  const p = ev.detail;
  updateActifs(list => list.map(t => (t.nom === p.nom && t.pair_pseudo === p.pair_pseudo) ? { ...t, enPause: false } : t));
}

async function togglePause(t) {
  const nouveauEtat = !t.enPause;
  updateActifs(list => list.map(x => (x.nom === t.nom && x.pair_pseudo === t.pair_pseudo) ? { ...x, enPause: nouveauEtat } : x));
  try {
    if (nouveauEtat) {
      await pause_transfert(t.nom, pair.discovery_id);
    } else {
      await reprendre_transfert(t.nom, pair.discovery_id);
    }
  } catch (e) {
    updateActifs(list => list.map(x => (x.nom === t.nom && x.pair_pseudo === t.pair_pseudo) ? { ...x, enPause: !nouveauEtat } : x));
    toast("Erreur", `Pause/Reprise échouée : ${e}`, "error");
  }
}
</script>

{#snippet icon(name, s = 16)}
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
  {#if name === "arrow-left"}
    <line x1="19" y1="12" x2="5" y2="12"/>
    <polyline points="12 19 5 12 12 5"/>
  {:else if name === "upload"}
    <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>
    <polyline points="17 8 12 3 7 8"/>
    <line x1="12" y1="3" x2="12" y2="15"/>
  {:else if name === "folder"}
    <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>
  {:else if name === "inbox"}
    <polyline points="22 12 16 12 14 15 10 15 8 12 2 12"/>
    <path d="M5.45 5.11L2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/>
  {/if}
</svg>
{/snippet}

<div class="page-shell">
  <div class="page-header">
    <button class="back-btn" on:click={() => vueActive.set("discovery")} aria-label="Retour">
      {@render icon("arrow-left", 16)}
    </button>
    <div class="peer-identity">
      <div class="avatar {pair.couleur}">{pair.initiale}</div>
      <span class="name">{pair.nom}</span>
    </div>
    <PairPills />
    <button class="disconnect-btn" on:click={() => vueActive.set("discovery")}>Déconnecter</button>
  </div>

  <div class="transfert-page-body">
    <div class="transfert-stats">
      <div class="stat-card accent">
        <div class="label">Actifs</div>
        <div class="value accent">{actifs}</div>
        <div class="sub">—</div>
      </div>
      <div class="stat-card success">
        <div class="label">Débit</div>
        <div class="value success">{debit.toFixed(1)}</div>
        <div class="sub">Mo/s</div>
      </div>
      <div class="stat-card warning">
        <div class="label">En attente</div>
        <div class="value warning">{enAttente}</div>
        <div class="sub">—</div>
      </div>
      <div class="stat-card">
        <div class="label">Terminés (24h)</div>
        <div class="value">{termines}</div>
        <div class="sub">—</div>
      </div>
    </div>

    <div
      class="transfert-dropzone"
      class:dragging={isDragging}
      on:click={pick}
      on:keydown={(e) => e.key === "Enter" && pick()}
      role="button"
      tabindex="0"
    >
      <span class="dz-icon">{@render icon("upload", 36)}</span>
      <div class="dz-title">Glissez-déposez vos fichiers ou dossiers</div>
      <div class="dz-sub">Les fichiers et dossiers seront envoyés vers {pair.nom}</div>
      <button class="dz-btn" on:click|stopPropagation={pick}>
        {@render icon("folder", 14)}
        <span>Parcourir les fichiers…</span>
      </button>
    </div>

    {#if activeTransfers.length > 0}
<div style="margin-bottom: 22px;">
<div style="font-size: 11px; text-transform: uppercase; letter-spacing: 0.5px; color: var(--text-faint); font-weight: 600; margin-bottom: 10px;">En cours</div>
<div style="display: flex; flex-direction: column; gap: 8px;">
{#each activeTransfers as t}
<div style="display: flex; flex-direction: column; background: var(--bg-panel); border: 1px solid var(--border); border-radius: 10px; overflow: hidden;">
  <div style="display: flex; gap: 10px; padding: 12px 14px; align-items: flex-start;">
    {#if t.estDossier}
      <button
        on:click|stopPropagation={() => toggleExpand(t)}
        title={t.expanded ? "Réduire" : "Voir les fichiers"}
        style="background: transparent; border: none; color: var(--text-faint); cursor: pointer; padding: 0; width: 18px; height: 18px; display: flex; align-items: center; justify-content: center; flex-shrink: 0; margin-top: 3px; transition: transform 0.2s;"
        style:transform={t.expanded ? 'rotate(90deg)' : 'rotate(0)'}
      >
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" width="14" height="14"><polyline points="9 18 15 12 9 6"/></svg>
      </button>
    {:else}
      <div style="width: 18px; flex-shrink: 0;"></div>
    {/if}
    <div style="flex-shrink: 0; margin-top: 2px; color: {t.sens === 'envoi' ? 'var(--accent)' : 'var(--magenta)'};">
      {#if t.estDossier}
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" width="20" height="20"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>
      {:else}
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" width="20" height="20"><path d="M13 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"/><polyline points="13 2 13 9 20 9"/></svg>
      {/if}
    </div>
    <div style="flex: 1; min-width: 0;">
      <div style="display: flex; justify-content: space-between; align-items: center; gap: 10px; margin-bottom: 6px;">
        <span style="font-size: 13px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: 1; min-width: 0;">{t.nom}</span>
        <span style="font-size: 11px; font-family: 'SF Mono', Monaco, monospace; color: var(--accent); font-weight: 600; flex-shrink: 0;">{pct(t)}%</span>
      </div>
      <div style="height: 4px; background: var(--bg-elev); border-radius: 2px; overflow: hidden; margin-bottom: 6px;">
        <div style="height: 100%; background: var(--accent); width: {pct(t)}%; transition: none; /* Désactivé pour économiser le CPU */ border-radius: 2px;"></div>
      </div>
      <div style="display: flex; justify-content: space-between; align-items: center; font-size: 11px; color: var(--text-faint); font-family: 'SF Mono', Monaco, monospace; gap: 8px;">
        <span style="flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">
          {#if t.enPause}⏸ {/if}{t.sens === "envoi" ? "Envoi" : "Réception"} · {fmtSize(t.envoye)} / {t.total ? fmtSize(t.total) : "?"}
          {#if t.estDossier && t.children}· {t.children.filter(c => c.done).length}/{t.children.length} fichiers{/if}
        </span>
        {#if t.sens === "envoi"}
        <button
          on:click|stopPropagation={() => togglePause(t)}
          title={t.enPause ? "Reprendre" : "Mettre en pause"}
          style="background: transparent; border: 1px solid rgba(77,208,225,0.3); color: var(--accent); cursor: pointer; padding: 2px 8px; border-radius: 4px; font-size: 10px; font-family: inherit; flex-shrink: 0;"
        >{t.enPause ? "▶" : "⏸"}</button>
        {/if}
        <button
          on:click|stopPropagation={() => annulerTransfert(t)}
          title="Annuler le transfert"
          style="background: transparent; border: 1px solid rgba(255,167,38,0.3); color: var(--warning); cursor: pointer; padding: 2px 8px; border-radius: 4px; font-size: 10px; font-family: inherit; flex-shrink: 0;"
        >✕ Annuler</button>
        <button
          on:click|stopPropagation={() => retirerTransfert(t, false)}
          title="Retirer de la liste"
          style="background: transparent; border: 1px solid rgba(239,83,80,0.3); color: var(--error); cursor: pointer; padding: 2px 8px; border-radius: 4px; font-size: 10px; font-family: inherit; flex-shrink: 0;"
        >🗑 Retirer</button>
      </div>
    </div>
  </div>
  {#if t.estDossier && t.expanded && t.children && t.children.length > 0}
  <div style="border-top: 1px solid var(--border); padding: 8px 14px 8px 48px; background: rgba(0,0,0,0.18);">
    {#each t.children as c}
    <div style="display: flex; align-items: center; gap: 10px; padding: 4px 0; font-size: 11.5px; color: var(--text-dim);">
      <span style="flex-shrink: 0; font-size: 10px; color: {c.done ? 'var(--success)' : 'var(--text-faint)'};">{c.done ? "✓" : "·"}</span>
      <span style="flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">{c.nom.split("/").pop()}</span>
      <span style="font-family: 'SF Mono', Monaco, monospace; color: var(--text-faint); flex-shrink: 0;">{fmtSize(c.envoye)} / {c.total ? fmtSize(c.total) : "?"}</span>
    </div>
    {/each}
  </div>
  {/if}
</div>
{/each}
</div>
</div>
{/if}

{#if completedTransfers.length > 0}
<div style="margin-bottom: 22px;">
<div style="font-size: 11px; text-transform: uppercase; letter-spacing: 0.5px; color: var(--text-faint); font-weight: 600; margin-bottom: 10px;">Terminés</div>
<div style="display: flex; flex-direction: column; gap: 8px;">
{#each completedTransfers.slice(0, 10) as t}
<div style="display: flex; flex-direction: column; background: var(--bg-panel); border: 1px solid var(--border); border-radius: 10px; overflow: hidden; opacity: 0.92;">
  <div style="display: flex; gap: 10px; padding: 12px 14px; align-items: flex-start;">
    {#if t.estDossier}
      <button
        on:click|stopPropagation={() => toggleExpand(t)}
        title={t.expanded ? "Réduire" : "Voir les fichiers"}
        style="background: transparent; border: none; color: var(--text-faint); cursor: pointer; padding: 0; width: 18px; height: 18px; display: flex; align-items: center; justify-content: center; flex-shrink: 0; margin-top: 3px; transition: transform 0.2s;"
        style:transform={t.expanded ? 'rotate(90deg)' : 'rotate(0)'}
      >
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" width="14" height="14"><polyline points="9 18 15 12 9 6"/></svg>
      </button>
    {:else}
      <div style="width: 18px; flex-shrink: 0;"></div>
    {/if}
    <div style="flex-shrink: 0; margin-top: 2px; color: {t.ok ? 'var(--success)' : 'var(--error)'};">
      {#if t.ok && t.estDossier}
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" width="20" height="20"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/><polyline points="9 14 11 16 15 12"/></svg>
      {:else if t.ok}
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" width="20" height="20"><path d="M13 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"/><polyline points="13 2 13 9 20 9"/><polyline points="9 15 11 17 15 13"/></svg>
      {:else}
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" width="20" height="20"><circle cx="12" cy="12" r="10"/><line x1="15" y1="9" x2="9" y2="15"/><line x1="9" y1="9" x2="15" y2="15"/></svg>
      {/if}
    </div>
    <div style="flex: 1; min-width: 0;">
      <div style="display: flex; justify-content: space-between; align-items: center; gap: 10px; margin-bottom: 6px;">
        <span style="font-size: 13px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: 1; min-width: 0;">{t.nom}</span>
        <span style="font-size: 11px; color: var(--text-faint); font-family: 'SF Mono', Monaco, monospace; flex-shrink: 0;">{new Date(t.at).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" })}</span>
      </div>
      <div style="display: flex; justify-content: space-between; align-items: center; font-size: 11px; color: var(--text-faint); font-family: 'SF Mono', Monaco, monospace; gap: 8px;">
        <span style="flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">
          {t.sens === "envoi" ? "Envoyé" : "Reçu"}{#if t.total} · {fmtSize(t.total)}{/if}
          {#if t.estDossier && t.children}· {t.children.length} fichiers{/if}
        </span>
        <div style="display: flex; gap: 4px; flex-shrink: 0;">
          {#if t.chemin && !t.estDossier && t.ok}
            <button on:click|stopPropagation={() => ouvrirFichierTauri(t.chemin)} title="Ouvrir le fichier"
              style="background: transparent; border: 1px solid rgba(77,208,225,0.3); color: var(--accent); cursor: pointer; padding: 2px 8px; border-radius: 4px; font-size: 10px; font-family: inherit;">📄</button>
          {/if}
          {#if t.chemin && t.ok}
            <button on:click|stopPropagation={() => ouvrirDossierTauri(t.chemin)} title="Ouvrir le dossier"
              style="background: transparent; border: 1px solid rgba(77,208,225,0.3); color: var(--accent); cursor: pointer; padding: 2px 8px; border-radius: 4px; font-size: 10px; font-family: inherit;">📁</button>
          {/if}
          {#if !t.ok && t.chemin && t.sens === "envoi"}
            <button on:click|stopPropagation={() => retryTransfert(t)} title="Réessayer"
              style="background: transparent; border: 1px solid rgba(255,167,38,0.3); color: var(--warning); cursor: pointer; padding: 2px 8px; border-radius: 4px; font-size: 10px; font-family: inherit;">↻</button>
          {/if}
          <button
            on:click|stopPropagation={() => retirerTransfert(t, true)}
            title="Retirer de la liste"
            style="background: transparent; border: 1px solid rgba(239,83,80,0.3); color: var(--error); cursor: pointer; padding: 2px 8px; border-radius: 4px; font-size: 10px; font-family: inherit;"
          >🗑 Retirer</button>
        </div>
      </div>
    </div>
  </div>
  {#if t.estDossier && t.expanded && t.children && t.children.length > 0}
  <div style="border-top: 1px solid var(--border); padding: 8px 14px 8px 48px; background: rgba(0,0,0,0.18);">
    {#each t.children as c}
    <div style="display: flex; align-items: center; gap: 10px; padding: 4px 0; font-size: 11.5px; color: var(--text-dim);">
      <span style="flex-shrink: 0; font-size: 10px; color: var(--success);">✓</span>
      <span style="flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">{c.nom.split("/").pop()}</span>
      <span style="font-family: 'SF Mono', Monaco, monospace; color: var(--text-faint); flex-shrink: 0;">{c.total ? fmtSize(c.total) : ""}</span>
    </div>
    {/each}
  </div>
  {/if}
</div>
{/each}
</div>
</div>
{/if}

{#if activeTransfers.length === 0 && completedTransfers.length === 0}
<div class="empty-state">
<div class="es-icon">{@render icon("inbox", 48)}</div>
<div class="es-title">Aucun transfert en cours</div>
<div class="es-desc">Glisse un fichier ci-dessus pour commencer.</div>
</div>
{/if}
  </div>
</div>

<style>
.page-shell { display: flex; flex-direction: column; flex: 1; min-height: 0; }
.page-header {
  padding: 12px 18px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
  display: flex;
  align-items: center;
  gap: 16px;
  flex-wrap: wrap;
}
.back-btn {
  width: 32px;
  height: 32px;
  border-radius: 7px;
  background: transparent;
  border: none;
  color: var(--text-dim);
  cursor: pointer;
  display: flex;
  align-items: center;
  justify-content: center;
  transition: all 0.15s;
}
.back-btn:hover { background: var(--bg-hover); color: var(--text); }

.peer-identity { display: flex; align-items: center; gap: 12px; }
.avatar {
  width: 36px;
  height: 36px;
  border-radius: 50%;
  display: flex;
  align-items: center;
  justify-content: center;
  font-weight: 600;
  font-size: 14px;
}
.avatar.bob { background: #5e35b1; color: #ce93d8; }
.avatar.charlie { background: #00695c; color: #80cbc4; }
.avatar.alice { background: #2b7a85; color: var(--accent); }

.disconnect-btn {
  margin-left: auto;
  padding: 7px 12px;
  background: rgba(239, 83, 80, 0.08);
  border: 1px solid rgba(239, 83, 80, 0.28);
  color: var(--error);
  border-radius: 7px;
  cursor: pointer;
  font-size: 12px;
  font-family: inherit;
  transition: all 0.15s;
}
.disconnect-btn:hover {
  background: rgba(239, 83, 80, 0.18);
  border-color: var(--error);
}

.transfert-page-body { flex: 1; overflow-y: auto; padding: 24px 32px; min-height: 0; }

.transfert-stats {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  gap: 12px;
  margin-bottom: 22px;
}
.stat-card {
  background: var(--bg-panel);
  border: 1px solid var(--border);
  border-radius: 12px;
  padding: 16px;
}
.stat-card .label {
  font-size: 10px;
  color: var(--text-faint);
  text-transform: uppercase;
  letter-spacing: 0.5px;
  font-weight: 600;
  margin-bottom: 6px;
}
.stat-card .value {
  font-size: 22px;
  font-weight: 600;
  font-family: "SF Mono", Monaco, monospace;
}
.stat-card .value.accent { color: var(--accent); }
.stat-card .value.success { color: var(--success); }
.stat-card .value.warning { color: var(--warning); }
.stat-card .sub {
  font-size: 11px;
  color: var(--text-faint);
  margin-top: 6px;
}

.transfert-dropzone {
  border: 2px dashed var(--border-strong);
  border-radius: 14px;
  padding: 32px 24px;
  text-align: center;
  color: var(--text-dim);
  cursor: pointer;
  background: var(--bg-panel);
  transition: all 0.2s;
  margin-bottom: 22px;
}
.transfert-dropzone:hover {
  border-color: var(--accent-dim);
  background: rgba(77, 208, 225, 0.04);
  color: var(--text);
}
.transfert-dropzone.dragging {
    border-color: var(--accent);
    background: rgba(77, 208, 225, 0.1);
    color: var(--accent);
}

.dz-icon {
  color: var(--text-dim);
  opacity: 0.5;
  margin-bottom: 12px;
  display: flex;
  justify-content: center;
}
.dz-title { font-size: 14px; font-weight: 600; color: var(--text); margin-bottom: 4px; }
.dz-sub { font-size: 12px; color: var(--text-faint); }
.dz-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  margin-top: 14px;
  background: var(--bg-elev);
  border: 1px solid var(--border-strong);
  color: var(--text);
  padding: 8px 16px;
  border-radius: 7px;
  cursor: pointer;
  font-size: 12px;
  font-family: inherit;
  transition: all 0.15s;
}
.dz-btn:hover {
  background: var(--bg-hover);
  border-color: var(--accent-dim);
  color: var(--accent);
}

.empty-state {
  text-align: center;
  padding: 40px;
  color: var(--text-faint);
}
.es-icon {
  color: var(--text-faint);
  opacity: 0.25;
  margin-bottom: 14px;
  display: flex;
  justify-content: center;
}
.es-title { font-size: 14px; font-weight: 600; color: var(--text-dim); margin-bottom: 6px; }
.es-desc { font-size: 12px; }

@media (max-width: 1000px) {
  .transfert-stats {
    grid-template-columns: repeat(2, 1fr);
  }
}

@media (max-width: 800px) {
  .transfert-page-body { padding: 16px 18px; }
  .page-header { padding: 10px 14px; gap: 10px; }
  .stat-card { padding: 12px; }
  .stat-card .value { font-size: 18px; }
  .stat-card .label { font-size: 9.5px; }
  .stat-card .sub { font-size: 10px; }
  .transfert-dropzone { padding: 24px 16px; }
  .dz-title { font-size: 13px; }
  .dz-sub { font-size: 11.5px; }
}

@media (max-width: 550px) {
  .page-header {
    padding: 8px 10px;
    gap: 8px;
    flex-wrap: wrap;
  }
  .avatar { width: 30px; height: 30px; font-size: 12px; }
  .peer-identity .name { font-size: 13px; }
  .disconnect-btn { padding: 5px 9px; font-size: 11px; }
  .transfert-page-body { padding: 12px; }
  .transfert-stats {
    grid-template-columns: 1fr 1fr;
    gap: 8px;
    margin-bottom: 14px;
  }
  .stat-card { padding: 10px; }
  .stat-card .value { font-size: 16px; }
  .transfert-dropzone {
    padding: 20px 12px;
    border-radius: 10px;
    margin-bottom: 14px;
  }
  .dz-title { font-size: 12.5px; }
  .dz-sub { font-size: 11px; }
  .dz-btn { padding: 7px 12px; font-size: 11px; margin-top: 10px; }
}
</style>
