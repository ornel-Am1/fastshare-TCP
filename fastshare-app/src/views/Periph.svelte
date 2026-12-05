<script>
import { onMount, onDestroy } from "svelte";
import {vueActive, pairActif, toast,  permissionsByPair, pairs} from "../lib/stores.js";
import { ls_distant, get_fichier, get_dossier, fs_op, dossier_reception, envoyer_fichier_vers, envoyer_dossier_vers, pick_files, pick_folder } from "../lib/api.js";
import PairPills from "../lib/PairPills.svelte";

let chemin = "/";
let entrees = [];
let loading = false;
let errorMsg = "";
let resolveAttente = null;
let timeoutId = null;
let resolveFsOp = null;
let fsOpTimeout = null;
let dernierNasState = null;
let aCharge = false;
let operationEnCours = null;
let operationTimer = null;

$: pair = $pairActif ? ($pairs.find(p => p.discovery_id === $pairActif.discovery_id || p.nom === $pairActif.nom) || $pairActif) : { id: "", nom: "?", initiale: "?", couleur: "alice" };
$: hasNas = pair?.discovery_id
  ? ($permissionsByPair[pair.discovery_id]?.nas || false)
  : false;
$: crumbs = (() => {
  const parts = chemin.split("/").filter(Boolean);
  const list = [{ label: "/", path: "/" }];
  let acc = "";
  for (const p of parts) {
    acc += "/" + p;
    list.push({ label: p, path: acc });
  }
  return list;
})();

$: if (hasNas !== dernierNasState) {
  dernierNasState = hasNas;
  if (hasNas && !loading && !aCharge) {
    aCharge = true;
    load();
  }
}

function cheminComplet(nom) {
  if (chemin === "/" || chemin === "") return "/" + nom;
  return chemin.replace(/\/$/, "") + "/" + nom;
}

function onListeRecue(ev) {
  const p = ev.detail;
  if (p.chemin && p.chemin !== chemin) return;
  if (p.erreur) {
    errorMsg = p.erreur;
    entrees = [];
  } else {
    entrees = (p.entrees || []).filter(e => e.nom !== "." && e.nom !== "..");
    errorMsg = "";
  }
  loading = false;
  if (timeoutId) { clearTimeout(timeoutId); timeoutId = null; }
  if (resolveAttente) { resolveAttente(); resolveAttente = null; }
}

function onFsOpReponse(ev) {
  const p = ev.detail;
  if (resolveFsOp) {
    resolveFsOp(p);
    resolveFsOp = null;
  }
  if (fsOpTimeout) { clearTimeout(fsOpTimeout); fsOpTimeout = null; }
}

const TIMEOUTS_FS_OP = {
  mkdir: 10_000,
  touch: 10_000,
  rm: 30_000,
  mv: 60_000,
  cp: 60_000,
  rmdir: 180_000,
  cat: 15_000,
  stat: 10_000,
};

function demarrerTimer(label) {
  let elapsed = 0;
  operationEnCours = { label, elapsed: 0 };
  if (operationTimer) clearInterval(operationTimer);
  operationTimer = setInterval(() => {
    elapsed += 1;
    if (operationEnCours) {
      operationEnCours = { label, elapsed };
    }
  }, 1000);
}

function arreterTimer() {
  if (operationTimer) { clearInterval(operationTimer); operationTimer = null; }
  operationEnCours = null;
}

async function fsOpWait(op, cheminArg, arg = "", label = "") {
  const timeoutMs = TIMEOUTS_FS_OP[op] || 30_000;
  const labelAffiche = label || `${op} sur ${cheminArg.split("/").pop() || cheminArg}`;
  demarrerTimer(labelAffiche);
  return new Promise((resolve, reject) => {
    resolveFsOp = resolve;
    fs_op(op, cheminArg, arg).catch(e => {
      resolveFsOp = null;
      arreterTimer();
      reject(e);
    });
    fsOpTimeout = setTimeout(async () => {
      if (resolveFsOp) {
        const timeoutRes = {
          ok: false,
          message: `Timeout (${Math.round(timeoutMs / 1000)}s)`,
          sortie: null,
          timeout: true,
        };
        resolveFsOp(timeoutRes);
        resolveFsOp = null;
        arreterTimer();
        // Vérification post-timeout : refresh pour voir si l'opération a eu lieu
        try {
          await load();
          if (op === "mkdir") {
            // Si un dossier avec le nom apparaît, c'est un succès lent
            const nom = cheminArg.split("/").pop();
            if (entrees.some(e => e.nom === nom && e.dossier)) {
              toast("Réussi (lent)", `${nom} créé malgré le timeout`, "success");
              return;
            }
          } else if (op === "rmdir" || op === "rm") {
            const nom = cheminArg.split("/").pop();
            if (!entrees.some(e => e.nom === nom)) {
              toast("Réussi (lent)", `${nom} supprimé malgré le timeout`, "success");
              return;
            }
          }
        } catch {}
      }
    }, timeoutMs);
  });
}

