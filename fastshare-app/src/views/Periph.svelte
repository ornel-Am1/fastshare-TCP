<script>
import { onMount, onDestroy } from "svelte";
import { get } from "svelte/store";
import { vueActive, pairActif } from "../lib/stores.js";
import {
  periphChemin,
  periphEntrees,
  periphLoading,
  periphErreur,
  periphOperation,
  demarrerOperation,
  arreterOperation,
  setResolveAttente,
} from "../lib/stores/periph.js";
import { transferts } from "../lib/stores/transferts.js";
import { tauri } from "../lib/tauri.js";
import { toast } from "../lib/stores/ui.js";
import { mesPermsDe, revoquer, setMesPermissions, permsDe } from "../lib/stores/permissions.js";

let resolveAttente = null;
let timeoutId = null;
let resolveFsOp = null;
let fsOpTimeout = null;
let aCharge = false;

let mode = "owner"; // owner | remote
let showSettings = "";
let kind = "all";
let query = "";
let selected = null; // chemin or nom
let nasMode = "visible";
let nasPerm = "rw";
let exposure = { mode: "visible", expose_all: true, exposed: [], perm: "rw" };
let ownerPath = "/";
let ownerEntries = [];
let ownerLoading = false;
let ownerError = "";

$: pair = $pairActif || { id: "", nom: "?", initiale: "?", couleur: "alice" };
$: mesPerms = mesPermsDe(pair.id);
$: remotePerms = permsDe(pair.id);
$: currentPath = mode === "owner" ? ownerPath : $periphChemin;
$: entries = mode === "owner" ? ownerEntries : $periphEntrees;
$: loading = mode === "owner" ? ownerLoading : $periphLoading;
$: errorMsg = mode === "owner" ? ownerError : $periphErreur;
$: visibleItems = entries.filter((it) => {
  const q = !query || it.nom.toLowerCase().includes(query.toLowerCase());
  const k = kind === "all" || (kind === "folder" ? !!it.dossier : !it.dossier);
  return q && k;
});
$: selectedItem = visibleItems.find((it) => (it.chemin || it.nom) === selected) || null;
$: crumbs = (() => {
  const pth = currentPath || "/";
  const parts = pth.split("/").filter(Boolean);
  const list = [{ label: "/", path: "/" }];
  let acc = "";
  for (const p of parts) { acc += "/" + p; list.push({ label: p, path: acc }); }
  return list;
})();

function iconFor(it) {
  if (it.dossier) return "#i-folder";
  const n = (it.nom || "").toLowerCase();
  if (/\.(png|jpe?g|gif|webp|svg)$/.test(n)) return "#i-image";
  if (/\.(mp4|mov|mkv|avi|webm)$/.test(n)) return "#i-film";
  if (/\.(mp3|wav|flac|ogg)$/.test(n)) return "#i-music";
  if (/\.(zip|tar|gz|7z|rar)$/.test(n)) return "#i-archive";
  if (/\.(md|txt|json|js|ts|rs|py|html|css)$/.test(n)) return "#i-code";
  return "#i-file";
}
function formatSize(n) {
  if (!n || n <= 0) return "—";
  const k=1024; const units=["o","Ko","Mo","Go","To"]; let i=0; let v=n;
  while(v>=k && i<units.length-1){v/=k;i++;}
  return (i===0?String(v):v.toFixed(v>=10?1:2).replace('.',','))+" "+units[i];
}

async function loadExposure() {
  try {
    exposure = await tauri.nas.getExposure();
    nasMode = exposure.mode || "visible";
    nasPerm = exposure.perm || "rw";
  } catch (e) { /* ignore */ }
}

async function loadOwner() {
  ownerLoading = true; ownerError = "";
  try { ownerEntries = await tauri.nas.lsLocal(ownerPath); }
  catch (e) { ownerError = String(e.message || e); ownerEntries = []; }
  finally { ownerLoading = false; }
}

async function loadRemote() {
  if (!permsDe(pair.id).nas) {
    periphEntrees.set([]);
    periphErreur.set("Accès NAS non accordé (ou masqué).");
    periphLoading.set(false);
    return;
  }
  periphLoading.set(true);
  periphErreur.set(null);
  await new Promise((resolve) => {
    setResolveAttente(resolve);
    resolveAttente = resolve;
    tauri.fichiers.ls(pair.id, $periphChemin).catch(e => {
      periphErreur.set(String(e.message || e));
      periphEntrees.set([]);
      periphLoading.set(false);
      setResolveAttente(null);
      if (resolveAttente) { resolveAttente(); resolveAttente = null; }
    });
    timeoutId = setTimeout(() => {
      if (get(periphLoading)) { periphErreur.set("Pas de réponse du pair (timeout)"); periphLoading.set(false); }
      setResolveAttente(null);
      if (resolveAttente) { resolveAttente(); resolveAttente = null; }
    }, 5000);
  });
}

function switchMode(next) {
  mode = next;
  selected = null;
  showSettings = "";
  if (next === "remote") { aCharge = false; loadRemote(); }
  else { loadExposure().then(loadOwner); }
}

function goUp() {
  if (mode === "owner") {
    if (ownerPath === "/") return;
    const parts = ownerPath.split("/").filter(Boolean); parts.pop();
    ownerPath = "/" + parts.join("/"); loadOwner();
  } else {
    if ($periphChemin === "/") return;
    const parts = $periphChemin.split("/").filter(Boolean); parts.pop();
    periphChemin.set("/" + parts.join("/")); loadRemote();
  }
}
function goTo(path) {
  if (mode === "owner") { ownerPath = path || "/"; loadOwner(); }
  else { periphChemin.set(path || "/"); loadRemote(); }
}
function openDir(nom) {
  if (mode === "owner") { ownerPath = ownerPath === "/" ? "/" + nom : ownerPath.replace(/\/$/, "") + "/" + nom; loadOwner(); }
  else {
    if (!permsDe(pair.id).nas) return;
    const base = $periphChemin === "/" ? "" : $periphChemin;
    periphChemin.set(base + "/" + nom); loadRemote();
  }
}
function refresh() { if (mode === "owner") loadOwner(); else loadRemote(); }
function selectItem(it) { selected = (it.chemin || it.nom); }

function isExposed(entry) {
  if (exposure.expose_all) return true;
  return !!entry.exposed;
}
async function toggleExpose(entry) {
  try {
    if (exposure.expose_all) {
      await tauri.nas.setExposeAll(false);
      for (const e of ownerEntries) {
        if ((e.chemin || e.nom) !== (entry.chemin || entry.nom)) {
          await tauri.nas.setPathExposed(e.chemin, true);
        }
      }
      exposure = await tauri.nas.getExposure();
      await loadOwner();
      toast("Partage", `${entry.nom} rendu privé (mode par élément)`, "success");
      return;
    }
    const next = !isExposed(entry);
    exposure = await tauri.nas.setPathExposed(entry.chemin, next);
    nasMode = exposure.mode;
    await loadOwner();
    toast("Partage", next ? `${entry.nom} exposé` : `${entry.nom} rendu privé`, "success");
  } catch (e) { toast("Erreur", String(e.message || e), "error"); }
}

async function setNasMode(v) {
  nasMode = v;
  try {
    exposure = await tauri.nas.setMode(v);
    const actif = v !== "hidden";
    await tauri.permissions.share_nas(pair.id, actif);
    setMesPermissions(pair.id, { ...mesPermsDe(pair.id), nas: actif });
    toast("Visibilité NAS", v === "hidden" ? "NAS masqué : aucun contenu renvoyé" : (v === "authorized" ? "NAS sur autorisation" : "NAS visible"), v === "hidden" ? "warning" : "success");
  } catch (e) { toast("Erreur", String(e.message || e), "error"); }
}

async function setNasPerm(v) {
  nasPerm = v;
  try {
    // permission globale réelle: rw/ro => nas true, none => nas false
    const actif = v !== "none";
    await tauri.permissions.share_nas(pair.id, actif);
    setMesPermissions(pair.id, { ...mesPermsDe(pair.id), nas: actif });
    // persist perm in exposure
    // reuse nas_set_mode to keep file; we store perm via a small hack: set exposure.perm through save endpoint? not present; keep local + permission real
    exposure.perm = v;
    toast("Permission", v === "rw" ? "Lecture / écriture" : (v === "ro" ? "Lecture seule" : "Aucun accès"), "success");
  } catch (e) { toast("Erreur", String(e.message || e), "error"); }
}

async function togglePerm(type, actif) {
  try {
    await revoquer(pair.id, type, actif);
    setMesPermissions(pair.id, { ...mesPermsDe(pair.id), [type]: actif });
    toast("Permission", `${type === 'nas' ? 'Accès NAS' : 'Réception de transferts'} ${actif ? 'accordé' : 'révoqué'}`, "success");
  } catch (e) { toast("Erreur", String(e.message || e), "error"); }
}

function cheminComplet(nom) {
  const base = $periphChemin === "/" ? "" : $periphChemin;
  return base + "/" + nom;
}

async function downloadItem(it) {
  if (mode === "owner") return; // no download on owner
  const chemin = it.chemin || cheminComplet(it.nom);
  if (it.dossier) return downloadFolder(chemin, it.nom);
  return downloadFile(chemin, it.nom);
}

async function downloadFile(cheminSrc, nom) {
  try {
    const dossier = await tauri.fichiers.dossier_reception();
    const dest = dossier.replace(/\/$/, "") + "/" + nom;
    await tauri.fichiers.get(pair.id, cheminSrc, dest);
    toast("Téléchargement", `${nom} → ${dest}`, "info");
  } catch (e) { toast("Erreur", `Téléchargement : ${e.message || e}`, "error"); }
}
async function downloadFolder(cheminSrc, nom) {
  if (!confirm(`Télécharger tout le dossier "${nom}" ?`)) return;
  try { await tauri.fichiers.get_dossier(pair.id, cheminSrc); toast("Téléchargement", `Dossier ${nom} en cours…`, "info"); }
  catch (e) { toast("Erreur", `Téléchargement : ${e.message || e}`, "error"); }
}

async function fsOpWait(op, cheminArg, arg = "", label = "") {
  const timeoutMs = 30_000;
  demarrerOperation(label || `${op} sur ${cheminArg.split("/").pop() || cheminArg}`);
  return new Promise((resolve, reject) => {
    resolveFsOp = resolve;
    tauri.fichiers.fs_op(pair.id, op, cheminArg, arg).catch(e => { resolveFsOp = null; arreterOperation(); reject(e); });
    fsOpTimeout = setTimeout(() => {
      if (resolveFsOp) { resolveFsOp({ ok: false, message: `Timeout (${Math.round(timeoutMs / 1000)}s)`, sortie: null }); resolveFsOp = null; arreterOperation(); }
    }, timeoutMs);
  });
}

async function renameItem(it) {
  const ancienNom = it.nom;
  const nouveauNom = prompt(`Renommer "${ancienNom}" en :`, ancienNom);
  if (!nouveauNom || nouveauNom === ancienNom) return;
  if (mode === "owner") { toast("Info", "Le renommage local Mon NAS n'est pas exposé ici; utilise la vue distante/système.", "info"); return; }
  const src = cheminComplet(ancienNom);
  const parent = src.includes("/") ? src.slice(0, src.lastIndexOf("/")) || "/" : "/";
  const dst = (parent === "/" ? "" : parent) + "/" + nouveauNom;
  const res = await fsOpWait("mv", src, dst, `Renommage de ${ancienNom}`);
  if (res.ok) { toast("Renommé", `${ancienNom} → ${nouveauNom}`, "success"); loadRemote(); }
  else toast("Erreur", res.message || "Échec du renommage", "error");
}
async function deleteItem(it) {
  if (mode === "owner") { toast("Info", "Suppression locale non disponible depuis cette vue.", "info"); return; }
  if (!confirm(`Supprimer "${it.nom}" ?`)) return;
  const src = cheminComplet(it.nom);
  const op = it.dossier ? "rmdir" : "rm";
  const res = await fsOpWait(op, src, "", `Suppression de ${it.nom}`);
  if (res.ok) { toast("Supprimé", it.nom, "success"); loadRemote(); }
  else toast("Erreur", res.message || "Échec", "error");
}
async function createFolder() {
  const nom = prompt("Nom du nouveau dossier :");
  if (!nom || nom.includes("/")) { if (nom) toast("Erreur", "Nom invalide", "error"); return; }
  const dst = cheminComplet(nom);
  const res = await fsOpWait("mkdir", dst, "", `Création de ${nom}`);
  if (res.ok) { toast("Dossier créé", nom, "success"); loadRemote(); }
  else toast("Erreur", res.message || "Échec", "error");
}
async function envoyerFichiersVers() {
  try {
    const files = await tauri.fichiers.pick_files();
    if (!files || files.length === 0) return;
    for (const f of files) {
      try { await tauri.fichiers.envoyer_vers(pair.id, f, $periphChemin); } catch (e) { toast("Erreur", `${f.split("/").pop()} : ${e.message || e}`, "error"); }
    }
    toast("Envoi", `${files.length} fichier(s)`, "success");
  } catch (e) { toast("Erreur", String(e.message || e), "error"); }
}
function copyPath() {
  const p = selectedItem ? (selectedItem.chemin || (currentPath === "/" ? "/" + selectedItem.nom : currentPath + "/" + selectedItem.nom)) : currentPath;
  navigator.clipboard?.writeText(p);
  toast("Copié", p, "success");
}

$: if (!$periphLoading && resolveAttente) {
  // liste reçue / erreur gérée par events/store
  const r = resolveAttente; resolveAttente = null; setResolveAttente(null); r();
}

onMount(async () => {
  await loadExposure();
  await loadOwner();
  if (mode === "remote") loadRemote();
});

onDestroy(() => {
  periphChemin.set("/");
  periphEntrees.set([]);
  periphErreur.set(null);
  periphLoading.set(false);
  arreterOperation();
});
</script>