async function load() {
  if (!hasNas) {
    errorMsg = "NAS non accordé par le pair. Demande-lui de faire : « share nas on ».";
    entrees = [];
    loading = false;
    return;
  }
  loading = true;
  errorMsg = "";
  await new Promise((resolve) => {
    resolveAttente = resolve;
    ls_distant(chemin).catch(e => {
      errorMsg = String(e);
      loading = false;
      if (resolveAttente) { resolveAttente(); resolveAttente = null; }
    });
    timeoutId = setTimeout(() => {
      if (loading) {
        errorMsg = "Pas de réponse du pair (NAS non accordé ou timeout)";
        loading = false;
      }
      if (resolveAttente) { resolveAttente(); resolveAttente = null; }
    }, 5000);
  });
}

function goUp() {
  if (chemin === "/") return;
  const parts = chemin.split("/").filter(Boolean);
  parts.pop();
  chemin = "/" + parts.join("/");
  load();
}

function enterDossier(nom) {
  chemin = cheminComplet(nom);
  load();
}

function goToChemin(c) {
  chemin = c || "/";
  load();
}

function refresh() {
  load();
}

async function downloadFile(cheminSrc, nom) {
  try {
    const dossier = await dossier_reception();
    const dest = dossier.replace(/\/$/, "") + "/" + nom;
    await get_fichier(cheminSrc, dest, pair.discovery_id);
    toast("Téléchargement", `${nom} → ${dest}`, "info");
  } catch (e) {
    toast("Erreur", `Téléchargement : ${e}`, "error");
  }
}

async function downloadFolder(cheminSrc, nom) {
  if (!confirm(`Télécharger tout le dossier "${nom}" ?\n\nLes fichiers seront récupérés un par un dans ~/Téléchargements/FastShare/`)) return;
  try {
    await get_dossier(cheminSrc, pair.discovery_id);
    toast("Téléchargement", `Dossier ${nom} en cours…`, "info");
  } catch (e) {
    toast("Erreur", `Téléchargement : ${e}`, "error");
  }
}

async function renameEntry(ancienNom) {
  const nouveauNom = prompt(`Renommer "${ancienNom}" en :`, ancienNom);
  if (!nouveauNom || nouveauNom === ancienNom) return;
  const src = cheminComplet(ancienNom);
  const dst = cheminComplet(nouveauNom);
  const res = await fsOpWait("mv", src, dst, `Renommage de ${ancienNom}`);
  if (res.ok) {
    toast("Renommé", `${ancienNom} → ${nouveauNom}`, "success");
    load();
  } else {
    toast("Erreur", res.message || "Échec du renommage", "error");
  }
}

async function deleteEntry(nom, estDossier) {
  const type = estDossier ? "dossier" : "fichier";
  let message = `Supprimer ce ${type} : "${nom}" ?\n\nCette action est irréversible.`;
  if (estDossier) {
    message += "\n\n⚠  La suppression d'un dossier volumineux (10 000+ fichiers) peut prendre plusieurs minutes.";
  }
  if (!confirm(message)) return;
  const src = cheminComplet(nom);
  const op = estDossier ? "rmdir" : "rm";
  const label = `${estDossier ? "Suppression" : "Suppression de"} ${nom}`;
  const res = await fsOpWait(op, src, "", label);
  if (res.ok) {
    toast("Supprimé", nom, "success");
    load();
  } else {
    toast("Erreur", res.message || "Échec de la suppression", "error");
  }
}

async function createFolder() {
  const nom = prompt("Nom du nouveau dossier :");
  if (!nom || nom.includes("/")) {
    if (nom) toast("Erreur", "Nom invalide (pas de /)", "error");
    return;
  }
  const dst = cheminComplet(nom);
  const res = await fsOpWait("mkdir", dst, "", `Création de ${nom}`);
  if (res.ok) {
    toast("Dossier créé", nom, "success");
    load();
  } else {
    toast("Erreur", res.message || "Échec de la création", "error");
  }
}

async function envoyerFichiersVers() {
  if (!hasNas) {
    toast("Erreur", "NAS non accordé", "error");
    return;
  }
  if (!chemin || chemin === "/") {
    toast("Info", "Navigue d'abord dans un sous-dossier", "info");
    return;
  }
  try {
    const files = await pick_files();
    if (!files || files.length === 0) return;
    const dossier = chemin;
    let ok = 0;
    for (const f of files) {
      try {
        await envoyer_fichier_vers(f, dossier);
        ok++;
      } catch (e) {
        toast("Erreur", `${f.split("/").pop()} : ${e}`, "error");
      }
    }
    if (ok > 0) toast("Envoi", `${ok} fichier(s) vers ${dossier}`, "success");
  } catch (e) {
    toast("Erreur", String(e), "error");
  }
}

async function envoyerDossierVers() {
  if (!hasNas) {
    toast("Erreur", "NAS non accordé", "error");
    return;
  }
  if (!chemin || chemin === "/") {
    toast("Info", "Navigue d'abord dans un sous-dossier", "info");
    return;
  }
  try {
    const dossier_local = await pick_folder();
    if (!dossier_local) return;
    const nom = dossier_local.split("/").pop() || "dossier";
    if (!confirm(`Envoyer "${nom}" dans "${chemin}" ?\n\nTous les fichiers seront transférés un par un.`)) return;
    await envoyer_dossier_vers(dossier_local, chemin);
    toast("Envoi", `${nom} → ${chemin}`, "success");
  } catch (e) {
    toast("Erreur", String(e), "error");
  }
}

async function downloadCurrentFolder() {
  if (!chemin || chemin === "/") {
    toast("Info", "Choisis un sous-dossier à télécharger", "info");
    return;
  }
  const nom = chemin.split("/").filter(Boolean).pop() || "dossier";
  await downloadFolder(chemin, nom);
}

onMount(() => {
  window.addEventListener("fs-liste-recue", onListeRecue);
  window.addEventListener("fs-op-reponse", onFsOpReponse);
  load();
});

onDestroy(() => {
  window.removeEventListener("fs-liste-recue", onListeRecue);
  window.removeEventListener("fs-op-reponse", onFsOpReponse);
  if (timeoutId) clearTimeout(timeoutId);
  if (fsOpTimeout) clearTimeout(fsOpTimeout);
});
</script>