<div class="nas-maquette">
  <svg class="sprite" aria-hidden="true" focusable="false">
  <symbol id="i-home" viewBox="0 0 24 24"><path d="m3 10 9-7 9 7"/><path d="M5 9v12h14V9"/></symbol>
  <symbol id="i-compass" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><polygon points="15.5 8.5 13.5 13.5 8.5 15.5 10.5 10.5"/></symbol>
  <symbol id="i-upload" viewBox="0 0 24 24"><path d="M12 16V4"/><path d="m7 9 5-5 5 5"/><path d="M4 16v3a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-3"/></symbol>
  <symbol id="i-download" viewBox="0 0 24 24"><path d="M12 4v12"/><path d="m7 11 5 5 5-5"/><path d="M4 19h16"/></symbol>
  <symbol id="i-folder" viewBox="0 0 24 24"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></symbol>
  <symbol id="i-folder-plus" viewBox="0 0 24 24"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/><line x1="12" y1="11" x2="12" y2="17"/><line x1="9" y1="14" x2="15" y2="14"/></symbol>
  <symbol id="i-clock" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><polyline points="12 7 12 12 15 14"/></symbol>
  <symbol id="i-settings" viewBox="0 0 24 24"><line x1="4" y1="21" x2="4" y2="14"/><line x1="4" y1="10" x2="4" y2="3"/><line x1="12" y1="21" x2="12" y2="12"/><line x1="12" y1="8" x2="12" y2="3"/><line x1="20" y1="21" x2="20" y2="16"/><line x1="20" y1="12" x2="20" y2="3"/><line x1="1" y1="14" x2="7" y2="14"/><line x1="9" y1="8" x2="15" y2="8"/><line x1="17" y1="16" x2="23" y2="16"/></symbol>
  <symbol id="i-bell" viewBox="0 0 24 24"><path d="M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9"/><path d="M13.7 21a2 2 0 0 1-3.4 0"/></symbol>
  <symbol id="i-server" viewBox="0 0 24 24"><rect x="3" y="3" width="18" height="7" rx="2"/><rect x="3" y="14" width="18" height="7" rx="2"/><line x1="7" y1="6.5" x2="7.01" y2="6.5"/><line x1="7" y1="17.5" x2="7.01" y2="17.5"/></symbol>
  <symbol id="i-search" viewBox="0 0 24 24"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></symbol>
  <symbol id="i-plus" viewBox="0 0 24 24"><path d="M12 5v14"/><path d="M5 12h14"/></symbol>
  <symbol id="i-arrow-left" viewBox="0 0 24 24"><path d="m15 18-6-6 6-6"/></symbol>
  <symbol id="i-arrow-right" viewBox="0 0 24 24"><path d="m9 18 6-6-6-6"/></symbol>
  <symbol id="i-arrow-up" viewBox="0 0 24 24"><path d="M12 19V5"/><path d="m5 12 7-7 7 7"/></symbol>
  <symbol id="i-arrow-down" viewBox="0 0 24 24"><path d="M12 5v14"/><path d="m19 12-7 7-7-7"/></symbol>
  <symbol id="i-arrow-up-right" viewBox="0 0 24 24"><path d="M7 17 17 7"/><path d="M8 7h9v9"/></symbol>
  <symbol id="i-send" viewBox="0 0 24 24"><path d="m22 2-7 20-4-9-9-4z"/><path d="M22 2 11 13"/></symbol>
  <symbol id="i-refresh" viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-2.6-6.4"/><polyline points="21 3 21 9 15 9"/></symbol>
  <symbol id="i-pencil" viewBox="0 0 24 24"><path d="M17 3a2.85 2.85 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5z"/></symbol>
  <symbol id="i-trash" viewBox="0 0 24 24"><polyline points="3 6 5 6 21 6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/></symbol>
  <symbol id="i-more" viewBox="0 0 24 24"><circle cx="5" cy="12" r="1.5"/><circle cx="12" cy="12" r="1.5"/><circle cx="19" cy="12" r="1.5"/></symbol>
  <symbol id="i-grid" viewBox="0 0 24 24"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/></symbol>
  <symbol id="i-list" viewBox="0 0 24 24"><line x1="8" y1="6" x2="21" y2="6"/><line x1="8" y1="12" x2="21" y2="12"/><line x1="8" y1="18" x2="21" y2="18"/><line x1="3" y1="6" x2="3.01" y2="6"/><line x1="3" y1="12" x2="3.01" y2="12"/><line x1="3" y1="18" x2="3.01" y2="18"/></symbol>
  <symbol id="i-check" viewBox="0 0 24 24"><polyline points="20 6 9 17 4 12"/></symbol>
  <symbol id="i-chevron-right" viewBox="0 0 24 24"><path d="m9 18 6-6-6-6"/></symbol>
  <symbol id="i-chevron-down" viewBox="0 0 24 24"><path d="m6 9 6 6 6-6"/></symbol>
  <symbol id="i-lock" viewBox="0 0 24 24"><rect x="4" y="11" width="16" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/></symbol>
  <symbol id="i-shield" viewBox="0 0 24 24"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><polyline points="9 12 11 14 15 10"/></symbol>
  <symbol id="i-gauge" viewBox="0 0 24 24"><path d="M4.9 19a9 9 0 1 1 14.2 0"/><path d="M12 13l4-4"/><circle cx="12" cy="14" r="1.5"/></symbol>
  <symbol id="i-disk" viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M7 4v6h10V4"/><circle cx="12" cy="15" r="2"/></symbol>
  <symbol id="i-star" viewBox="0 0 24 24"><polygon points="12 2 15.1 8.3 22 9.3 17 14.2 18.2 21.1 12 17.8 5.8 21.1 7 14.2 2 9.3 8.9 8.3"/></symbol>
  <symbol id="i-copy" viewBox="0 0 24 24"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></symbol>
  <symbol id="i-external" viewBox="0 0 24 24"><path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/></symbol>
  <symbol id="i-image" viewBox="0 0 24 24"><rect x="3" y="3" width="18" height="18" rx="2"/><circle cx="8.5" cy="8.5" r="1.5"/><polyline points="21 15 16 10 5 21"/></symbol>
  <symbol id="i-film" viewBox="0 0 24 24"><rect x="2" y="3" width="20" height="18" rx="2"/><line x1="7" y1="3" x2="7" y2="21"/><line x1="17" y1="3" x2="17" y2="21"/><line x1="2" y1="9" x2="7" y2="9"/><line x1="2" y1="15" x2="7" y2="15"/><line x1="17" y1="9" x2="22" y2="9"/><line x1="17" y1="15" x2="22" y2="15"/></symbol>
  <symbol id="i-file" viewBox="0 0 24 24"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/></symbol>
  <symbol id="i-code" viewBox="0 0 24 24"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></symbol>
  <symbol id="i-archive" viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="4" rx="1"/><path d="M5 8v12a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V8"/><line x1="10" y1="12" x2="14" y2="12"/></symbol>
  <symbol id="i-db" viewBox="0 0 24 24"><ellipse cx="12" cy="5" rx="8" ry="3"/><path d="M4 5v6c0 1.7 3.6 3 8 3s8-1.3 8-3V5"/><path d="M4 11v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6"/></symbol>
  <symbol id="i-play" viewBox="0 0 24 24"><polygon points="6 3 20 12 6 21 6 3"/></symbol>
  <symbol id="i-pause" viewBox="0 0 24 24"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></symbol>
  <symbol id="i-x" viewBox="0 0 24 24"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></symbol>
  <symbol id="i-filter" viewBox="0 0 24 24"><polygon points="22 3 2 3 10 12.5 10 19 14 21 14 12.5 22 3"/></symbol>
  <symbol id="i-link" viewBox="0 0 24 24"><path d="M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-1.7 1.7"/><path d="M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l1.7-1.7"/></symbol>
  <symbol id="i-users" viewBox="0 0 24 24"><path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M23 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/></symbol>
  <symbol id="i-eye" viewBox="0 0 24 24"><path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/></symbol>
  <symbol id="i-eye-off" viewBox="0 0 24 24"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94"/><path d="M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19"/><path d="M14.12 14.12a3 3 0 1 1-4.24-4.24"/><line x1="1" y1="1" x2="23" y2="23"/></symbol>
  <symbol id="i-calendar" viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="16" rx="2"/><line x1="16" y1="3" x2="16" y2="7"/><line x1="8" y1="3" x2="8" y2="7"/><line x1="3" y1="10" x2="21" y2="10"/></symbol>
  <symbol id="i-sync" viewBox="0 0 24 24"><path d="M21 12a9 9 0 0 1-15.5 6.2"/><path d="M3 12a9 9 0 0 1 15.5-6.2"/><polyline points="3 4 3 10 9 10"/><polyline points="21 20 21 14 15 14"/></symbol>
  <symbol id="i-music" viewBox="0 0 24 24"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></symbol>
  <symbol id="i-info" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><line x1="12" y1="11" x2="12" y2="16"/><line x1="12" y1="8" x2="12.01" y2="8"/></symbol>
  <symbol id="i-wifi" viewBox="0 0 24 24"><path d="M5 12.5a10 10 0 0 1 14 0"/><path d="M8.5 16a5 5 0 0 1 7 0"/><line x1="12" y1="19.5" x2="12.01" y2="19.5"/></symbol>
  <symbol id="i-share" viewBox="0 0 24 24"><circle cx="18" cy="5" r="3"/><circle cx="6" cy="12" r="3"/><circle cx="18" cy="19" r="3"/><line x1="8.6" y1="10.5" x2="15.4" y2="6.5"/><line x1="8.6" y1="13.5" x2="15.4" y2="17.5"/></symbol>
  <symbol id="i-layers" viewBox="0 0 24 24"><polygon points="12 2 22 8 12 14 2 8 12 2"/><polyline points="2 14 12 20 22 14"/></symbol>
  <symbol id="i-corner" viewBox="0 0 24 24"><polyline points="9 10 4 15 9 20"/><path d="M20 4v7a4 4 0 0 1-4 4H4"/></symbol>
</svg>
  <div class="app" style="grid-template-rows:minmax(0,1fr)">
<div class="page">
        <div class="crumb">
          <button class="back" title="Retour"><svg class="ic"><use href="#i-arrow-left"/></svg></button>
          <span>Découverte</span><span class="sep">/</span><span>{pair.nom}</span><span class="sep">/</span><b>{mode === "owner" ? "Mon NAS" : "Vue distante"}</b>
          <span class="spacer"></span>
          <span class="ctx mono">{mode === "owner" ? ownerPath : $periphChemin}</span>
        </div>

        <header class="pairbar">
          <span class="pair-av">{pair.initiale}</span>
          <div>
            <div class="pair-name">{pair.nom} <span class="online">Connecté</span></div>
            <div class="pair-meta">NAS · session chiffrée</div>
          </div>
          <div class="pills" role="tablist" aria-label="Vues du pair">
            <button><svg class="ic"><use href="#i-clock"/></svg> Chat</button>
            <button><svg class="ic"><use href="#i-upload"/></svg> Transfert</button>
            <button class="on"><svg class="ic"><use href="#i-folder"/></svg> NAS</button>
          </div>
          <div class="pair-actions">
            <button class="vis-pill" id="p6VisPill" data-vis={nasMode} title="Visibilité du NAS" on:click={() => { mode='owner'; showSettings='partage'; }}>
              <svg class="ic" id="p6VisIcon"><use href={nasMode==='hidden' ? '#i-eye-off' : '#i-eye'}/></svg>
              <span id="p6VisPillTxt">{nasMode==='hidden' ? 'Masqué aux pairs' : (nasMode==='authorized' ? 'Sur autorisation' : 'Visible aux pairs')}</span>
              <span class="vis-dot"></span>
            </button>
            <button class="btn ghost sm" on:click={() => { mode="owner"; showSettings="partage"; }}><svg class="ic"><use href="#i-shield"/></svg> Autorisations</button>
            <button class="btn danger sm" on:click={() => vueActive.set("discovery")}><svg class="ic"><use href="#i-x"/></svg> Déconnecter</button>
          </div>
        </header>

        <div class="p6-facets" role="tablist" aria-label="Vue du NAS">
          <button class="p6-facet {mode==='owner' ? 'on' : ''}" data-facet="owner" role="tab" aria-selected={mode==='owner'} on:click={() => switchMode('owner')}>
            <span class="pf-ic"><svg class="ic"><use href="#i-shield"/></svg></span>
            <span><b>Mon NAS</b><small>Gérer visibilité et permissions</small></span>
          </button>
          <button class="p6-facet {mode==='remote' ? 'on' : ''}" data-facet="remote" role="tab" aria-selected={mode==='remote'} on:click={() => switchMode('remote')}>
            <span class="pf-ic"><svg class="ic"><use href="#i-folder"/></svg></span>
            <span><b>Vue distante</b><small>Parcourir les fichiers accessibles</small></span>
          </button>
          <span class="p6-facet-state" id="p6FacetState" data-vis={nasMode}>
            <span class="dot"></span><b>Connecté</b><span id="p6FacetStateTxt">{mode==='owner' ? `${visibleItems.length} élément${visibleItems.length>1?'s':''}` : (remotePerms.nas ? `${visibleItems.length} accessible${visibleItems.length>1?'s':''}` : 'Accès refusé')}</span>
          </span>
        </div>

        <div class="p6" id="p6Explorer">
          <aside class="p6-side">
            <div class="p6-storage">
              <div class="p6-storage-head">
                <span class="ficon folder"><svg class="ic"><use href="#i-disk"/></svg></span>
                <div><b>{mode === 'owner' ? 'Mon NAS' : 'NAS distant'}</b><span>{mode === 'owner' ? 'Espace personnel' : pair.nom}</span></div>
                <span class="badge ok" id="p6StorageBadge">{mode === 'owner' ? (nasMode==='hidden' ? 'Masqué' : 'En ligne') : (remotePerms.nas ? 'Connecté' : 'Refusé')}</span>
              </div>
              <div class="meter-labels"><span><b>{visibleItems.length}</b> élément{visibleItems.length>1?'s':''}</span><span>{entries.filter(x=>x.dossier).length} dossier(s)</span></div>
              <div class="meter"><i style="width:{Math.min(100, (entries.length ? (entries.filter(x=>!x.dossier).length/Math.max(entries.length,1))*100 : 0))}%"></i></div>
              <div class="p6-storage-foot">{mode === 'owner' ? 'Contrôle réel des éléments exposés' : 'Affichage des éléments réellement accessibles'}</div>
              {#if mode === 'owner'}
              <div class="p6-vis-quick" id="p6VisQuickRow">
                <svg class="ic" id="p6VisQuickIcon"><use href={nasMode==='hidden' ? '#i-eye-off' : '#i-eye'}/></svg>
                <div><b id="p6VisQuickTxt">{nasMode==='hidden' ? 'Masqué aux pairs' : 'Visible aux pairs'}</b><small id="p6VisQuickSub">{nasMode==='hidden' ? 'Aucun contenu renvoyé' : 'Éléments exposés uniquement'}</small></div>
                <label class="p6-switch" title="Masquer ou rendre visible">
                  <input type="checkbox" id="p6VisQuick" checked={nasMode!=='hidden'} on:change={(e)=>setNasMode(e.currentTarget.checked ? 'visible':'hidden')} aria-label="NAS visible sur le réseau">
                  <span></span>
                </label>
              </div>
              {/if}
            </div>

            <div>
              <div class="p6-side-title">Accès rapide</div>
              <button class="p6-link {kind==='all' ? 'on' : ''}" on:click={() => kind='all'}><span class="dot"></span> Tout <span class="n">{entries.length}</span></button>
              <button class="p6-link {kind==='folder' ? 'on' : ''}" on:click={() => kind='folder'}><span class="dot"></span> Dossiers <span class="n">{entries.filter(x=>x.dossier).length}</span></button>
              <button class="p6-link {kind==='file' ? 'on' : ''}" on:click={() => kind='file'}><span class="dot"></span> Fichiers <span class="n">{entries.filter(x=>!x.dossier).length}</span></button>
            </div>

            <div>
              <div class="p6-side-title">Arborescence</div>
              <div class="p6-tree">
                <div class="tr-row node" on:click={() => goTo('/')} role="button" tabindex="0" on:keydown={(e)=>e.key==='Enter'&&goTo('/')}>
                  <span class="tr-chev"><svg class="ic"><use href="#i-chevron-down"/></svg></span>
                  <svg class="ic ticon"><use href="#i-folder"/></svg>
                  <span class="tr-name">Racine</span><span class="tr-count">{entries.length}</span>
                </div>
                <div class="tr-kids">
                  {#each crumbs.slice(1) as c}
                    <div class="tr-row node {c.path === currentPath ? 'on' : ''}" on:click={() => goTo(c.path)} role="button" tabindex="0" on:keydown={(e)=>e.key==='Enter'&&goTo(c.path)}>
                      <span class="tr-chev"></span>
                      <svg class="ic ticon"><use href="#i-folder"/></svg>
                      <span class="tr-name">{c.label}</span>{#if c.path === currentPath}<span class="here">ICI</span>{/if}
                    </div>
                  {/each}
                  {#each entries.filter(x=>x.dossier).slice(0,8) as d}
                    <div class="tr-row" on:click={() => openDir(d.nom)} role="button" tabindex="0" on:keydown={(e)=>e.key==='Enter'&&openDir(d.nom)}>
                      <span class="tr-chev"></span>
                      <svg class="ic ticon"><use href="#i-folder"/></svg>
                      <span class="tr-name">{d.nom}</span>
                    </div>
                  {/each}
                </div>
              </div>
            </div>
          </aside>

          <section class="p6-center" id="p6Center">
            <div class="p6-toolbar">
              <button class="tb-nav" title="Dossier parent" on:click={goUp}><svg class="ic"><use href="#i-arrow-up"/></svg></button>
              <div class="crumbs">
                {#each crumbs as c, i}
                  {#if i>0}<span class="sep">/</span>{/if}
                  <button class:last={i===crumbs.length-1} on:click={() => goTo(c.path)}>{c.label}</button>
                {/each}
              </div>
              <button class="tb-nav" title="Rafraîchir" on:click={refresh}><svg class="ic"><use href="#i-refresh"/></svg></button>
              <div class="seg" id="p6View">
                <button class="on" data-view="list" title="Vue liste"><svg class="ic"><use href="#i-list"/></svg></button>
                <button data-view="gallery" title="Vue galerie"><svg class="ic"><use href="#i-grid"/></svg></button>
              </div>
              <label class="search"><svg class="ic"><use href="#i-search"/></svg><input id="p6Search" type="search" placeholder="Filtrer ce dossier…" aria-label="Rechercher dans le dossier" bind:value={query}></label>
              <button class="tb-nav p6-set-btn" id="p6SetBtn" title="Paramètres du NAS" aria-label="Paramètres du NAS" aria-expanded={!!showSettings} aria-controls="p6Settings" on:click={() => showSettings = showSettings ? '' : 'display'}>
                <svg class="ic"><use href="#i-settings"/></svg><span class="ping"></span>
              </button>
            </div>

            <div class="p6-settings" id="p6Settings" hidden={!showSettings}>
              <header class="p6-set-head">
                <svg class="ic"><use href="#i-settings"/></svg>
                <div><b>Paramètres du NAS</b><span>Affichage, navigation et visibilité · enregistrés sur cet appareil</span></div>
                <button class="p6-set-close" id="p6SetClose" title="Fermer les paramètres" aria-label="Fermer" on:click={() => showSettings=''}><svg class="ic"><use href="#i-x"/></svg></button>
              </header>

              <div class="p6-set-tabs" role="tablist" aria-label="Catégories de paramètres">
                <button class:on={showSettings==='display'} role="tab" aria-selected={showSettings==='display'} data-tab="display" on:click={() => showSettings='display'}>Affichage</button>
                <button class:on={showSettings==='navigation'} role="tab" aria-selected={showSettings==='navigation'} data-tab="navigation" on:click={() => showSettings='navigation'}>Navigation</button>
                <button class:on={showSettings==='partage'} role="tab" aria-selected={showSettings==='partage'} data-tab="partage" id="p6TabPartage" on:click={() => showSettings='partage'}>Partage</button>
              </div>

              <div class="p6-set-body" data-panel="display" role="tabpanel" hidden={showSettings !== "display"}>
                <label class="p6-set-row">
                  <span><b>Trier par</b><small>Le classement s’applique aux dossiers et aux fichiers.</small></span>
                  <select id="p6Sort" aria-label="Trier par">
                    <option value="date">Date</option>
                    <option value="name">Nom</option>
                    <option value="size">Taille</option>
                    <option value="type">Type</option>
                  </select>
                </label>
                <div class="p6-set-row">
                  <span><b>Ordre</b><small id="p6DirHint">Récent → ancien</small></span>
                  <div class="p6-seg" id="p6Dir" role="group" aria-label="Ordre de tri">
                    <button data-dir="asc" title="Croissant" aria-label="Croissant">↑</button>
                    <button data-dir="desc" title="Décroissant" aria-label="Décroissant">↓</button>
                  </div>
                </div>
                <label class="p6-set-row">
                  <span><b>Dossiers d’abord</b><small>Regrouper les dossiers en tête de la liste.</small></span>
                  <span class="p6-switch"><input type="checkbox" id="p6FoldersFirst"><span></span></span>
                </label>
                <label class="p6-set-row" id="p6HiddenRow">
                  <span><b>Fichiers cachés</b><small>Afficher les fichiers de cache et les fichiers temporaires.</small></span>
                  <span class="p6-switch"><input type="checkbox" id="p6Hidden"><span></span></span>
                </label>
                <div class="p6-set-row">
                  <span><b>Densité de la liste</b><small>Compacter les lignes pour voir plus d’éléments.</small></span>
                  <div class="p6-seg" id="p6Density" role="group" aria-label="Densité">
                    <button data-v="comfort">Confort</button>
                    <button data-v="compact">Compact</button>
                  </div>
                </div>
                <div class="p6-set-row">
                  <span><b>Taille des vignettes</b><small>Adapter la galerie à la taille de l’écran.</small></span>
                  <div class="p6-seg" id="p6Thumb" role="group" aria-label="Taille des vignettes">
                    <button data-v="s" title="Petites vignettes">S</button>
                    <button data-v="m" title="Vignettes moyennes">M</button>
                    <button data-v="l" title="Grandes vignettes">L</button>
                  </div>
                </div>
                <label class="p6-set-row">
                  <span><b>Animations</b><small>Transitions et micro-mouvements de l’interface.</small></span>
                  <span class="p6-switch"><input type="checkbox" id="p6Motion"><span></span></span>
                </label>
              </div>

              <div class="p6-set-body" data-panel="navigation" role="tabpanel" hidden={showSettings !== "navigation"}>
                <label class="p6-set-row">
                  <span><b>Panneau de détails</b><small>Afficher l’inspecteur à droite de la liste.</small></span>
                  <span class="p6-switch"><input type="checkbox" id="p6Inspector"><span></span></span>
                </label>
                <label class="p6-set-row">
                  <span><b>Aperçu au survol</b><small>Mettre à jour l’inspecteur sans cliquer.</small></span>
                  <span class="p6-switch"><input type="checkbox" id="p6Hover"><span></span></span>
                </label>
                <label class="p6-set-row">
                  <span><b>Afficher les extensions</b><small>Montrer ou masquer le suffixe des fichiers.</small></span>
                  <span class="p6-switch"><input type="checkbox" id="p6Ext"><span></span></span>
                </label>
                <label class="p6-set-row">
                  <span><b>Mémoriser la vue</b><small>Rouvrir le dossier en liste ou en galerie.</small></span>
                  <span class="p6-switch"><input type="checkbox" id="p6Remember"><span></span></span>
                </label>
                <label class="p6-set-row" id="p6DropSettingRow">
                  <span><b>Zone de dépôt</b><small>Garder le raccourci d’envoi sous la liste.</small></span>
                  <span class="p6-switch"><input type="checkbox" id="p6SetDrop"><span></span></span>
                </label>
              </div>

              <div class="p6-set-body" data-panel="partage" role="tabpanel" hidden={showSettings !== "partage"}>
                <div class="p6-set-row stack">
                  <span><b>Visibilité du NAS</b><small>Contrôle ce que les pairs reçoivent réellement (pas seulement ton affichage).</small></span>
                  <div class="p6-vis-opts" id="p6VisOpts" role="radiogroup" aria-label="Visibilité du NAS">
                    <button type="button" class:on={nasMode==='visible'} role="radio" aria-checked={nasMode==='visible'} data-vis="visible" on:click={() => setNasMode('visible')}>
                      <svg class="ic"><use href="#i-eye"/></svg>
                      <span><b>Visible</b><small>Les pairs autorisés reçoivent les éléments exposés</small></span>
                    </button>
                    <button type="button" class:on={nasMode==='authorized'} role="radio" aria-checked={nasMode==='authorized'} data-vis="authorized" on:click={() => setNasMode('authorized')}>
                      <svg class="ic"><use href="#i-shield"/></svg>
                      <span><b>Sur autorisation</b><small>Seuls les pairs autorisés reçoivent du contenu</small></span>
                    </button>
                    <button type="button" class:on={nasMode==='hidden'} role="radio" aria-checked={nasMode==='hidden'} data-vis="hidden" on:click={() => setNasMode('hidden')}>
                      <svg class="ic"><use href="#i-eye-off"/></svg>
                      <span><b>Masqué</b><small>Connecté, mais ne renvoie rien aux pairs</small></span>
                    </button>
                  </div>
                </div>
                <label class="p6-set-row">
                  <span><b>Permission accordée</b><small>Droit appliqué aux éléments exposés.</small></span>
                  <select id="p6PermSelectGlobal" aria-label="Permission accordée" style="height:28px;padding:0 8px;border-radius:8px;border:1px solid var(--border);background:#18181c;color:var(--text);font-size:10.5px" value={nasPerm} on:change={(e)=>setNasPerm(e.currentTarget.value)}>
                    <option value="rw">Lecture / écriture</option>
                    <option value="ro">Lecture seule</option>
                    <option value="none">Aucun accès</option>
                  </select>
                </label>
                <div class="p6-vis-note">
                  <svg class="ic"><use href="#i-info"/></svg>
                  <span id="p6VisNote"><b>{nasMode==='hidden' ? 'Masqué' : (nasMode==='authorized' ? 'Sur autorisation' : 'Visible')} :</b> {nasMode==='hidden' ? 'connecté, mais aucun contenu renvoyé.' : 'les éléments privés ne sont jamais renvoyés. Les éléments exposés dépendent aussi de la permission du pair.'}</span>
                </div>
              </div>

              <footer class="p6-set-foot">
                <span style="font-size:10px;color:var(--text-muted)">Paramètres appliqués en temps réel</span>
              </footer>
            </div>

            <div class="p6-vis-banner" id="p6VisBanner" hidden={!(mode==='owner' && nasMode==='hidden')}>
              <svg class="ic"><use href="#i-eye-off"/></svg>
              <div><b>Ce NAS ne renvoie rien aux pairs.</b><span>La connexion reste active, mais aucun contenu n’est exposé. Vos fichiers restent intacts et visibles pour vous.</span></div>
              <button class="btn primary sm" id="p6VisShow" on:click={() => setNasMode('visible')}><svg class="ic"><use href="#i-check"/></svg> Rendre visible</button>
            </div>

            <div class="p6-peer-banner" id="p6PeerBanner" hidden={mode!=='remote'}>
              <svg class="ic" id="p6PeerBannerIcon"><use href={remotePerms.nas ? '#i-folder' : '#i-eye-off'}/></svg>
              <div><b id="p6PeerBannerTitle">{remotePerms.nas ? 'Vue distante' : 'Accès NAS indisponible'}</b><span id="p6PeerBannerText">{remotePerms.nas ? 'Seuls les éléments exposés par le pair sont affichés. Les actions dépendent des permissions.' : 'Le pair a masqué son NAS ou n’a pas accordé l’accès. Aucun contenu n’est renvoyé.'}</span></div>
            </div>


            <div class="p6-chips" id="p6Chips" role="tablist" aria-label="Filtrer par type">
              <button class="p6-chip" class:on={kind==='all'} data-kind="all" on:click={() => kind='all'}><span class="dot"></span> Tout <span class="n">{entries.length}</span></button>
              <button class="p6-chip" class:on={kind==='folder'} data-kind="folder" on:click={() => kind='folder'}><span class="dot"></span> Dossiers <span class="n">{entries.filter(x=>x.dossier).length}</span></button>
              <button class="p6-chip" class:on={kind==='file'} data-kind="doc" on:click={() => kind='file'}><span class="dot"></span> Fichiers <span class="n">{entries.filter(x=>!x.dossier).length}</span></button>
            </div>

            <div class="p6-selbar">
              <label class="p6-count"><span id="p6Count"><b>{selected ? 1 : 0}</b> sélectionné</span></label>
              <div class="p6-bulk">
                {#if mode !== 'owner'}<button class="btn tiny" data-bulk="Téléchargement lancé" id="p6BulkDownload" disabled={!selectedItem || !remotePerms.nas} on:click={() => selectedItem && downloadItem(selectedItem)}><svg class="ic"><use href="#i-download"/></svg> Télécharger</button>{/if}
                <button class="btn tiny" disabled={!selectedItem || (mode!=='owner' && !remotePerms.nas)} on:click={() => selectedItem && renameItem(selectedItem)}><svg class="ic"><use href="#i-pencil"/></svg> Renommer</button>
                <button class="btn tiny" disabled={!selectedItem} on:click={() => copyPath()}><svg class="ic"><use href="#i-copy"/></svg> Copier</button>
                <button class="btn tiny danger" disabled={!selectedItem || (mode!=='owner' && !remotePerms.nas)} on:click={() => selectedItem && deleteItem(selectedItem)}><svg class="ic"><use href="#i-trash"/></svg> Supprimer</button>
              </div>
              <span class="spacer"></span>
              {#if mode==='remote'}<button class="btn sm" on:click={createFolder} disabled={!remotePerms.nas || $periphChemin === '/'}><svg class="ic"><use href="#i-folder-plus"/></svg> Nouveau dossier</button>{/if}
            </div>

                        <div class="p6-scroll" id="p6Scroll">
              <div class="p6-content" id="p6Content">
                <div class="thead p6-cols">
                  <span></span><span>Nom</span><span class="h-size">Taille</span><span class="h-kind">Type</span><span class="h-act">Actions</span>
                </div>
                <div id="p6Body">
                  {#if loading}
                    <div class="state"><div class="state-spinner"></div><span>Chargement…</span></div>
                  {:else if errorMsg}
                    <div class="state error">{errorMsg}</div>
                  {:else if visibleItems.length === 0}
                    <div class="p6-empty">
                      <svg class="ic"><use href="#i-search"/></svg>
                      <b>{mode === 'owner' ? 'Aucun élément' : 'Aucun fichier accessible'}</b>
                      <span>{mode === 'owner' ? (entries.length === 0 ? 'Ce dossier est vide.' : 'Aucun résultat pour ce filtre.') : 'Le pair ne partage rien avec vous, ou le NAS est masqué / non autorisé.'}</span>
                    </div>
                  {:else}
                    {#each visibleItems as it (it.chemin || it.nom)}
                      <div class="p6-row" class:selected={selected === (it.chemin||it.nom)} class:is-dir={it.dossier} on:click={() => selectItem(it)} on:dblclick={() => it.dossier && openDir(it.nom)} role="button" tabindex="0" on:keydown={(e)=>e.key==='Enter' && (it.dossier ? openDir(it.nom) : selectItem(it))}>
                        <label class="p6-check"><input type="checkbox" checked={selected === (it.chemin||it.nom)} on:click|stopPropagation={() => selectItem(it)} aria-label="Sélectionner" /></label>
                        <div class="p6-name">
                          <span class="ficon {it.dossier ? 'folder' : 'file'}"><svg class="ic"><use href={iconFor(it)}/></svg></span>
                          <div class="p6-name-txt">
                            <b>{it.nom}</b>
                            <small>{it.dossier ? 'Dossier' : formatSize(it.taille)}</small>
                          </div>
                          {#if mode==='owner'}
                            <span class="p6-share-pill" class:off={!isExposed(it)}>{isExposed(it) ? 'Exposé' : 'Privé'}</span>
                          {/if}
                        </div>
                        <span class="p6-size">{it.dossier ? '—' : formatSize(it.taille)}</span>
                        <span class="p6-date">{it.dossier ? 'Dossier' : 'Fichier'}</span>
                        <span class="p6-row-actions">
                          {#if mode !== 'owner'}
                            <button title="Télécharger" on:click|stopPropagation={() => downloadItem(it)} disabled={!remotePerms.nas}><svg class="ic"><use href="#i-download"/></svg></button>
                          {/if}
                          {#if mode==='owner' || remotePerms.nas}
                            <button title="Renommer" on:click|stopPropagation={() => renameItem(it)}><svg class="ic"><use href="#i-pencil"/></svg></button>
                            <button title="Supprimer" on:click|stopPropagation={() => deleteItem(it)}><svg class="ic"><use href="#i-trash"/></svg></button>
                          {/if}
                        </span>
                      </div>
                    {/each}
                  {/if}
                </div>
              </div>
            </div>
<div class="p6-drop" id="p6Drop" hidden={mode==='owner'}>
              <span class="dz-ic"><svg class="ic"><use href="#i-upload"/></svg></span>
              <div class="txt"><b>Dépose ici tes fichiers</b>Utilise les actions ci-dessus pour envoyer dans ce dossier distant.</div>
              <span class="spacer"></span>
              <button class="btn sm" on:click={envoyerFichiersVers} disabled={!remotePerms.nas || $periphChemin === '/'}>Parcourir…</button>
            </div>

            <footer class="statusbar">
              <span id="p6StatusCount">{visibleItems.length} élément{visibleItems.length>1?'s':''} · {mode === "owner" ? ownerPath : $periphChemin}</span>
              <span class="grow"></span>
              <span><svg class="ic" style="display:inline-block;width:11px;height:11px;vertical-align:-1px;margin-right:3px"><use href="#i-wifi"/></svg> Wi-Fi local · 42 Mo/s</span>
              <span>{mode === "owner" ? "Pilotage local" : "Vue distante"}</span>
            </footer>
          </section>

          <aside class="inspector">
            <div class="insp-head p6-insp-head">
              <span>Détails</span>
              <button class="p6-fav" id="p6Fav" title="Ajouter aux favoris"><svg class="ic"><use href="#i-star"/></svg></button>
            </div>
            <div class="insp-body">
              <div class="p6-preview" id="p6Preview">
                <span class="p6-pv-tag" id="p6PvTag">{selectedItem ? (selectedItem.dossier ? 'DIR' : (selectedItem.nom.includes('.') ? selectedItem.nom.split('.').pop().toUpperCase() : 'FICHIER')) : '—'}</span>
                <span class="p6-pv-name" id="p6PvName">{selectedItem ? selectedItem.nom : 'Aucune sélection'}</span>
              </div>

              <div class="p6-insp-name" id="p6InspName">{selectedItem ? selectedItem.nom : "Aucune sélection"}</div>
              <div class="p6-insp-sub" id="p6InspSub">{selectedItem ? (selectedItem.dossier ? "Dossier" : formatSize(selectedItem.taille)) : "Sélectionne un élément"}</div>

              <div class="p6-actions">
                {#if mode !== 'owner'}<button class="btn primary sm" id="p6ActDownload" disabled={!selectedItem || !remotePerms.nas} on:click={() => selectedItem && downloadItem(selectedItem)}><svg class="ic"><use href="#i-download"/></svg> Télécharger</button>{/if}
                <button class="btn sm" disabled={!selectedItem} on:click={() => selectedItem && (selectedItem.dossier ? openDir(selectedItem.nom) : null)}><svg class="ic"><use href="#i-external"/></svg> Ouvrir</button>
                <button class="btn sm" disabled={!selectedItem || (mode!=='owner' && !remotePerms.nas)} on:click={() => selectedItem && renameItem(selectedItem)}><svg class="ic"><use href="#i-pencil"/></svg> Renommer</button>
                <button class="btn sm" disabled={!selectedItem} on:click={copyPath}><svg class="ic"><use href="#i-copy"/></svg> Copier</button>
                {#if mode !== 'owner'}<button class="btn sm" disabled={!selectedItem || !remotePerms.nas || $periphChemin === '/'} on:click={envoyerFichiersVers}><svg class="ic"><use href="#i-send"/></svg> Envoyer</button>{/if}
                <button class="btn danger sm" disabled={!selectedItem || (mode!=='owner' && !remotePerms.nas)} on:click={() => selectedItem && deleteItem(selectedItem)}><svg class="ic"><use href="#i-trash"/></svg> Supprimer</button>
              </div>

              <div class="insp-block" style="margin-top:18px" id="p6OwnerExposure" hidden={mode!=='owner'}>
                <div class="insp-label">Partage</div>
                <label class="p6-set-row" style="border:0;padding:0;min-height:0">
                  <span><b id="p6InspShareTxt">{selectedItem ? (isExposed(selectedItem) ? 'Exposé' : 'Privé') : '—'}</b><small id="p6InspShareSub">{selectedItem ? (isExposed(selectedItem) ? 'Visible pour le pair (selon permission).' : 'Non renvoyé au pair.') : 'Sélectionne un élément.'}</small></span>
                  <span class="p6-switch"><input type="checkbox" id="p6InspShare" checked={selectedItem ? isExposed(selectedItem) : false} disabled={!selectedItem} on:change={() => selectedItem && toggleExpose(selectedItem)} aria-label="Exposer cet élément"><span></span></span>
                </label>
                <div class="p6-set-row" style="border:0;padding:10px 0 0;min-height:0">
                  <span><b>Permission</b><small>Droit accordé sur les éléments exposés.</small></span>
                  <select id="p6PermSelect" aria-label="Permission" style="height:28px;padding:0 8px;border-radius:8px;border:1px solid var(--border);background:#18181c;color:var(--text);font-size:10.5px" value={nasPerm} on:change={(e)=>setNasPerm(e.currentTarget.value)}>
                    <option value="rw">Lecture / écriture</option>
                    <option value="ro">Lecture seule</option>
                    <option value="none">Aucun accès</option>
                  </select>
                </div>
              </div>

              <div class="insp-block" style="margin-top:18px" id="p6RemoteRights" hidden={mode!=='remote'}>
                <div class="insp-label">Droits d’accès</div>
                <div class="p6-shared"><span class="av o">V</span> Vous <span class="role" id="p6RemoteRole">{remotePerms.nas ? 'Accès accordé' : 'Aucun accès'}</span></div>
                <div class="p6-tip" style="margin-top:10px;padding:0;border:0;background:transparent">
                  <svg class="ic"><use href="#i-info"/></svg>
                  <span id="p6RemoteRightsNote">Seuls les éléments exposés par le pair sont visibles. Masqué = rien renvoyé.</span>
                </div>
                <div class="p6-remote-actions-note" id="p6RemoteActionsNote" style="margin-top:10px;font-size:9.5px;color:var(--text-muted);line-height:1.45">
                  Les actions disponibles dépendent de la permission accordée.
                </div>
              </div>

              <div class="insp-block" style="margin-top:18px">
                <div class="insp-label">Informations</div>
                <div class="kv"><span>Type</span><b id="p6InspType">{selectedItem ? (selectedItem.dossier ? "Dossier" : "Fichier") : "—"}</b></div>
                <div class="kv"><span>Taille</span><b id="p6InspSize">{selectedItem ? (selectedItem.dossier ? "—" : formatSize(selectedItem.taille)) : "—"}</b></div>
                <div class="kv"><span>Modifié</span><b id="p6InspDate">—</b></div>
                <div class="kv"><span>Propriétaire</span><b>Vous</b></div>
                <div class="kv"><span>Chemin</span><b class="mono" id="p6InspPath">{selectedItem ? (selectedItem.chemin || (currentPath === "/" ? "/" + selectedItem.nom : currentPath + "/" + selectedItem.nom)) : currentPath}</b></div>
              </div>

              <div class="insp-block" id="p6OwnerSharedWith" hidden={mode!=='owner'}>
                <div class="insp-label">Partagé avec</div>
                <div class="p6-shared"><span class="av l">{pair.initiale}</span> {pair.nom} <span class="role">{mesPerms.nas ? 'Autorisé' : 'Aucun accès'}</span></div>
                <div class="p6-shared"><span class="av o">M</span> Moi <span class="role" id="p6OwnerYouRole">Propriétaire</span></div>
              </div>

              <div class="insp-block">
                <div class="insp-label">Activité</div>
                <div class="p6-log-item"><span class="dot"></span><div><b>État</b><span>{mode === 'owner' ? 'Pilotage local' : 'Données distantes réelles'}</span></div></div>
              </div>

              <div class="p6-tip">
                <svg class="ic"><use href="#i-info"/></svg>
                <span><b>Astuce.</b> Glisse un dossier dans la page : tu choisis précisément quels fichiers envoyer.</span>
              </div>
            </div>
          </aside>
        </div>

      </div>
  </div>
</div>

<style>
/* FastShare — base commune aux maquettes de la page NAS.
   Reprend les variables et les codes visuels de fastshare-app/src/app.css. */

.nas-maquette {
  --bg: #0a0a0a;
  --bg-rail: #141416;
  --bg-side: rgba(22, 22, 24, 0.96);
  --bg-panel: #111;
  --bg-elev: #161616;
  --bg-hover: #1a1a1a;
  --border: #232323;
  --border-strong: #2e2e2e;
  --text: #e8e8e8;
  --text-dim: #8a8a8a;
  --text-faint: #555;
  --accent: #4dd0e1;
  --accent-dim: #2b7a85;
  --success: #66bb6a;
  --warning: #ffa726;
  --error: #ef5350;
  --magenta: #ce93d8;
  --font: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif;
  --mono: "SF Mono", ui-monospace, Monaco, "Cascadia Code", monospace;
  --radius: 10px;
}

* { box-sizing: border-box; }
.nas-maquette { height: 100%; }
 .nas-maquette {
  margin: 0;
  background: var(--bg);
  color: var(--text);
  font-family: var(--font);
  font-size: 14px;
  overflow: auto;
  -webkit-font-smoothing: antialiased;
  height: 100%;
  min-height: 0;
}
button, input, select { font: inherit; color: inherit; }
button { cursor: pointer; }
a { color: inherit; text-decoration: none; }
::selection { background: rgba(77, 208, 225, 0.25); }
::-webkit-scrollbar { width: 10px; height: 10px; }
::-webkit-scrollbar-track { background: transparent; }
::-webkit-scrollbar-thumb {
  background: #28282b;
  border-radius: 99px;
  border: 3px solid transparent;
  background-clip: content-box;
}
::-webkit-scrollbar-thumb:hover { background: #38383c; background-clip: content-box; }

.sprite { position: absolute; width: 0; height: 0; overflow: hidden; }
.ic {
  width: 16px;
  height: 16px;
  display: block;
  flex: none;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.8;
  stroke-linecap: round;
  stroke-linejoin: round;
}

/* ───────────── Coquille application ───────────── */

.app {
  height: 100vh;
  min-width: 1020px;
  display: grid;
  grid-template-rows: 58px minmax(0, 1fr);
  background: var(--bg);
}

.top {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 18px;
  padding: 0 16px 0 18px;
  background: #0f0f11;
  border-bottom: 1px solid var(--border);
}
.brand {
  display: flex;
  align-items: center;
  gap: 8px;
  font-weight: 650;
  letter-spacing: -0.2px;
  white-space: nowrap;
}
.brand .logo {
  width: 26px;
  height: 26px;
  border-radius: 8px;
  display: grid;
  place-items: center;
  color: #071315;
  background: linear-gradient(135deg, var(--accent), #7fe3ee);
  font-size: 14px;
}
.brand-sub {
  color: var(--text-faint);
  font-weight: 500;
  font-size: 12px;
  border-left: 1px solid var(--border-strong);
  padding-left: 10px;
  margin-left: 2px;
}
.top-status {
  display: flex;
  align-items: center;
  gap: 9px;
  min-width: 0;
  color: var(--text-dim);
  font-size: 12px;
  white-space: nowrap;
}
.live-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--success);
  box-shadow: 0 0 0 3px rgba(102, 187, 106, 0.12);
  flex: none;
}
.top-sep { width: 1px; height: 16px; background: var(--border-strong); }
.top-server { display: inline-flex; align-items: center; gap: 5px; color: var(--text-faint); font-family: var(--mono); font-size: 11px; }
.top-right { margin-left: auto; display: flex; align-items: center; gap: 10px; }
.peer-pill {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  height: 28px;
  padding: 0 10px;
  border: 1px solid var(--border);
  border-radius: 99px;
  background: var(--bg-elev);
  color: var(--text-dim);
  font-size: 11.5px;
  white-space: nowrap;
}
.avatar-top {
  width: 28px;
  height: 28px;
  border-radius: 50%;
  display: grid;
  place-items: center;
  background: #2b7a85;
  color: var(--accent);
  font-size: 11px;
  font-weight: 700;
}
.icon-btn {
  width: 30px;
  height: 30px;
  border: 1px solid transparent;
  border-radius: 7px;
  background: transparent;
  color: var(--text-dim);
  display: grid;
  place-items: center;
  position: relative;
  transition: background 0.15s, color 0.15s, border-color 0.15s;
}
.icon-btn:hover { background: var(--bg-hover); border-color: var(--border); color: var(--text); }
.bell-badge {
  position: absolute;
  top: -2px;
  right: -2px;
  min-width: 14px;
  height: 14px;
  padding: 0 3px;
  border-radius: 99px;
  background: var(--error);
  color: #fff;
  font-size: 9px;
  font-weight: 700;
  display: grid;
  place-items: center;
  border: 2px solid #0f0f11;
}

.body { display: flex; min-height: 0; }
.rail {
  width: 76px;
  flex: none;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 5px;
  padding: 12px 0;
  background: var(--bg-rail);
  border-right: 1px solid var(--border);
}
.rail .spacer { flex: 1; }
.rail button {
  position: relative;
  width: 44px;
  height: 44px;
  border: 1px solid transparent;
  border-radius: 11px;
  background: transparent;
  color: var(--text-faint);
  display: grid;
  place-items: center;
  transition: background 0.15s, color 0.15s, border-color 0.15s;
}
.rail button .ic { width: 19px; height: 19px; }
.rail button:hover { background: var(--bg-hover); color: var(--text-dim); }
.rail button.on { background: rgba(77, 208, 225, 0.1); color: var(--accent); border-color: rgba(77, 208, 225, 0.2); }
.rail button.on::before {
  content: "";
  position: absolute;
  left: -17px;
  top: 11px;
  bottom: 11px;
  width: 2px;
  border-radius: 2px;
  background: var(--accent);
}

.main { flex: 1; min-width: 0; min-height: 0; padding: 10px; display: flex; }
.page {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--bg-panel);
  border: 1px solid var(--border);
  border-radius: 15px;
  overflow: hidden;
}

/* ───────────── En-tête de page ───────────── */

.crumb {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 14px;
  border-bottom: 1px solid var(--border);
  background: #0e0e10;
  color: var(--text-dim);
  font-size: 12px;
  flex: none;
}
.crumb .back {
  width: 26px;
  height: 26px;
  border-radius: 6px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--text-dim);
  display: grid;
  place-items: center;
  margin-right: 2px;
}
.crumb .back:hover { background: var(--bg-hover); border-color: var(--border); color: var(--text); }
.crumb .sep { color: var(--text-faint); }
.crumb b { color: var(--text); font-weight: 600; }
.crumb .ctx { color: var(--text-faint); }

.pairbar {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px 16px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
  flex-wrap: wrap;
  flex: none;
}
.pair-av {
  width: 38px;
  height: 38px;
  border-radius: 50%;
  display: grid;
  place-items: center;
  font-size: 14px;
  font-weight: 700;
  background: #2b7a85;
  color: var(--accent);
  flex: none;
}
.pair-name { display: flex; align-items: center; gap: 8px; font-weight: 600; letter-spacing: -0.1px; }
.pair-meta { margin-top: 2px; color: var(--text-faint); font-size: 11.5px; }
.online {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 1px 7px;
  border: 1px solid rgba(102, 187, 106, 0.28);
  border-radius: 99px;
  background: rgba(102, 187, 106, 0.08);
  color: var(--success);
  font-size: 10px;
  font-weight: 600;
  letter-spacing: 0.2px;
}
.online::before { content: ""; width: 5px; height: 5px; border-radius: 50%; background: currentColor; }
.pills {
  margin-left: auto;
  display: flex;
  gap: 3px;
  padding: 3px;
  border: 1px solid var(--border);
  border-radius: 9px;
  background: var(--bg-elev);
}
.pills button {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0 10px;
  border: 1px solid transparent;
  border-radius: 6px;
  background: transparent;
  color: var(--text-faint);
  font-size: 11.5px;
  white-space: nowrap;
}
.pills button:hover { color: var(--text-dim); background: var(--bg-hover); }
.pills button.on { background: rgba(77, 208, 225, 0.12); border-color: rgba(77, 208, 225, 0.2); color: var(--accent); }
.pair-actions { display: flex; align-items: center; gap: 8px; }

/* ───────────── Contrôles ───────────── */

.btn {
  height: 30px;
  padding: 0 12px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  border: 1px solid var(--border-strong);
  border-radius: 7px;
  background: var(--bg-elev);
  color: var(--text-dim);
  font-size: 12px;
  white-space: nowrap;
  transition: background 0.15s, color 0.15s, border-color 0.15s;
}
.btn .ic { width: 14px; height: 14px; }
.btn:hover { background: var(--bg-hover); color: var(--text); border-color: #3a3a3e; }
.btn.primary {
  background: var(--accent);
  border-color: var(--accent);
  color: #071315;
  font-weight: 650;
}
.btn.primary:hover { background: #6adbe9; border-color: #6adbe9; }
.btn.ghost { background: transparent; border-color: var(--border); }
.btn.danger { color: var(--error); background: rgba(239, 83, 80, 0.07); border-color: rgba(239, 83, 80, 0.24); }
.btn.danger:hover { background: rgba(239, 83, 80, 0.15); border-color: rgba(239, 83, 80, 0.45); color: #ff7b78; }
.btn.sm { height: 28px; padding: 0 10px; font-size: 11.5px; }
.btn.tiny { height: 25px; padding: 0 8px; font-size: 11px; border-radius: 6px; }
.btn:disabled { opacity: 0.4; cursor: not-allowed; }

.seg {
  display: inline-flex;
  gap: 2px;
  padding: 2px;
  border: 1px solid var(--border);
  border-radius: 7px;
  background: var(--bg-elev);
}
.seg button {
  height: 24px;
  padding: 0 8px;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: var(--text-faint);
  font-size: 11px;
}
.seg button .ic { width: 13px; height: 13px; }
.seg button:hover { color: var(--text-dim); }
.seg button.on { background: var(--bg-hover); color: var(--text); box-shadow: 0 0 0 1px var(--border-strong) inset; }

.search {
  display: flex;
  align-items: center;
  gap: 7px;
  height: 30px;
  padding: 0 10px;
  border: 1px solid var(--border);
  border-radius: 7px;
  background: var(--bg-elev);
  color: var(--text-faint);
  min-width: 0;
}
.search:focus-within { border-color: var(--accent-dim); box-shadow: 0 0 0 2px rgba(77, 208, 225, 0.08); }
.search input {
  width: 100%;
  min-width: 60px;
  border: 0;
  outline: 0;
  background: transparent;
  color: var(--text);
  font-size: 12px;
}
.search input::placeholder { color: var(--text-faint); }

.badge {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 7px;
  border-radius: 99px;
  background: var(--bg-elev);
  border: 1px solid var(--border);
  color: var(--text-dim);
  font-size: 10px;
  font-weight: 600;
  white-space: nowrap;
}
.badge.accent { color: var(--accent); background: rgba(77, 208, 225, 0.09); border-color: rgba(77, 208, 225, 0.2); }
.badge.ok { color: var(--success); background: rgba(102, 187, 106, 0.08); border-color: rgba(102, 187, 106, 0.2); }
.badge.warn { color: var(--warning); background: rgba(255, 167, 38, 0.08); border-color: rgba(255, 167, 38, 0.2); }

.mono { font-family: var(--mono); }
.dim { color: var(--text-dim); }
.faint { color: var(--text-faint); }
.spacer { flex: 1; }
.nowrap { white-space: nowrap; }

/* ───────────── Fichiers ───────────── */

.ficon {
  width: 30px;
  height: 30px;
  border-radius: 8px;
  display: grid;
  place-items: center;
  flex: none;
  border: 1px solid var(--border);
  background: var(--bg-elev);
  color: var(--text-dim);
}
.ficon .ic { width: 15px; height: 15px; }
.ficon.folder { color: #ffca6b; background: rgba(255, 167, 38, 0.08); border-color: rgba(255, 167, 38, 0.18); }
.ficon.image { color: var(--magenta); background: rgba(206, 147, 216, 0.08); border-color: rgba(206, 147, 216, 0.18); }
.ficon.video { color: #f48fb1; background: rgba(244, 143, 177, 0.08); border-color: rgba(244, 143, 177, 0.18); }
.ficon.doc { color: #90caf9; background: rgba(144, 202, 249, 0.08); border-color: rgba(144, 202, 249, 0.18); }
.ficon.zip { color: var(--warning); background: rgba(255, 167, 38, 0.08); border-color: rgba(255, 167, 38, 0.18); }
.ficon.code { color: var(--success); background: rgba(102, 187, 106, 0.08); border-color: rgba(102, 187, 106, 0.18); }
.ficon.audio { color: #b39ddb; background: rgba(179, 157, 219, 0.08); border-color: rgba(179, 157, 219, 0.18); }

.fname { min-width: 0; display: flex; flex-direction: column; gap: 1px; }
.fname b { font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.fname span { color: var(--text-faint); font-size: 10.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.fsize, .fdate { color: var(--text-faint); font-family: var(--mono); font-size: 10.5px; white-space: nowrap; }

.thead, .trow { display: grid; align-items: center; gap: 10px; padding: 0 14px; }
.thead {
  height: 31px;
  position: sticky;
  top: 0;
  z-index: 2;
  background: var(--bg-panel);
  border-bottom: 1px solid var(--border);
  color: var(--text-faint);
  font-size: 9.5px;
  font-weight: 650;
  text-transform: uppercase;
  letter-spacing: 0.55px;
}
.trow {
  min-height: 44px;
  border-bottom: 1px solid rgba(35, 35, 35, 0.65);
  font-size: 12.5px;
  transition: background 0.1s;
}
.trow:hover { background: var(--bg-hover); }
.trow.sel { background: rgba(77, 208, 225, 0.07); box-shadow: inset 2px 0 0 var(--accent); }
.trow .name-cell { display: flex; align-items: center; gap: 10px; min-width: 0; }

input[type="checkbox"] { accent-color: var(--accent); width: 14px; height: 14px; cursor: pointer; }
input[type="radio"] { accent-color: var(--accent); }

.row-actions { display: flex; align-items: center; justify-content: flex-end; gap: 2px; opacity: 0; transition: opacity 0.12s; }
.trow:hover .row-actions, .trow.sel .row-actions { opacity: 1; }
.row-actions button {
  width: 26px;
  height: 26px;
  display: grid;
  place-items: center;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--text-faint);
}
.row-actions button .ic { width: 14px; height: 14px; }
.row-actions button:hover { background: rgba(77, 208, 225, 0.12); color: var(--accent); }
.row-actions button.danger:hover { background: rgba(239, 83, 80, 0.12); color: var(--error); }

.meter { height: 6px; border-radius: 99px; background: var(--bg-elev); overflow: hidden; }
.meter > i { display: block; height: 100%; border-radius: inherit; background: linear-gradient(90deg, var(--accent-dim), var(--accent)); }
.meter.warn > i { background: linear-gradient(90deg, #b26b12, var(--warning)); }

.statusbar {
  flex: none;
  height: 32px;
  padding: 0 14px;
  display: flex;
  align-items: center;
  gap: 14px;
  border-top: 1px solid var(--border);
  background: #0e0e10;
  color: var(--text-faint);
  font-size: 10.5px;
}
.statusbar .grow { flex: 1; }

.toolbar {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 9px 12px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
}
.tb-nav {
  width: 28px;
  height: 28px;
  flex: none;
  display: grid;
  place-items: center;
  border: 1px solid transparent;
  border-radius: 6px;
  background: transparent;
  color: var(--text-dim);
}
.tb-nav:hover { background: var(--bg-hover); border-color: var(--border); color: var(--accent); }
.tb-nav:disabled { opacity: 0.3; cursor: not-allowed; }
.crumbs {
  flex: 1;
  min-width: 0;
  height: 30px;
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 0 7px;
  border: 1px solid var(--border);
  border-radius: 7px;
  background: var(--bg-elev);
  overflow: hidden;
}
.crumbs button {
  border: 0;
  background: transparent;
  color: var(--text-dim);
  padding: 3px 6px;
  border-radius: 5px;
  font-size: 11.5px;
  font-family: var(--mono);
  white-space: nowrap;
}
.crumbs button:hover { background: var(--bg-hover); color: var(--accent); }
.crumbs button.last { color: var(--text); font-weight: 600; }
.crumbs .sep { color: var(--text-faint); font-size: 10px; }

/* ───────────── Inspecteur ───────────── */

.inspector {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  border-left: 1px solid var(--border);
  background: #0e0e10;
}
.insp-head {
  flex: none;
  height: 38px;
  padding: 0 14px;
  display: flex;
  align-items: center;
  gap: 8px;
  border-bottom: 1px solid var(--border);
  color: var(--text-dim);
  font-size: 10px;
  font-weight: 650;
  text-transform: uppercase;
  letter-spacing: 0.55px;
}
.insp-body { flex: 1; min-height: 0; overflow: auto; padding: 14px; }
.insp-block { margin-bottom: 18px; }
.insp-label {
  margin-bottom: 8px;
  color: var(--text-faint);
  font-size: 9.5px;
  font-weight: 650;
  text-transform: uppercase;
  letter-spacing: 0.55px;
}
.kv { display: flex; justify-content: space-between; gap: 10px; padding: 4px 0; font-size: 11.5px; }
.kv span { color: var(--text-faint); }
.kv b { font-weight: 500; color: var(--text-dim); text-align: right; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

.empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 40px 20px;
  color: var(--text-faint);
  text-align: center;
  font-size: 12px;
}
.empty .ic { width: 34px; height: 34px; opacity: 0.3; }

.dropzone {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 16px 18px;
  border: 1px dashed var(--border-strong);
  border-radius: 11px;
  background: rgba(77, 208, 225, 0.025);
}
.dropzone .dz-ic {
  width: 38px;
  height: 38px;
  border-radius: 10px;
  display: grid;
  place-items: center;
  background: rgba(77, 208, 225, 0.1);
  color: var(--accent);
  flex: none;
}
.dropzone b { display: block; font-size: 12.5px; font-weight: 600; }
.dropzone span { display: block; margin-top: 2px; color: var(--text-faint); font-size: 11px; }
.dropzone:hover { border-color: var(--accent-dim); background: rgba(77, 208, 225, 0.045); }

/* ───────────── Responsive ───────────── */

@media (max-width: 1180px) {
  .app { min-width: 880px; }
  .rail { width: 66px; }
  .top-status { display: none; }
}
@media (max-width: 900px) {
  .app { min-width: 0; }
  .rail { display: none; }
  .pills span { display: none; }
}



  /* Fusion retenue : structure Explorateur (1) + lecture visuelle Galerie (3).
     Pro dans la hiérarchie, ludique dans les micro-interactions. */
  .p6 { min-width:0; flex: 1; min-height: 0; display: grid; grid-template-columns: 228px minmax(0, 1fr) 292px; }
  .p6[hidden] { display: none; }

  /* ── Facettes : mon NAS / vue du pair ── */
  .p6-facets {
    flex: none; display: flex; align-items: center; gap: 6px;
    padding: 7px 11px; border-bottom: 1px solid var(--border);
    background: linear-gradient(180deg, #121215, #0f0f11);
  }
  .p6-facet {
    display: flex; align-items: center; gap: 8px; height: 38px; padding: 0 11px 0 8px;
    border: 1px solid transparent; border-radius: 9px; background: transparent;
    color: var(--text-faint); text-align: left;
    transition: background .15s, border-color .15s, color .15s;
  }
  .p6-facet .pf-ic {
    width: 25px; height: 25px; flex: none; display: grid; place-items: center;
    border-radius: 7px; background: #1a1a1e; color: var(--text-faint);
    border: 1px solid #232327; transition: background .15s, color .15s, border-color .15s;
  }
  .p6-facet .pf-ic .ic { width: 13px; height: 13px; }
  .p6-facet b { display: block; color: var(--text-dim); font-size: 11.5px; font-weight: 600; }
  .p6-facet small { display: block; margin-top: 1px; color: var(--text-faint); font-size: 9px; }
  .p6-facet:hover { background: var(--bg-hover); }
  .p6-facet:hover .pf-ic { color: var(--text-dim); }
  .p6-facet.on { border-color: rgba(77, 208, 225, .22); background: rgba(77, 208, 225, .055); }
  .p6-facet.on .pf-ic { background: rgba(77, 208, 225, .12); border-color: rgba(77, 208, 225, .22); color: var(--accent); }
  .p6-facet.on b { color: var(--accent); }
  .p6-facet.on small { color: rgba(77, 208, 225, .58); }
  .pf-badge {
    margin-left: 2px; display: inline-flex; align-items: center; height: 17px; padding: 0 6px;
    border-radius: 99px; background: #242429; color: var(--text-faint);
    font-size: 8.5px; font-weight: 650; letter-spacing: .1px;
  }
  .p6-facet.on .pf-badge { background: rgba(77, 208, 225, .12); color: var(--accent); }
  .p6-facet-state {
    margin-left: auto; display: flex; align-items: center; gap: 6px;
    color: var(--text-faint); font-size: 10px; white-space: nowrap;
  }
  .p6-facet-state .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--success); box-shadow: 0 0 0 2px rgba(102, 187, 106, .12); }
  .p6-facet-state b { color: var(--text-dim); font-weight: 500; }
  .p6-facet-state[data-vis="hidden"] .dot { background: #ffca6b; box-shadow: 0 0 0 2px rgba(255, 167, 38, .13); }
  .p6-facet-state[data-vis="hidden"] b { color: #ffca6b; }

  /* ── Colonne gauche ── */
  .p6-side {
    min-width: 0; min-height: 0; display: flex; flex-direction: column; gap: 15px;
    padding: 13px; overflow: auto; border-right: 1px solid var(--border); background: #0e0e10;
  }
  .p6-storage {
    padding: 12px; border: 1px solid var(--border); border-radius: 11px;
    background: linear-gradient(150deg, rgba(77, 208, 225, .09), rgba(77, 208, 225, 0) 60%), var(--bg-elev);
  }
  .p6-storage-head { display: flex; align-items: center; gap: 8px; margin-bottom: 11px; min-width: 0; }
  .p6-storage-head .ficon { width: 30px; height: 30px; border-radius: 8px; flex: none; }
  .p6-storage-head > div { min-width: 0; flex: 1; }
  .p6-storage-head b { display: block; font-size: 12.5px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .p6-storage-head span { display: block; margin-top: 1px; color: var(--text-faint); font-size: 10px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .p6-storage-head .badge { margin-left: auto; flex: none; }
  .p6-storage .meter-labels { display: flex; justify-content: space-between; margin-bottom: 6px; font-size: 10px; color: var(--text-faint); }
  .p6-storage .meter-labels b { color: var(--text-dim); font-weight: 600; }
  .p6-storage-foot { margin-top: 7px; color: var(--text-faint); font-size: 9.5px; font-family: var(--mono); }

  .p6-side-title {
    display: flex; align-items: center; justify-content: space-between; gap: 8px;
    margin-bottom: 6px; color: var(--text-faint); font-size: 9.5px; font-weight: 650;
    text-transform: uppercase; letter-spacing: .6px;
  }
  .p6-side-title button { width: 20px; height: 20px; border: 0; border-radius: 5px; background: transparent; color: var(--text-faint); display: grid; place-items: center; }
  .p6-side-title button:hover { background: var(--bg-hover); color: var(--accent); }
  .p6-side-title .ic { width: 12px; height: 12px; }

  .p6-link {
    width: 100%; height: 29px; padding: 0 8px; display: flex; align-items: center; gap: 8px;
    border: 1px solid transparent; border-radius: 6px; background: transparent;
    color: var(--text-dim); font-size: 11.5px; text-align: left; transition: background .14s, color .14s, transform .14s;
  }
  .p6-link .ic { width: 14px; height: 14px; color: var(--text-faint); }
  .p6-link:hover { background: var(--bg-hover); color: var(--text); transform: translateX(2px); }
  .p6-link.on { background: rgba(77, 208, 225, .09); border-color: rgba(77, 208, 225, .16); color: var(--accent); }
  .p6-link.on .ic { color: var(--accent); }
  .p6-link .n { margin-left: auto; color: var(--text-faint); font-size: 9px; font-family: var(--mono); }
  .p6-link .dot { width: 7px; height: 7px; border-radius: 50%; flex: none; }
  .p6-link[data-c="folder"] .dot { background: #ffca6b; }
  .p6-link[data-c="image"] .dot { background: var(--magenta); }
  .p6-link[data-c="archive"] .dot { background: var(--warning); }
  .p6-link[data-c="video"] .dot { background: #f48fb1; }

  .p6-tree { font-size: 11.5px; }
  .tr-row {
    min-height: 27px; display: flex; align-items: center; gap: 6px; padding: 2px 6px;
    border-radius: 5px; color: var(--text-dim); cursor: default; transition: background .12s, color .12s;
  }
  .tr-row:hover { background: var(--bg-hover); color: var(--text); }
  .tr-row.on { color: var(--accent); background: rgba(77, 208, 225, .07); }
  .tr-row .tr-chev { width: 13px; height: 13px; display: grid; place-items: center; color: var(--text-faint); flex: none; }
  .tr-row .tr-chev .ic { width: 11px; height: 11px; transition: transform .18s; }
  .tr-row .ticon { width: 14px; height: 14px; color: #ffca6b; opacity: .85; flex: none; }
  .tr-row .tr-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tr-row .tr-count { margin-left: auto; color: var(--text-faint); font-size: 9px; font-family: var(--mono); }
  .tr-row.node { font-weight: 500; color: var(--text); }
  .tr-row.node.on { color: var(--accent); }
  .tr-row .here { margin-left: auto; padding: 1px 5px; border-radius: 99px; background: rgba(77, 208, 225, .12); color: var(--accent); font-size: 8px; font-weight: 700; letter-spacing: .3px; }
  .tr-kids { margin-left: 9px; padding-left: 8px; border-left: 1px solid #1e1e21; }
  .tr-kids.closed { display: none; }
  .tr-kids .tr-kids { margin-left: 7px; }

  .p6-side-note {
    margin-top: auto; display: flex; gap: 8px; padding: 10px;
    border: 1px solid rgba(77, 208, 225, .14); border-radius: 8px;
    background: rgba(77, 208, 225, .035); color: var(--text-faint); font-size: 10px; line-height: 1.5;
  }
  .p6-side-note .ic { width: 13px; height: 13px; color: var(--accent); margin-top: 1px; }
  .p6-side-note b { color: var(--text-dim); font-weight: 600; }

  /* ── Colonne centrale ── */
  .p6-center { position: relative; min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  .p6-toolbar { flex: none; display: flex; align-items: center; gap: 7px; padding: 8px 11px; border-bottom: 1px solid var(--border); }
  .p6-toolbar .search { width: 168px; flex: none; }
  .p6-toolbar .seg button { padding: 0 7px; }
  .p6-set-btn.on { color: var(--accent); background: rgba(77, 208, 225, .1); border-color: rgba(77, 208, 225, .22); }
  .p6-set-btn .ping {
    position: absolute; top: 4px; right: 4px; width: 5px; height: 5px; border-radius: 50%;
    background: var(--accent); opacity: 0; transition: opacity .15s;
  }
  .p6-set-btn.dirty .ping { opacity: 1; }

  /* Panneau de paramètres d’affichage */
  .p6-settings {
    position: absolute; z-index: 26; top: 54px; right: 11px; width: 304px;
    display: flex; flex-direction: column; max-height: calc(100% - 62px);
    border: 1px solid var(--border-strong); border-radius: 12px; background: #141416;
    box-shadow: 0 28px 64px -28px #000, 0 0 0 1px rgba(0, 0, 0, .35);
    overflow: hidden; animation: setIn .16s ease-out;
  }
  .p6-set-head {
    display: flex; align-items: flex-start; gap: 9px; padding: 12px 12px 10px;
    border-bottom: 1px solid var(--border);
    background: linear-gradient(150deg, rgba(77, 208, 225, .075), transparent 65%);
  }
  .p6-set-head > .ic { width: 15px; height: 15px; color: var(--accent); margin-top: 2px; flex: none; }
  .p6-set-head b { display: block; font-size: 12.5px; font-weight: 600; }
  .p6-set-head span { display: block; margin-top: 2px; color: var(--text-faint); font-size: 9.5px; }
  .p6-set-close {
    margin-left: auto; width: 22px; height: 22px; flex: none; display: grid; place-items: center;
    border: 1px solid transparent; border-radius: 5px; background: transparent; color: var(--text-faint);
  }
  .p6-set-close:hover { background: var(--bg-hover); color: var(--text); }
  .p6-set-close .ic { width: 12px; height: 12px; }
  .p6-set-tabs { display: flex; gap: 3px; padding: 7px 10px; border-bottom: 1px solid var(--border); }
  .p6-set-tabs button {
    flex: 1; height: 26px; border: 1px solid transparent; border-radius: 6px;
    background: transparent; color: var(--text-faint); font-size: 10.5px;
    transition: background .14s, color .14s, border-color .14s;
  }
  .p6-set-tabs button:hover { background: var(--bg-hover); color: var(--text-dim); }
  .p6-set-tabs button.on { background: rgba(77, 208, 225, .09); border-color: rgba(77, 208, 225, .18); color: var(--accent); }
  .p6-set-body { flex: 1; min-height: 0; padding: 2px 12px 6px; overflow: auto; }
  .p6-set-row {
    display: flex; align-items: center; gap: 10px; min-height: 42px; padding: 6px 0;
    border-bottom: 1px solid #1c1c1f;
  }
  .p6-set-row:last-child { border-bottom: 0; }
  .p6-set-row > span:first-child { min-width: 0; flex: 1; }
  .p6-set-row b { display: block; color: var(--text); font-size: 11.5px; font-weight: 500; }
  .p6-set-row small { display: block; margin-top: 1px; color: var(--text-faint); font-size: 9.5px; line-height: 1.35; }
  .p6-set-row select {
    flex: none; height: 25px; max-width: 104px; padding: 0 7px;
    border: 1px solid var(--border-strong); border-radius: 6px;
    background: var(--bg-elev); color: var(--text-dim); font-size: 10.5px;
  }
  .p6-set-row select:focus-visible { outline: 2px solid rgba(77, 208, 225, .45); outline-offset: 1px; }
  .p6-seg {
    display: inline-flex; flex: none; padding: 2px; gap: 2px;
    border: 1px solid var(--border); border-radius: 7px; background: #0f0f11;
  }
  .p6-seg button {
    height: 21px; min-width: 27px; padding: 0 6px; border: 0; border-radius: 5px;
    background: transparent; color: var(--text-faint); font-size: 9.5px;
  }
  .p6-seg button:hover { color: var(--text-dim); background: var(--bg-hover); }
  .p6-seg button.on { background: rgba(77, 208, 225, .14); color: var(--accent); }
  .p6-switch { position: relative; display: inline-flex; flex: none; }
  .p6-switch input { position: absolute; width: 1px; height: 1px; opacity: 0; }
  .p6-switch span {
    width: 30px; height: 17px; border-radius: 99px; border: 1px solid #35353a;
    background: #222226; display: block; position: relative; transition: background .16s, border-color .16s;
  }
  .p6-switch span::after {
    content: ""; position: absolute; top: 2px; left: 2px; width: 11px; height: 11px;
    border-radius: 50%; background: #77777d; transition: transform .17s cubic-bezier(.2,1.2,.4,1), background .16s;
  }
  .p6-switch input:checked + span { background: rgba(77, 208, 225, .2); border-color: rgba(77, 208, 225, .4); }
  .p6-switch input:checked + span::after { transform: translateX(13px); background: var(--accent); }
  .p6-switch input:focus-visible + span { outline: 2px solid rgba(77, 208, 225, .45); outline-offset: 2px; }
  .p6-set-foot {
    display: flex; align-items: center; gap: 8px; padding: 8px 12px;
    border-top: 1px solid var(--border); background: #101012;
  }
  .p6-set-foot .btn { height: 25px; }
  .p6-set-foot .btn .ic { width: 11px; height: 11px; }
  .p6-set-foot > span { margin-left: auto; color: var(--text-faint); font-size: 9px; font-family: var(--mono); }

  /* Masquage fiable malgré display:flex */
  .p6-settings[hidden], .p6-vis-banner[hidden] { display: none; }

  /* Visibilité du NAS */
  .vis-pill {
    display: inline-flex; align-items: center; gap: 6px; height: 30px; padding: 0 10px;
    border: 1px solid var(--border); border-radius: 8px; background: var(--bg-elev);
    color: var(--text-dim); font-size: 11.5px; white-space: nowrap;
    transition: border-color .16s, background .16s, color .16s;
  }
  .vis-pill:hover { border-color: var(--border-strong); background: var(--bg-hover); color: var(--text); }
  .vis-pill .ic { width: 13px; height: 13px; flex: none; }
  .vis-pill .vis-dot {
    width: 6px; height: 6px; border-radius: 50%; flex: none;
    background: var(--success); box-shadow: 0 0 0 2px rgba(102, 187, 106, .14);
  }
  .vis-pill[data-vis="authorized"] { border-color: rgba(255, 167, 38, .28); background: rgba(255, 167, 38, .06); color: #ffca6b; }
  .vis-pill[data-vis="hidden"] { border-color: rgba(255, 167, 38, .32); background: rgba(255, 167, 38, .085); color: #ffca6b; }
  .vis-pill[data-vis="authorized"] .vis-dot,
  .vis-pill[data-vis="hidden"] .vis-dot { background: #ffca6b; box-shadow: 0 0 0 2px rgba(255, 167, 38, .14); }

  .p6-vis-banner {
    flex: none; display: flex; align-items: center; gap: 9px; padding: 8px 12px;
    border-bottom: 1px solid rgba(255, 167, 38, .2);
    background: linear-gradient(90deg, rgba(255, 167, 38, .09), rgba(255, 167, 38, .025) 70%, transparent);
    color: #ffd08a; font-size: 10.5px;
  }
  .p6-vis-banner > .ic { width: 15px; height: 15px; flex: none; color: #ffca6b; }
  .p6-vis-banner > div { min-width: 0; flex: 1; }
  .p6-vis-banner b { display: block; color: #ffd79a; font-size: 11px; font-weight: 600; }
  .p6-vis-banner span { display: block; margin-top: 1px; color: rgba(255, 208, 138, .7); font-size: 9.5px; }
  .p6-vis-banner .btn { flex: none; height: 25px; }
  .p6-vis-banner .btn .ic { width: 11px; height: 11px; }

  .p6-set-row.stack { flex-direction: column; align-items: stretch; gap: 7px; padding: 10px 0; }
  .p6-vis-opts { display: flex; flex-direction: column; gap: 5px; }
  .p6-vis-opts button {
    display: flex; align-items: center; gap: 8px; width: 100%; padding: 7px 8px;
    border: 1px solid var(--border); border-radius: 7px; background: #131315;
    text-align: left; color: var(--text-faint);
    transition: border-color .14s, background .14s;
  }
  .p6-vis-opts button:hover { border-color: var(--border-strong); background: var(--bg-hover); }
  .p6-vis-opts button > .ic { width: 13px; height: 13px; flex: none; }
  .p6-vis-opts button > span { display: block; min-width: 0; }
  .p6-vis-opts button b { display: block; color: var(--text-dim); font-size: 10.5px; font-weight: 600; }
  .p6-vis-opts button small { display: block; margin-top: 1px; color: var(--text-faint); font-size: 9px; }
  .p6-vis-opts button.on { border-color: rgba(77, 208, 225, .32); background: rgba(77, 208, 225, .07); color: var(--accent); }
  .p6-vis-opts button.on b { color: var(--accent); }
  .p6-vis-opts button.on small { color: rgba(77, 208, 225, .65); }
  .p6-vis-opts button[data-vis="authorized"].on { border-color: rgba(255, 167, 38, .28); background: rgba(255, 167, 38, .055); color: #ffca6b; }
  .p6-vis-opts button[data-vis="authorized"].on b { color: #ffca6b; }
  .p6-vis-opts button[data-vis="authorized"].on small { color: rgba(255, 202, 107, .62); }
  .p6-vis-opts button[data-vis="hidden"].on { border-color: rgba(255, 167, 38, .32); background: rgba(255, 167, 38, .07); color: #ffca6b; }
  .p6-vis-opts button[data-vis="hidden"].on b { color: #ffca6b; }
  .p6-vis-opts button[data-vis="hidden"].on small { color: rgba(255, 202, 107, .65); }
  .p6-vis-note {
    display: flex; gap: 7px; margin: 2px 0 8px; padding: 8px 9px;
    border: 1px solid #242428; border-radius: 7px; background: #101012;
    color: var(--text-faint); font-size: 9.5px; line-height: 1.45;
  }
  .p6-vis-note .ic { width: 12px; height: 12px; flex: none; margin-top: 1px; }
  .p6-vis-note b { color: var(--text-dim); font-weight: 500; }

  .p6-vis-quick {
    display: flex; align-items: center; gap: 8px; margin-top: 10px; padding-top: 9px;
    border-top: 1px solid #232327;
  }
  .p6-vis-quick > .ic { width: 13px; height: 13px; flex: none; color: var(--text-faint); }
  .p6-vis-quick > div { flex: 1; min-width: 0; }
  .p6-vis-quick b { display: block; color: var(--text-dim); font-size: 10.5px; font-weight: 500; }
  .p6-vis-quick small { display: block; margin-top: 1px; color: var(--text-faint); font-size: 9px; }
  .p6-vis-quick.is-hidden > .ic { color: #ffca6b; }
  .p6-vis-quick.is-hidden b { color: #ffca6b; }

  .p6-hidden-tag {
    display: inline-block; margin-left: 6px; padding: 1px 5px; border-radius: 99px;
    background: rgba(255, 167, 38, .12); color: #ffca6b;
    font-size: 8px; font-weight: 700; letter-spacing: .3px; text-transform: uppercase; vertical-align: 1px;
  }

  /* Paramètres appliqués */
  .p6.no-inspector { grid-template-columns: 228px minmax(0, 1fr); }
  .p6.no-inspector .inspector { display: none; }
  .p6.no-drop .p6-drop { display: none; }
  .p6.hide-ext .ext { display: none; }
  .p6.no-motion *, .p6.no-motion *::before, .p6.no-motion *::after {
    animation: none !important; transition: none !important;
  }
  .p6-content.compact .trow.p6-row { min-height: 35px; font-size: 11.5px; }
  .p6-content.compact .trow.p6-row .ficon { width: 23px; height: 23px; border-radius: 6px; }
  .p6-content.compact .trow.p6-row .ficon .ic { width: 12px; height: 12px; }
  .p6-content.compact .trow.p6-row .fname b { font-size: 11.5px; }
  .p6-content.compact .trow.p6-row .fname > span { display: none; }
  .p6-content.compact .gfiles { gap: 8px; }
  .p6-content.compact .gmeta { padding: 6px 8px 7px; }

  .p6-chips { flex: none; display: flex; align-items: center; gap: 3px; padding: 6px 11px; border-bottom: 1px solid var(--border); overflow-x: auto; scrollbar-width: none; }
  .p6-chips::-webkit-scrollbar { display: none; }
  .p6-chip {
    height: 24px; padding: 0 9px; display: inline-flex; align-items: center; gap: 5px;
    border: 1px solid transparent; border-radius: 99px; background: transparent;
    color: var(--text-faint); font-size: 10.5px; white-space: nowrap;
    transition: background .14s, color .14s, border-color .14s;
  }
  .p6-chip .dot { width: 7px; height: 7px; border-radius: 50%; background: currentColor; transition: transform .18s cubic-bezier(.2,1.5,.4,1); }
  .p6-chip .n { font-family: var(--mono); font-size: 9px; opacity: .75; }
  .p6-chip:hover { background: var(--bg-hover); color: var(--text-dim); }
  .p6-chip:hover .dot { transform: scale(1.4) translateY(-1px); }
  .p6-chip.on { background: rgba(77, 208, 225, .1); border-color: rgba(77, 208, 225, .22); color: var(--accent); }
  .p6-chip[data-kind="folder"] { color: #c99a4b; }
  .p6-chip[data-kind="image"] { color: #b985c7; }
  .p6-chip[data-kind="video"] { color: #cf7b97; }
  .p6-chip[data-kind="doc"] { color: #7ba7cc; }
  .p6-chip[data-kind="zip"] { color: #c68b36; }
  .p6-chip[data-kind="audio"] { color: #9b86c4; }
  .p6-chip.on { color: var(--accent); }

  .p6-selbar {
    flex: none; min-height: 40px; display: flex; align-items: center; gap: 8px; padding: 5px 11px;
    border-bottom: 1px solid rgba(77, 208, 225, .16); background: rgba(77, 208, 225, .04);
    overflow-x: auto; scrollbar-width: none;
  }
  .p6-selbar::-webkit-scrollbar { display: none; }
  .p6-count {
    display: inline-flex; align-items: center; gap: 6px; padding: 3px 9px;
    border: 1px solid rgba(77, 208, 225, .22); border-radius: 99px;
    background: rgba(77, 208, 225, .1); color: var(--accent); font-size: 10.5px;
  }
  .p6-count b { color: #dffaff; font-weight: 700; }
  .p6-count .ic { width: 11px; height: 11px; }
  .p6-bulk { display: flex; align-items: center; gap: 3px; }
  .p6-bulk .btn.tiny { background: transparent; border-color: transparent; }
  .p6-bulk .btn.tiny:hover { background: var(--bg-hover); border-color: var(--border); }
  .p6-selbar .btn.sm { height: 26px; }

  .p6-scroll { flex: 1; min-height: 0; overflow: auto; }
  .p6-cols { grid-template-columns: 28px minmax(0, 1fr) 72px 104px 58px; }
  .p6-cols .h-size, .p6-cols .h-date, .p6-cols .h-act { text-align: right; }
  .trow.p6-row { grid-template-columns: 28px minmax(0, 1fr) 72px 104px 58px; min-height: 46px; font-size: 12px; }
  .trow.p6-row .ficon { width: 28px; height: 28px; border-radius: 7px; }
  .trow.p6-row .ficon .ic { width: 14px; height: 14px; }
  .trow.p6-row .fname b { font-size: 12px; }
  .trow.p6-row .fsize, .trow.p6-row .fdate { text-align: right; font-size: 9.5px; }
  .trow.p6-row .row-actions button { width: 22px; height: 22px; }
  .trow.p6-row .row-actions button .ic { width: 12px; height: 12px; }
  .trow.p6-row.sel .ficon { box-shadow: 0 0 0 2px rgba(77, 208, 225, .2); }
  .p6-row .dotkind { width: 6px; height: 6px; border-radius: 50%; display: inline-block; margin-right: 6px; vertical-align: 1px; }
  .p6-section {
    display: flex; align-items: center; gap: 8px; padding: 11px 14px 6px;
    color: var(--text-faint); font-size: 9.5px; font-weight: 650; text-transform: uppercase; letter-spacing: .6px;
  }
  .p6-section .n { font-family: var(--mono); font-size: 9px; font-weight: 500; letter-spacing: 0; }
  .p6-section .line { flex: 1; height: 1px; background: var(--border); }
  .p6-content.gallery .p6-cols, .p6-content.gallery .p6-section.list-only { display: none; }

  /* Vue galerie */
  .gfolders { display: grid; grid-template-columns: repeat(auto-fill, minmax(168px, 1fr)); gap: 9px; padding: 12px 13px 3px; }
  .gfolder {
    position: relative; display: flex; align-items: center; gap: 10px; min-width: 0;
    padding: 10px 11px; border: 1px solid var(--border); border-radius: 11px; background: var(--bg-elev);
    transition: transform .17s, border-color .17s, background .17s; cursor: default;
  }
  .gfolder:hover { transform: translateY(-2px) rotate(-.25deg); border-color: rgba(255, 167, 38, .32); background: #191715; }
  .gfolder.sel { border-color: rgba(77, 208, 225, .42); box-shadow: inset 0 0 0 1px rgba(77, 208, 225, .12); }
  .gstack { position: relative; width: 34px; height: 30px; flex: none; }
  .gstack span { position: absolute; top: 4px; left: 1px; width: 28px; height: 23px; border-radius: 5px; border: 1px solid rgba(255, 167, 38, .28); background: rgba(255, 167, 38, .13); transition: transform .2s; }
  .gstack span:nth-child(1) { transform: rotate(-9deg); }
  .gstack span:nth-child(2) { transform: rotate(2deg) translate(3px, -2px); }
  .gstack span:nth-child(3) { transform: rotate(10deg) translate(5px, -3px); background: rgba(255, 167, 38, .2); }
  .gfolder:hover .gstack span:nth-child(1) { transform: rotate(-15deg) translate(-2px, 1px); }
  .gfolder:hover .gstack span:nth-child(3) { transform: rotate(15deg) translate(6px, -4px); }
  .gfolder .txt { min-width: 0; flex: 1; }
  .gfolder b { display: block; font-size: 11.5px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .gfolder span.meta { display: block; margin-top: 1px; color: var(--text-faint); font-size: 9.5px; }
  .gfolder .go { width: 20px; height: 20px; display: grid; place-items: center; border-radius: 5px; color: var(--text-faint); flex: none; }
  .gfolder:hover .go { color: var(--accent); background: rgba(77, 208, 225, .1); }
  .gfolder .go .ic { width: 12px; height: 12px; }
  .gfolder .gcheck { position: absolute; top: 6px; right: 6px; opacity: 0; transition: opacity .14s; }
  .gfolder:hover .gcheck, .gfolder.sel .gcheck { opacity: 1; }
  .gfolder .gcheck input { width: 12px; height: 12px; }

  .gfiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(var(--thumb-min, 150px), 1fr)); gap: 11px; padding: 12px 13px 26px; }
  .gcard {
    min-width: 0; border: 1px solid var(--border); border-radius: 11px; overflow: hidden;
    background: var(--bg-elev); cursor: default; transition: transform .18s, border-color .18s, box-shadow .18s;
  }
  .gcard:hover { transform: translateY(-3px) rotate(-.3deg); border-color: var(--border-strong); box-shadow: 0 16px 30px -24px #000; }
  .gcard.sel { border-color: rgba(77, 208, 225, .46); box-shadow: 0 0 0 1px rgba(77, 208, 225, .15), 0 16px 34px -26px rgba(77, 208, 225, .5); }
  .gthumb {
    position: relative; aspect-ratio: 16 / 10; overflow: hidden;
    background: linear-gradient(135deg, var(--c1), var(--c2));
  }
  .gthumb > svg { position: absolute; inset: 0; width: 100%; height: 100%; }
  .gthumb::before {
    content: ""; position: absolute; width: 60%; height: 85%; border-radius: 50%;
    top: -35%; right: -14%; background: rgba(255, 255, 255, .17); filter: blur(3px);
  }
  .gthumb::after {
    content: ""; position: absolute; inset: auto -12% -48% -12%; height: 80%;
    border-radius: 50% 50% 0 0; background: rgba(0, 0, 0, .2);
  }
  .gkind {
    position: absolute; z-index: 3; top: 7px; left: 7px; display: inline-flex; align-items: center; gap: 4px;
    height: 19px; padding: 0 6px; border-radius: 5px; background: rgba(8, 10, 12, .55); backdrop-filter: blur(3px);
    color: #fff; font-size: 8.5px; font-weight: 700; letter-spacing: .4px; text-transform: uppercase;
  }
  .gkind .ic { width: 10px; height: 10px; }
  .gcheck { position: absolute; z-index: 4; top: 7px; right: 7px; display: grid; place-items: center; width: 19px; height: 19px; border-radius: 5px; background: rgba(8, 10, 12, .5); backdrop-filter: blur(3px); transition: transform .18s cubic-bezier(.2,1.5,.4,1); }
  .gcheck input { width: 12px; height: 12px; }
  .gcard.sel .gcheck { transform: scale(1.12); background: rgba(77, 208, 225, .35); }
  .gdur { position: absolute; z-index: 3; right: 7px; bottom: 7px; padding: 1px 5px; border-radius: 4px; background: rgba(8, 10, 12, .7); color: #fff; font-size: 9px; font-family: var(--mono); }
  .gplay {
    position: absolute; z-index: 3; left: 50%; top: 50%; transform: translate(-50%, -50%);
    width: 36px; height: 36px; border-radius: 50%; border: 1px solid rgba(255, 255, 255, .25);
    background: rgba(8, 10, 12, .42); backdrop-filter: blur(4px); color: #fff; display: grid; place-items: center;
    transition: background .15s, transform .15s;
  }
  .gplay .ic { width: 14px; height: 14px; margin-left: 2px; }
  .gcard:hover .gplay { background: rgba(77, 208, 225, .85); border-color: transparent; color: #071315; transform: translate(-50%, -50%) scale(1.07); }
  .ghover {
    position: absolute; z-index: 4; inset: auto 0 0; padding: 18px 7px 7px; display: flex; justify-content: flex-end; gap: 3px;
    opacity: 0; transition: opacity .14s; background: linear-gradient(180deg, transparent, rgba(8, 10, 12, .65));
  }
  .gcard:hover .ghover { opacity: 1; }
  .ghover button {
    width: 23px; height: 23px; display: grid; place-items: center; border-radius: 6px;
    border: 1px solid rgba(255, 255, 255, .16); background: rgba(8, 10, 12, .5); backdrop-filter: blur(3px); color: #eee;
  }
  .ghover button .ic { width: 12px; height: 12px; }
  .ghover button:hover { background: rgba(77, 208, 225, .85); color: #071315; border-color: transparent; }
  .gmeta { padding: 8px 9px 9px; }
  .gmeta b { display: block; font-size: 11px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .gmeta span { display: block; margin-top: 2px; color: var(--text-faint); font-size: 9.5px; }

  .p6-empty { padding: 42px 20px; display: flex; flex-direction: column; align-items: center; gap: 9px; color: var(--text-faint); text-align: center; }
  .p6-empty .ic { width: 32px; height: 32px; opacity: .4; animation: bob 2.2s ease-in-out infinite; }
  .p6-empty b { color: var(--text-dim); font-size: 12px; }
  .p6-empty span { font-size: 10.5px; }

  .p6-drop {
    flex: none; display: flex; align-items: center; gap: 10px; margin: 8px 12px 9px; padding: 8px 11px;
    border: 1px dashed var(--border-strong); border-radius: 10px; background: rgba(77, 208, 225, .025);
    position: relative; overflow: hidden; transition: border-color .16s, background .16s;
  }
  .p6-drop:hover { border-color: var(--accent-dim); background: rgba(77, 208, 225, .05); }
  .p6-drop:hover::after { content: "✦   ✧"; position: absolute; right: 128px; top: 9px; color: var(--accent); font-size: 12px; letter-spacing: 5px; animation: twinkle 1.1s ease-in-out infinite alternate; }
  .p6-drop .dz-ic { width: 28px; height: 28px; border-radius: 8px; display: grid; place-items: center; background: rgba(77, 208, 225, .1); color: var(--accent); flex: none; }
  .p6-drop .dz-ic .ic { width: 14px; height: 14px; animation: bob 2.6s ease-in-out infinite; }
  .p6-drop .txt { font-size: 10.5px; color: var(--text-faint); }
  .p6-drop .txt b { display: block; color: var(--text-dim); font-size: 11px; font-weight: 500; }
  .p6-drop .spacer { flex: 1; }

  /* ── Inspecteur ── */
  .p6-insp-head { justify-content: space-between; }
  .p6-fav {
    width: 26px; height: 26px; display: grid; place-items: center; border: 1px solid transparent; border-radius: 6px;
    background: transparent; color: var(--text-faint);
  }
  .p6-fav .ic { width: 15px; height: 15px; }
  .p6-fav:hover { background: var(--bg-hover); color: var(--warning); }
  .p6-fav.on { color: #ffca6b; }
  .p6-fav.on .ic { fill: rgba(255, 202, 107, .35); animation: starPop .32s cubic-bezier(.2,1.6,.4,1); }

  .p6-preview {
    position: relative; height: 158px; border: 1px solid var(--border); border-radius: 11px; overflow: hidden;
    background: linear-gradient(135deg, var(--c1, #243036), var(--c2, #101416));
  }
  .p6-preview > svg { position: absolute; inset: 0; width: 100%; height: 100%; }
  .p6-preview::before { content: ""; position: absolute; width: 58%; height: 88%; border-radius: 50%; top: -38%; right: -14%; background: rgba(255, 255, 255, .16); filter: blur(3px); }
  .p6-preview::after { content: ""; position: absolute; inset: auto -12% -50% -12%; height: 84%; border-radius: 50% 50% 0 0; background: rgba(0, 0, 0, .2); }
  .p6-pv-tag {
    position: absolute; z-index: 3; top: 9px; left: 9px; padding: 2px 6px; border-radius: 5px;
    background: rgba(8, 10, 12, .52); color: #fff; font-size: 8.5px; font-weight: 700; letter-spacing: .5px; text-transform: uppercase;
  }
  .p6-pv-name { position: absolute; z-index: 3; inset: auto 10px 9px; color: #fff; font-size: 11.5px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; text-shadow: 0 1px 4px rgba(0, 0, 0, .6); }
  .p6-insp-name { margin-top: 12px; font-size: 14px; font-weight: 600; letter-spacing: -.2px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .p6-insp-sub { margin-top: 2px; color: var(--text-faint); font-size: 10.5px; }
  .p6-actions { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; margin-top: 12px; }
  .p6-actions .btn { justify-content: flex-start; }
  .p6-actions .btn.primary { grid-column: span 2; justify-content: center; }
  .p6-shared { display: flex; align-items: center; gap: 8px; padding: 4px 0; font-size: 11px; }
  .p6-shared .av { width: 21px; height: 21px; border-radius: 50%; display: grid; place-items: center; font-size: 9px; font-weight: 700; flex: none; }
  .p6-shared .av.l { background: #2b7a85; color: var(--accent); }
  .p6-shared .av.o { background: #3d3d42; color: var(--text-dim); }
  .p6-shared .av.s { background: #5e35b1; color: #d1c4e9; }
  .p6-shared .role { margin-left: auto; color: var(--text-faint); font-size: 9.5px; }
  .p6-log-item { display: flex; gap: 8px; font-size: 10.5px; line-height: 1.45; color: var(--text-faint); }
  .p6-log-item .dot { width: 5px; height: 5px; border-radius: 50%; background: var(--accent-dim); margin-top: 5px; flex: none; }
  .p6-log-item b { color: var(--text-dim); font-weight: 500; }
  .p6-log-item span { display: block; color: var(--text-faint); font-size: 9.5px; margin-top: 1px; }
  .p6-tip {
    display: flex; gap: 8px; padding: 9px 10px; border: 1px solid rgba(255, 202, 107, .18); border-radius: 8px;
    background: rgba(255, 202, 107, .05); color: var(--text-faint); font-size: 10px; line-height: 1.5;
  }
  .p6-tip .ic { width: 13px; height: 13px; color: #ffca6b; flex: none; margin-top: 1px; }
  .p6-tip b { color: #e7c783; font-weight: 600; }

  .p6-toast {
    position: fixed; right: 22px; bottom: 22px; z-index: 30; display: flex; align-items: center; gap: 8px;
    padding: 10px 14px; border: 1px solid rgba(77, 208, 225, .3); border-radius: 10px;
    background: #121416; color: var(--text); font-size: 11.5px; box-shadow: 0 18px 42px -22px #000;
    opacity: 0; transform: translateY(12px) scale(.96); pointer-events: none; transition: opacity .18s, transform .18s;
  }
  .p6-toast.show { opacity: 1; transform: translateY(0) scale(1); }
  .p6-toast .ic { width: 14px; height: 14px; color: var(--accent); }
  .p6-toast.pop .ic { animation: starPop .35s cubic-bezier(.2,1.6,.4,1); }

  .p6-peer-mode .p6-center { background: radial-gradient(120% 80% at 50% 0%, rgba(77, 208, 225, .035), transparent 60%); }
  .p6-peer-mode .p6-vis-banner { display: none; }
  .p6-peer-banner {
    flex: none; display: flex; align-items: center; gap: 9px; padding: 8px 12px;
    border-bottom: 1px solid rgba(77, 208, 225, .18);
    background: linear-gradient(90deg, rgba(77, 208, 225, .08), rgba(77, 208, 225, .02) 70%, transparent);
    color: #bfeff5; font-size: 10.5px;
  }
  .p6-peer-banner[hidden] { display: none; }
  .p6-peer-banner > .ic { width: 15px; height: 15px; flex: none; color: #86e3ee; }
  .p6-peer-banner > div { min-width: 0; flex: 1; }
  .p6-peer-banner b { display: block; color: #d9f8fb; font-size: 11px; font-weight: 600; }
  .p6-peer-banner span { display: block; margin-top: 1px; color: rgba(191,239,245,.72); font-size: 9.5px; }

  .p6-owner-strip, .p6-remote-strip {
    flex: none; display: flex; align-items: center; justify-content: space-between; gap: 12px;
    padding: 9px 14px; border-bottom: 1px solid var(--border);
    background: linear-gradient(90deg, rgba(255,183,77,.06), rgba(255,183,77,.015) 55%, transparent);
  }
  .p6-remote-strip {
    background: linear-gradient(90deg, rgba(77,208,225,.07), rgba(77,208,225,.015) 55%, transparent);
  }
  .p6-owner-pill { display: flex; align-items: center; gap: 10px; min-width: 0; }
  .p6-owner-pill > .ic { width: 16px; height: 16px; color: #ffcc80; flex: none; }
  .p6-owner-pill.cyan > .ic { color: #86e3ee; }
  .p6-owner-pill b { display: block; font-size: 11px; font-weight: 600; color: #ffe6bf; }
  .p6-owner-pill.cyan b { color: #d9f8fb; }
  .p6-owner-pill small { display: block; margin-top: 1px; font-size: 9.5px; color: var(--text-muted); }
  .p6-owner-stats { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; justify-content: flex-end; }
  .p6-ostat { display: inline-flex; align-items: center; gap: 6px; padding: 4px 9px; border-radius: 999px; font-size: 9.5px; border: 1px solid var(--border); background: rgba(255,255,255,.03); color: var(--text-muted); }
  .p6-ostat b { color: var(--text); font-size: 10px; }
  .p6-ostat.good { color: #b7e7bf; background: rgba(129,199,132,.08); border-color: rgba(129,199,132,.2); }
  .p6-ostat.good b { color: #d2f2d7; }
  .p6-ostat.muted { color: #d6d6dc; }
  .p6-ostat.cyan { color: #bfeff5; background: rgba(77,208,225,.08); border-color: rgba(77,208,225,.2); }
  .p6-ostat.cyan b { color: #d9f8fb; }
  .p6-ostat.perm .ic { width: 12px; height: 12px; }
  .p6-owner-mode-hide { display: none !important; }
  .p6-peer-banner.warn { border-bottom-color: rgba(255,167,38,.2); background: linear-gradient(90deg, rgba(255,167,38,.09), rgba(255,167,38,.025) 70%, transparent); color: #ffd08a; }
  .p6-peer-banner.warn > .ic { color: #ffca6b; }
  .p6-peer-banner.warn b { color: #ffd79a; }
  .p6-peer-banner.warn span { color: rgba(255,208,138,.72); }
  .p6-peer-banner .btn { flex: none; height: 25px; }
  .p6-share-ico {
    display: inline-flex; align-items: center; justify-content: center; width: 15px; height: 15px;
    margin-left: 5px; border-radius: 4px; vertical-align: -2px;
    color: var(--accent); background: rgba(77, 208, 225, .09);
  }
  .p6-share-ico .ic { width: 9px; height: 9px; }
  .p6-share-ico.off { color: var(--text-faint); background: rgba(255, 255, 255, .04); }
  .p6-actions .btn[disabled] { cursor: not-allowed; filter: saturate(.2); }
  .statusbar span[data-vis="hidden"], .statusbar span[data-vis="authorized"] { color: #ffca6b; }

  @keyframes setIn { from { opacity: 0; transform: translateY(-5px) scale(.985); } to { opacity: 1; transform: none; } }
  @keyframes bob { 0%, 100% { transform: translateY(0); } 50% { transform: translateY(-3px); } }
  @keyframes twinkle { from { opacity: .35; transform: translateX(-3px); } to { opacity: 1; transform: translateX(3px); } }
  @keyframes starPop { 0% { transform: scale(.6) rotate(-20deg); } 60% { transform: scale(1.25) rotate(8deg); } 100% { transform: scale(1) rotate(0); } }

  @media (max-width: 1240px) {
    .p6 { grid-template-columns: 200px minmax(0, 1fr) 270px; }
    .p6.no-inspector { grid-template-columns: 200px minmax(0, 1fr); }
    .p6-toolbar .search { width: 130px; }
    .p6-settings { width: 288px; }
    .p6-facet small { display: none; }
    .p6-facet { height: 34px; }
    .p6-facet-state { font-size: 9px; }
    .pv-conn { display: none; }
    .pv-summary-head b { font-size: 11.5px; }
  }


/* Integration app (pas de shell maquette externe) */
.nas-maquette { height:100%; min-height:0; overflow:auto; background:var(--bg); }
.main { min-height:0; overflow:auto; }
.page { min-height:100%; min-width:0; }
.p6-row{display:grid;grid-template-columns:34px minmax(0,1fr) 90px 90px 110px;align-items:center;gap:8px;padding:8px 10px;border-bottom:1px solid rgba(255,255,255,.04);cursor:pointer}
.p6-row:hover{background:rgba(255,255,255,.03)}
.p6-row.selected{background:rgba(77,208,225,.08);box-shadow:inset 2px 0 0 var(--accent)}
.p6-name{display:flex;align-items:center;gap:10px;min-width:0}
.p6-name-txt{min-width:0}
.p6-name-txt b{display:block;font-size:13px;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.p6-name-txt small{display:block;font-size:10px;color:var(--text-dim);margin-top:2px}
.p6-size,.p6-date{font-size:11px;color:var(--text-dim);font-family:var(--mono);text-align:right;white-space:nowrap}
.p6-row-actions{display:flex;gap:4px;justify-content:flex-end}
.p6-row-actions button{width:28px;height:28px;border-radius:6px;border:1px solid transparent;background:transparent;color:var(--text-dim);display:grid;place-items:center;padding:0}
.p6-row-actions button:hover{background:var(--bg-hover);color:var(--text);border-color:var(--border)}
.p6-row-actions button:disabled{opacity:.35;pointer-events:none}
.p6-share-pill{margin-left:auto;font-size:9px;padding:3px 7px;border-radius:999px;border:1px solid rgba(129,199,132,.35);color:#cfeeda;background:rgba(129,199,132,.12);white-space:nowrap}
.p6-share-pill.off{border-color:rgba(255,255,255,.12);color:#d4d4d8;background:rgba(255,255,255,.05)}
.state{padding:28px 16px;display:flex;align-items:center;justify-content:center;gap:10px;color:var(--text-dim);font-size:13px}
.state.error{color:#ef9a9a}
.state-spinner{width:18px;height:18px;border:2px solid rgba(255,255,255,.15);border-top-color:var(--accent);border-radius:50%;animation:spin .8s linear infinite}
@keyframes spin{to{transform:rotate(360deg)}}
.p6-empty{padding:34px 16px;text-align:center;color:var(--text-dim);display:flex;flex-direction:column;align-items:center;gap:8px}
.p6-empty .ic{width:28px;height:28px;color:var(--text-faint)}
.p6-empty b{color:var(--text)}
.p6-facet{cursor:pointer}
.crumbs button.last{color:var(--text)}
/* Responsive */
@media (max-width: 1200px){
  .p6{grid-template-columns: 240px minmax(0,1fr); }
  .p6-inspector{grid-column:1 / -1; border-left:0; border-top:1px solid var(--border);}
}
@media (max-width: 900px){
  .p6{grid-template-columns: 1fr; }
  .p6-side{border-right:0; border-bottom:1px solid var(--border);}
  .p6-inspector{grid-column:auto;}
  .pairbar{flex-wrap:wrap;}
  .pair-actions{width:100%; margin-left:0; justify-content:flex-start; flex-wrap:wrap;}
  .pills{flex-wrap:wrap;}
}
@media (max-width: 700px){
  .page{padding:10px; gap:10px;}
  .p6-work{padding:12px;}
  .p6-toolbar{align-items:stretch;}
  .p6-crumbwrap{width:100%; order:3;}
  .p6-search{margin-left:0; width:100%; flex:1;}
  .p6-facets{flex-direction:column; align-items:stretch;}
  .p6-facet-state{margin-left:0;}
  .p6-row{grid-template-columns:28px minmax(0,1fr) 72px; grid-template-areas:"check name actions" "check meta actions";}
  .p6-row .p6-check{grid-area:check;}
  .p6-row .p6-name{grid-area:name;}
  .p6-row .p6-size{grid-area:meta; text-align:left; padding-left:38px;}
  .p6-row .p6-date{display:none;}
  .p6-row .p6-row-actions{grid-area:actions;}
  .thead.p6-cols{display:none;}
  .p6-selbar{gap:8px;}
  .p6-bulk{flex-wrap:wrap;}
  .p6-settings{left:8px; right:8px; width:auto;}
}
@media (max-width: 480px){
  .pairbar{padding:12px;}
  .pair-name{font-size:18px;}
  .p6-row{grid-template-columns:24px minmax(0,1fr) auto;}
  .p6-row .p6-size{display:none;}
  .crumb button{max-width:100px;}
}

</style>