{#snippet icon(name, s = 14)}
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
    {:else if name === "arrow-up"}
      <line x1="12" y1="19" x2="12" y2="5"/>
      <polyline points="5 12 12 5 19 12"/>
    {:else if name === "download"}
      <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>
      <polyline points="7 10 12 15 17 10"/>
      <line x1="12" y1="15" x2="12" y2="3"/>
    {:else if name === "folder-open"}
      <path d="M6 14l1.45-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.55 6a2 2 0 0 1-1.94 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.93a2 2 0 0 1 1.66.9l.82 1.2a2 2 0 0 0 1.66.9H18a2 2 0 0 1 2 2v2"/>
    {:else if name === "pencil"}
      <path d="M17 3a2.85 2.85 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5z"/>
    {:else if name === "trash"}
      <polyline points="3 6 5 6 21 6"/>
      <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>
    {:else if name === "folder-plus"}
      <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>
      <line x1="12" y1="11" x2="12" y2="17"/>
      <line x1="9" y1="14" x2="15" y2="14"/>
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

  <div class="periph-toolbar">
    <button class="tb-nav" on:click={goUp} disabled={chemin === "/"} title="Dossier parent" aria-label="Dossier parent">
      {@render icon("arrow-up", 14)}
    </button>
    <div class="bc-path">
      {#each crumbs as c, i}
        {#if i > 0}<span class="bc-sep">/</span>{/if}
        <button class="bc-seg" class:last={i === crumbs.length - 1} on:click={() => goToChemin(c.path)} title={c.path}>{c.label}</button>
      {/each}
    </div>
    <button class="tb-nav" on:click={refresh} disabled={loading} title="Rafraîchir" aria-label="Rafraîchir">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" width="14" height="14">
        <path d="M21 12a9 9 0 11-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/>
        <path d="M21 3v5h-5"/>
      </svg>
    </button>
    <button class="tb-action" on:click={createFolder} title="Créer un dossier ici" disabled={!hasNas}>
      {@render icon("folder-plus", 12)}
      <span>Nouveau dossier</span>
    </button>
    <button class="tb-action" on:click={downloadCurrentFolder} title="Télécharger le dossier courant" disabled={!hasNas || chemin === "/"}>
      {@render icon("download", 12)}
      <span>Télécharger</span>
    </button>
    <button class="tb-action" on:click={envoyerFichiersVers} title="Envoyer des fichiers dans ce dossier" disabled={!hasNas || chemin === "/"}>
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" width="12" height="12">
        <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>
        <polyline points="17 8 12 3 7 8"/>
        <line x1="12" y1="3" x2="12" y2="15"/>
      </svg>
      <span>Fichiers</span>
    </button>
    <button class="tb-action" on:click={envoyerDossierVers} title="Envoyer un dossier ici" disabled={!hasNas || chemin === "/"}>
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" width="12" height="12">
        <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>
        <line x1="12" y1="11" x2="12" y2="17"/>
        <line x1="9" y1="14" x2="15" y2="14"/>
      </svg>
      <span>Dossier</span>
    </button>
  </div>

  <div class="periph-content">
    <div class="periph-cols-header">
      <span>Nom</span>
      <span class="col-size">Taille</span>
      <span class="col-date">Modifié</span>
      <span></span>
    </div>

    {#if loading}
      <div class="state">
        <div class="state-spinner"></div>
        <span>Chargement…</span>
      </div>

    {#if operationEnCours}
      <div class="op-banner">
        <div class="op-spinner"></div>
        <span>{operationEnCours.label}…</span>
        <span class="op-elapsed">{operationEnCours.elapsed}s</span>
      </div>
    {/if}
    {:else if errorMsg}
      <div class="state error">{errorMsg}</div>
    {:else if entrees.length === 0}
      <div class="state">
        <div class="state-icon">{@render icon("folder-open", 40)}</div>
        <span>Ce dossier est vide.</span>
      </div>
    {:else}
      {#each entrees as e}
        <div
          class="periph-file"
          class:is-folder={e.dossier}
          on:click={() => e.dossier && enterDossier(e.nom)}
          on:keydown={(ev) => ev.key === "Enter" && e.dossier && enterDossier(e.nom)}
          role="button"
          tabindex="0"
        >
          <div class="col-name">
            <span class="f-icon">{e.dossier ? "📁" : "📄"}</span>
            <span class="f-name">{e.nom}</span>
          </div>
          <span class="col-size">{e.dossier ? "—" : (e.taille + " o")}</span>
          <span class="col-date">—</span>
          <span class="col-action">
            <button on:click|stopPropagation={() => e.dossier ? downloadFolder(cheminComplet(e.nom), e.nom) : downloadFile(cheminComplet(e.nom), e.nom)} title="Télécharger" aria-label="Télécharger">
              {@render icon("download", 13)}
            </button>
            <button on:click|stopPropagation={() => renameEntry(e.nom)} title="Renommer" aria-label="Renommer">
              {@render icon("pencil", 13)}
            </button>
            <button class="btn-danger" on:click|stopPropagation={() => deleteEntry(e.nom, e.dossier)} title="Supprimer" aria-label="Supprimer">
              {@render icon("trash", 13)}
            </button>
          </span>
        </div>
      {/each}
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

  .periph-toolbar {
    padding: 10px 18px;
    border-bottom: 1px solid var(--border);
    background: var(--bg-panel);
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .tb-nav {
    width: 28px;
    height: 28px;
    border-radius: 6px;
    background: transparent;
    border: 1px solid transparent;
    color: var(--text-dim);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: all 0.15s;
  }
  .tb-nav:hover:not(:disabled) {
    background: var(--bg-hover);
    border-color: var(--border-strong);
    color: var(--accent);
  }
  .tb-nav:disabled { opacity: 0.3; cursor: not-allowed; }

  .bc-path {
  flex: 1;
  background: var(--bg-elev);
  border: 1px solid var(--border);
  border-radius: 6px;
  padding: 6px 8px;
  font-size: 12px;
  font-family: "SF Mono", Monaco, monospace;
  color: var(--text);
  display: flex;
  align-items: center;
  gap: 2px;
  overflow-x: auto;
  white-space: nowrap;
}
.bc-seg {
  background: transparent;
  border: none;
  color: var(--text-dim);
  cursor: pointer;
  padding: 2px 6px;
  border-radius: 4px;
  font-family: inherit;
  font-size: inherit;
  transition: all 0.15s;
  flex-shrink: 0;
}
.bc-seg:hover { background: var(--bg-hover); color: var(--accent); }
.bc-seg.last { color: var(--text); font-weight: 600; }
.bc-sep { color: var(--text-faint); font-size: 11px; flex-shrink: 0; }
.periph-file.is-folder { cursor: pointer; }

  .tb-action {
    height: 28px;
    padding: 0 11px;
    background: var(--bg-elev);
    border: 1px solid var(--border-strong);
    color: var(--text-dim);
    border-radius: 6px;
    cursor: pointer;
    font-family: inherit;
    font-size: 12px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
    transition: all 0.15s;
  }
  .tb-action.disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .tag-v11 {
    font-size: 8px;
    background: rgba(255, 167, 38, 0.2);
    color: var(--warning);
    padding: 1px 4px;
    border-radius: 3px;
    font-weight: 700;
    letter-spacing: 0.2px;
  }

  .periph-content {
    flex: 1;
    overflow-y: auto;
    padding: 12px 8px;
    min-height: 0;
  }
  .periph-cols-header {
    display: grid;
    grid-template-columns: 1fr 90px 110px 110px;
    padding: 8px 14px;
    gap: 10px;
    font-size: 10px;
    font-weight: 600;
    text-transform: uppercase;
    color: var(--text-faint);
    border-bottom: 1px solid var(--border);
  }
  .periph-cols-header .col-size,
  .periph-cols-header .col-date { text-align: right; }

  .periph-file {
    display: grid;
    grid-template-columns: 1fr 90px 110px 110px;
    padding: 9px 14px;
    gap: 10px;
    align-items: center;
    border-radius: 6px;
    font-size: 13px;
    cursor: pointer;
    transition: background 0.1s;
  }
  .periph-file:hover { background: var(--bg-hover); }

  .col-name { display: flex; align-items: center; gap: 10px; overflow: hidden; }
  .f-icon { font-size: 18px; width: 22px; text-align: center; flex-shrink: 0; }
  .f-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
  }
  .col-size, .col-date {
    font-size: 11px;
    color: var(--text-faint);
    font-family: "SF Mono", Monaco, monospace;
    text-align: right;
  }
  .col-action { display: flex; justify-content: flex-end; gap: 4px; align-items: center; }
.col-action button.btn-danger:hover {
  background: rgba(239, 83, 80, 0.12);
  color: var(--error);
}
  .col-action button {
    width: 24px;
    height: 24px;
    border-radius: 4px;
    background: transparent;
    border: none;
    color: var(--text-faint);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: all 0.15s;
  }
  .col-action button:hover {
    background: rgba(77, 208, 225, 0.12);
    color: var(--accent);
  }

  .state {
    padding: 40px;
    text-align: center;
    color: var(--text-faint);
    font-size: 13px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
  }
  .state.error { color: var(--warning); }

.op-banner {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 14px;
  margin-bottom: 12px;
  background: rgba(77, 208, 225, 0.08);
  border: 1px solid rgba(77, 208, 225, 0.3);
  border-radius: 8px;
  font-size: 12.5px;
  color: var(--accent);
  font-family: "SF Mono", Monaco, monospace;
}
.op-spinner {
  width: 14px;
  height: 14px;
  border: 2px solid currentColor;
  border-top-color: transparent;
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
  flex-shrink: 0;
}
.op-elapsed {
  margin-left: auto;
  font-size: 11px;
  color: var(--text-faint);
}
  .state-icon {
    color: var(--text-faint);
    opacity: 0.25;
    display: flex;
  }
  .state-spinner {
    width: 24px;
    height: 24px;
    border: 2.5px solid var(--border-strong);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin { to { transform: rotate(360deg); } }

  @media (max-width: 900px) {
    .periph-cols-header,
    .periph-file {
      grid-template-columns: 1fr 70px 80px 100px;
    }
    .col-date { display: none; }
    .periph-cols-header .col-date { display: none; }
  }

  @media (max-width: 800px) {
    .page-header { padding: 10px 14px; gap: 10px; }
    .periph-toolbar { padding: 8px 12px; }
    .tb-action { padding: 0 8px; font-size: 11px; }
    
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
    .periph-toolbar {
      padding: 6px 8px;
      flex-wrap: wrap;
    }
    .bc-path { font-size: 11px; padding: 5px 8px; height: auto; min-height: 26px; }
    .tb-action { font-size: 10.5px; height: 26px; }
    .periph-cols-header,
    .periph-file {
      grid-template-columns: 1fr 26px;
      padding: 8px 10px;
    }
    .col-size { display: none; }
    .periph-cols-header .col-size { display: none; }
    .f-name { font-size: 12.5px; }
    .f-icon { font-size: 16px; }
  }
</style>
