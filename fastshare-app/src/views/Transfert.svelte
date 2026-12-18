<script>
import { onMount, onDestroy, tick } from "svelte";
import {
  vueActive, pairActif, transferts,
  updateTermines,
  mettreEnPause, reprendreTransfert,
  fileEnvoi, fileTriee, ajouterJobs, deplacerJob, changerPriorite, retirerJob,
  construireJobs,
  autoAcceptPairs, estAutoAccept, setAutoAccept,
} from "../lib/stores.js";
import { tauri } from "../lib/tauri.js";
import { toast } from "../lib/stores/ui.js";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import PairPills from "../lib/PairPills.svelte";

// ════════════════════════════════════════════════════════════
// État local de la console
// ════════════════════════════════════════════════════════════

let filtre = "tous"; // tous | actifs | termines | echecs
let recherche = "";
let selection = new Set();
let selectedKey = null;
let horloge = Date.now();
let isDragging = false;
let dragUnlisten = null;
let horlogeTimer = null;

let composerOpen = false;
let composerPaths = [];
let composerDest = "";
let composerBusy = false;
let composerPriorite = "normale";
let composerArbresOuverts = new Set();
let composerToutAfficher = new Set();
let composerStep = 1; // 1 contenu · 2 destination · 3 confirmation

// Arborescence de la file : groupes dépliés par clé de groupe.
let groupesOuverts = new Set();
// Sous-dossiers repliés à l'intérieur d'un groupe (clé = groupe + relatif).
let sousGroupesFermes = new Set();

// File d'attente priorisée du pair actif (jobs pas encore lancés).
let fileAfficherTout = false;

// Auto-acceptation des demandes de connexion pour le pair actif.
$: autoAcceptActif = pair ? !!$autoAcceptPairs && estAutoAccept(pair) : false;

// Chemin du dossier de réception configuré (utilisé par l'action d'ouverture)
let receptionPath = "";

// Tri de la file
let tri = "recent";
let triDesc = true;
let rechercheEl = null;

// Confirmation maison
let confirmAction = null;
let confirmBusy = false;
let confirmBtnEl = null;

// La page est strictement limitée au pair actif : tout ce qui est affiché,
// compté ou proposé ici ne concerne que la relation avec ce pair.
let dernierPairId = "";

// ════════════════════════════════════════════════════════════
// Données dérivées
// ════════════════════════════════════════════════════════════

$: pair = $pairActif || null;
// `pair` est référencé explicitement : Svelte ne voit pas la dépendance
// cachée dans estDuPair() et ne recalculerait pas au changement de pair.
$: actifsPair = pair ? $transferts.actifs.filter(estDuPair) : [];
$: terminesPair = pair ? $transferts.termines.filter(estDuPair) : [];
$: tous = [...actifsPair, ...terminesPair];

$: if ((pair?.id || "") !== dernierPairId) {
  dernierPairId = pair?.id || "";
  selectedKey = null;
  selection = new Set();
  composerOpen = false;
}

$: listeActive = actifsPair.filter((t) => correspond(t, recherche));
$: listeTerminee = terminesPair.filter((t) => correspond(t, recherche));
$: listeEchecs = listeTerminee.filter(estEchec);
$: visibles =
  filtre === "actifs" ? listeActive :
  filtre === "termines" ? listeTerminee :
  filtre === "echecs" ? listeEchecs :
  [...listeActive, ...listeTerminee];

$: selectionTransfert = tous.find((t) => cle(t) === selectedKey) || null;
$: selectionItems = tous.filter((t) => selection.has(cle(t)));
$: selActifs = selectionItems.filter((t) => t.etat !== "termine" && t.etat !== "annule");
$: selPausables = selActifs.filter((t) => t.sens === "envoi" && t.etat !== "pause");
$: selReprisables = selActifs.filter((t) => t.sens === "envoi" && t.etat === "pause");
$: selTermines = selectionItems.filter((t) => t.etat === "termine" || t.etat === "annule");
$: toutCoche = visibles.length > 0 && visibles.every((t) => selection.has(cle(t)));

$: pairConnecte = !!pair && pair.etat === "connected";
$: nbActifs = actifsPair.length;
$: nbAttente = actifsPair.filter((t) => !t.total).length;
$: nbTermines24 = compter24(terminesPair, horloge);
$: nbTous = tous.length;
$: nbEchecs = terminesPair.filter(estEchec).length;
$: nbTerminesPair = terminesPair.filter(
  (t) => t.etat === "termine" && t.ok !== false
).length;
$: volumePair = terminesPair
  .filter((t) => t.ok !== false)
  .reduce((s, t) => s + (t.total || t.envoye || 0), 0);
$: nbEchecsRelancables = terminesPair.filter(
  (t) => estEchec(t) && t.sens === "envoi" && !!t.chemin
).length;
$: debitCePair = calculDebitPair(actifsPair, horloge);
$: debitPage = debitCePair.total;
$: debitAffiche = fmtDebit(debitPage);

$: peutPauseGlobale = actifsPair.some(
  (t) => t.sens === "envoi" && t.etat !== "pause"
);
$: peutReprendreGlobale = actifsPair.some(
  (t) => t.sens === "envoi" && t.etat === "pause"
);
$: activiteRecente = terminesPair.slice(0, 5);
$: listeTriee = trierListe(visibles, tri, triDesc, horloge);
$: selRelancables = selTermines.filter((t) => t.chemin && t.sens === "envoi");
$: selChemins = selTermines.filter((t) => t.chemin);

// Jobs en attente pour ce pair, dans l'ordre réel d'envoi.
$: jobsPair = pair
  ? fileTriee(
      $fileEnvoi.filter((j) => j.pairId === pair.id && j.statut === "attente")
    )
  : [];
$: jobsAffiches = fileAfficherTout ? jobsPair : jobsPair.slice(0, 80);

// Regroupement par dossier pour l'affichage dépliable.
$: elementsListe = grouperListe(listeTriee);

// Récapitulatif du composeur (recalculé à chaque changement de sélection).
$: resume = resumeComposer(composerPaths);

// ════════════════════════════════════════════════════════════
// Helpers
// ════════════════════════════════════════════════════════════

function cle(t) {
  if (t.uid) return t.uid;
  return `${t.sens || "?"}:${t.nom || "?"}:${t.pair_pseudo || "?"}:${t.at || t.startedAt || ""}`;
}

function baseName(chemin) {
  return (chemin || "").split(/[\\/]/).pop() || chemin || "?";
}

function parentDir(chemin) {
  const i = Math.max(chemin.lastIndexOf("/"), chemin.lastIndexOf("\\"));
  return i > 0 ? chemin.slice(0, i) : chemin;
}

function correspond(t, q) {
  if (!q || !q.trim()) return true;
  const qq = q.trim().toLowerCase();
  return (t.nom || "").toLowerCase().includes(qq);
}

/**
 * Un transfert appartient-il au pair actif ?
 * On compare le pseudo remonté par le backend aux identifiants connus du
 * pair. Les entrées historiques sans pair sont ignorées : elles ne peuvent
 * pas être rattachées de façon fiable à cette relation.
 */
function estDuPair(t) {
  if (!pair) return false;
  const cible = (t.pair_pseudo || "").trim().toLowerCase();
  if (!cible) return false;
  return [pair.nom, pair.pseudo, pair.device_id].some(
    (v) => (v || "").trim().toLowerCase() === cible
  );
}

/** Débit cumulé des transferts de ce pair, envoi et réception séparés. */
function calculDebitPair(liste, now) {
  let envoi = 0;
  let reception = 0;
  for (const t of liste) {
    const v = vitesseDe(t, now);
    if (t.sens === "reception") reception += v;
    else envoi += v;
  }
  return { envoi, reception, total: envoi + reception };
}

function estEchec(t) {
  return t.etat === "annule" || (t.etat === "termine" && t.ok === false);
}

function fmtSize(bytes) {
  if (bytes === undefined || bytes === null) return "—";
  if (bytes <= 0) return "0 o";
  if (bytes < 1024) return `${bytes} o`;
  if (bytes < 1048576) return `${(bytes / 1024).toFixed(1)} Ko`;
  if (bytes < 1073741824) return `${(bytes / 1048576).toFixed(1)} Mo`;
  return `${(bytes / 1073741824).toFixed(2)} Go`;
}

function fmtSpeed(bps) {
  if (!bps || bps < 1) return "—";
  if (bps < 1024) return `${Math.round(bps)} o/s`;
  if (bps < 1048576) return `${(bps / 1024).toFixed(1)} Ko/s`;
  return `${(bps / 1048576).toFixed(1)} Mo/s`;
}

function fmtDebit(bps) {
  if (!bps || bps < 1) {
    return { valeur: "0", unite: "Mo/s", texte: "0 Mo/s" };
  }
  if (bps < 1024) {
    const v = String(Math.round(bps));
    return { valeur: v, unite: "o/s", texte: `${v} o/s` };
  }
  if (bps < 1048576) {
    const v = (bps / 1024).toFixed(1);
    return { valeur: v, unite: "Ko/s", texte: `${v} Ko/s` };
  }
  const v = (bps / 1048576).toFixed(1);
  return { valeur: v, unite: "Mo/s", texte: `${v} Mo/s` };
}

function pct(t) {
  if (!t.total) return 0;
  return Math.min(100, Math.round((t.envoye / t.total) * 100));
}

function pctAffiche(t) {
  if (t.etat === "termine" && t.ok !== false) return 100;
  return pct(t);
}

function etatInfo(t) {
  if (t.etat === "termine") {
    return t.ok === false
      ? { label: "Échec", cls: "err" }
      : { label: "Terminé", cls: "ok" };
  }
  if (t.etat === "annule") return { label: "Annulé", cls: "err" };
  if (t.etat === "pause" || t.enPause) return { label: "En pause", cls: "pause" };
  if (!t.total) return { label: "En attente", cls: "wait" };
  return { label: "En cours", cls: "run" };
}

function dirLabel(t) {
  return t.sens === "reception" ? "Réception" : "Envoi";
}

function vitesseDe(t, now) {
  if (t.etat === "pause" || t.enPause) return 0;
  if (t.vitesse_bps && now - (t.mesureAt || 0) < 4000) return t.vitesse_bps;
  if (t.startedAt && t.envoye > 0) {
    const dt = (now - t.startedAt) / 1000;
    if (dt > 0.5) return t.envoye / dt;
  }
  return 0;
}

function etaDe(t, now) {
  if (t.etat !== "actif" || !t.total || t.envoye >= t.total) return "";
  const v = vitesseDe(t, now);
  if (!v) return "";
  return fmtDuree(Math.max(0, Math.round((t.total - t.envoye) / v)));
}

function fmtDuree(secondes) {
  if (secondes < 60) return `${secondes} s`;
  if (secondes < 3600) {
    const m = Math.floor(secondes / 60);
    const s = secondes % 60;
    return s ? `${m} min ${s} s` : `${m} min`;
  }
  const h = Math.floor(secondes / 3600);
  const m = Math.round((secondes % 3600) / 60);
  return m ? `${h} h ${m} min` : `${h} h`;
}

function heure(ts) {
  if (!ts) return "—";
  return new Date(ts).toLocaleTimeString("fr-FR", {
    hour: "2-digit",
    minute: "2-digit",
  });
}

function compter24(liste, now) {
  return liste.filter((t) => now - (t.at || 0) < 86400000).length;
}

const RANG_ETAT = {
  actif: 0,
  pause: 1,
  attente: 2,
  termine: 3,
  annule: 4,
};

function rangEtat(t) {
  if (t.etat === "termine") return t.ok === false ? 4 : 3;
  if (t.etat === "annule") return 4;
  if (t.etat === "pause" || t.enPause) return 1;
  if (!t.total) return 2;
  return 0;
}

function valeurTri(t, mode, now) {
  if (mode === "nom") return (t.nom || "").toLowerCase();
  if (mode === "taille") return t.total || 0;
  if (mode === "progression") return pctAffiche(t);
  if (mode === "etat") return rangEtat(t);
  if (mode === "debit") return vitesseDe(t, now);
  return t.at || t.startedAt || 0;
}

/**
 * Trie une copie de la liste selon le mode choisi.
 * Le tri est purement local : il ne change pas l'ordre réel de la file
 * côté backend (qui n'expose pas encore de priorité).
 */
function trierListe(items, mode, desc, now) {
  const copie = [...items];
  copie.sort((a, b) => {
    const va = valeurTri(a, mode, now);
    const vb = valeurTri(b, mode, now);
    let cmp;
    if (typeof va === "string" || typeof vb === "string") {
      cmp = String(va).localeCompare(String(vb), "fr");
    } else {
      cmp = (va || 0) - (vb || 0);
    }
    if (cmp === 0) cmp = (a.nom || "").localeCompare(b.nom || "", "fr");
    return desc ? -cmp : cmp;
  });
  return copie;
}

function directionTri(mode) {
  return ["recent", "taille", "progression", "debit"].includes(mode);
}

function hashInfo(t) {
  const ok = t.hash_ok === true || t.hash_ok === "true" || t.hash_ok === "ok";
  return { texte: ok ? "Vérifiée" : "Échec", cls: ok ? "good" : "bad" };
}

// ════════════════════════════════════════════════════════════
// Arborescence (dossiers dépliables)
// ════════════════════════════════════════════════════════════

/**
 * Regroupe les transferts d'un même dossier (même préfixe de nom) pour
 * afficher une ligne parente dépliable. On ne regroupe pas les placeholders
 * de dossier seuls : ils ont déjà leur propre ligne.
 */
function grouperListe(liste) {
  const groupes = new Map();
  const elements = [];
  for (const t of liste) {
    const racine = t.groupe || (t.nom || "").split("/")[0];
    const aPrefixe = !!(t.groupe || (t.nom || "").includes("/"));
    // Un dossier explicite est déjà une entité : pas de regroupement.
    if (!aPrefixe || t.estDossier) {
      elements.push({ type: "t", cle: cle(t), t });
      continue;
    }
    const cleG = `${t.sens || "?"}|${t.pair_pseudo || "?"}|${racine}`;
    let g = groupes.get(cleG);
    if (!g) {
      g = { type: "g", cle: cleG, nom: racine, items: [] };
      groupes.set(cleG, g);
      elements.push(g);
    }
    g.items.push(t);
  }
  // Une ligne unique préfixée reste une ligne simple : on ne crée un
  // groupe que s'il y a réellement plusieurs fichiers (ou un groupe
  // explicite transmis par le composeur).
  return elements
    .map((el) =>
      el.type === "g" && el.items.length < 2 && !el.items[0]?.groupe
        ? { type: "t", cle: cle(el.items[0]), t: el.items[0] }
        : el
    )
    .filter(Boolean);
}

function pctGroupe(g) {
  const total = g.items.reduce((s, t) => s + (t.total || 0), 0);
  const envoye = g.items.reduce((s, t) => s + (t.envoye || 0), 0);
  if (!total) return 0;
  return Math.min(100, Math.round((envoye / total) * 100));
}

function pctAfficheGroupe(g) {
  if (g.items.every((t) => t.etat === "termine" && t.ok !== false)) return 100;
  return pctGroupe(g);
}

function etatGroupe(g) {
  if (g.items.some((t) => t.etat === "actif" || t.etat === "pause")) {
    return g.items.some((t) => t.etat === "actif" && t.total)
      ? { label: "En cours", cls: "run" }
      : { label: "En attente", cls: "wait" };
  }
  if (g.items.every((t) => estEchec(t))) return { label: "Échec", cls: "err" };
  if (g.items.some((t) => t.etat === "annule")) return { label: "Partiel", cls: "err" };
  return { label: "Terminé", cls: "ok" };
}

function tailleGroupe(g) {
  const total = g.items.reduce((s, t) => s + (t.total || 0), 0);
  const envoye = g.items.reduce((s, t) => s + (t.envoye || 0), 0);
  return { envoye, total };
}

function vitesseGroupe(g) {
  return g.items.reduce((s, t) => s + vitesseDe(t, horloge), 0);
}

function basculerGroupe(cleG) {
  const s = new Set(groupesOuverts);
  if (s.has(cleG)) s.delete(cleG);
  else s.add(cleG);
  groupesOuverts = s;
}

function estGroupeOuvert(cleG) {
  return groupesOuverts.has(cleG);
}

// ── Arborescence interne d'un groupe ──────────────────────

/** Chemin d'un transfert relativement à la racine du groupe. */
function relatifDansGroupe(t, groupe) {
  const nom = t.nom || "";
  if (!groupe) return nom;
  if (nom.startsWith(`${groupe}/`)) return nom.slice(groupe.length + 1);
  return nom;
}

/** Compare deux chemins segment par segment (dossiers avant leurs enfants). */
function comparerChemins(a, b) {
  const pa = a.split("/");
  const pb = b.split("/");
  const n = Math.min(pa.length, pb.length);
  for (let i = 0; i < n; i++) {
    if (pa[i] !== pb[i]) {
      return pa[i].localeCompare(pb[i], "fr", { numeric: true });
    }
  }
  return pa.length - pb.length;
}

/**
 * Aplatit l'arborescence d'un groupe en nœuds dossier/fichier triés.
 * Les sous-dossiers repliés masquent leurs descendants.
 */
function arbreGroupe(g) {
  const dossiers = new Map();
  const fichiers = [];

  for (const t of g.items) {
    const rel = relatifDansGroupe(t, g.nom);
    if (!rel) continue;
    const parts = rel.split("/");

    for (let i = 1; i < parts.length; i++) {
      const d = parts.slice(0, i).join("/");
      if (!dossiers.has(d)) {
        dossiers.set(d, {
          type: "dir",
          key: `d|${d}`,
          relatif: d,
          nom: parts[i - 1],
          niveau: i,
          items: [],
        });
      }
      dossiers.get(d).items.push(t);
    }

    fichiers.push({
      type: "file",
      key: `f|${cle(t)}`,
      relatif: rel,
      nom: parts[parts.length - 1],
      niveau: parts.length,
      t,
    });
  }

  const noeuds = [...dossiers.values(), ...fichiers].sort((a, b) =>
    comparerChemins(a.relatif, b.relatif)
  );

  return noeuds.filter((n) => {
    const parts = n.relatif.split("/");
    for (let i = 1; i < parts.length; i++) {
      const ancetre = parts.slice(0, i).join("/");
      if (sousGroupesFermes.has(`${g.cle}|${ancetre}`)) return false;
    }
    return true;
  });
}

function estSousGroupeOuvert(g, relatif) {
  return !sousGroupesFermes.has(`${g.cle}|${relatif}`);
}

function basculerSousGroupe(g, relatif) {
  const k = `${g.cle}|${relatif}`;
  const s = new Set(sousGroupesFermes);
  if (s.has(k)) s.delete(k);
  else s.add(k);
  sousGroupesFermes = s;
}

function sousGroupeToutCoche(g, node) {
  return (
    node.items.length > 0 && node.items.every((t) => selection.has(cle(t)))
  );
}

function sousGroupePartiel(g, node) {
  const n = node.items.filter((t) => selection.has(cle(t))).length;
  return n > 0 && n < node.items.length;
}

function toggleSousGroupeSel(g, node, e) {
  if (e) e.stopPropagation();
  const s = new Set(selection);
  const tout = sousGroupeToutCoche(g, node);
  for (const t of node.items) {
    if (tout) s.delete(cle(t));
    else s.add(cle(t));
  }
  selection = s;
}

function pctSousGroupe(node) {
  const total = node.items.reduce((s, t) => s + (t.total || 0), 0);
  const envoye = node.items.reduce((s, t) => s + (t.envoye || 0), 0);
  if (!total) return 0;
  return Math.min(100, Math.round((envoye / total) * 100));
}

function tailleSousGroupe(node) {
  return {
    envoye: node.items.reduce((s, t) => s + (t.envoye || 0), 0),
    total: node.items.reduce((s, t) => s + (t.total || 0), 0),
  };
}

function etatSousGroupe(node) {
  if (node.items.some((t) => t.etat === "actif" || t.etat === "pause")) {
    return node.items.some((t) => t.etat === "actif" && t.total)
      ? { label: "En cours", cls: "run" }
      : { label: "En attente", cls: "wait" };
  }
  if (node.items.every((t) => estEchec(t))) return { label: "Échec", cls: "err" };
  if (node.items.some((t) => t.etat === "annule")) return { label: "Partiel", cls: "err" };
  return { label: "Terminé", cls: "ok" };
}

// ── Actions au niveau d'un dossier ────────────────────────

function groupeEnCours(g) {
  return g.items.some((t) => t.etat === "actif" || t.etat === "pause");
}

function groupePausables(g) {
  return g.items.filter((t) => t.sens === "envoi" && t.etat === "actif");
}

function groupeReprenables(g) {
  return g.items.filter((t) => t.sens === "envoi" && t.etat === "pause");
}

function groupeRelancables(g) {
  return g.items.filter((t) => estEchec(t) && t.sens === "envoi" && !!t.chemin);
}

function groupeChemin(g) {
  return g.items.find((t) => t.chemin)?.chemin || "";
}

async function pauseGroupe(g, reprendre = false) {
  const cibles = reprendre ? groupeReprenables(g) : groupePausables(g);
  for (const t of cibles) await agirPause(t);
}

function annulerGroupe(g) {
  const actifs = g.items.filter((t) => t.etat === "actif" || t.etat === "pause");
  if (!actifs.length) return;
  demanderConfirmation(
    "Annuler le dossier",
    `Annuler les ${actifs.length} transfert(s) encore en cours de « ${g.nom} » ?`,
    "Tout annuler",
    async () => {
      for (const t of actifs) await annulerUn(t);
    }
  );
}

function retirerGroupe(g) {
  const keys = new Set(g.items.map(cle));
  updateTermines((list) => list.filter((x) => !keys.has(cle(x))));
  const s = new Set(selection);
  for (const k of keys) s.delete(k);
  selection = s;
  if (keys.has(selectedKey)) selectedKey = null;
}

function ouvrirDossierGroupe(g) {
  const t = g.items.find((x) => x.chemin);
  if (!t) return;
  const dossier = t.estDossier ? t.chemin : parentDir(t.chemin);
  tauri.fichiers
    .ouvrir_dossier(dossier)
    .catch((e) => toast("Erreur", `Ouvrir dossier : ${e.message || e}`, "error"));
}

function copierCheminsGroupe(g) {
  const chemins = g.items.map((t) => t.chemin).filter(Boolean);
  copierTexte(chemins.join("\n"), "Chemins copiés");
}

function relancerGroupe(g) {
  relancerListe(groupeRelancables(g));
}

function groupeToutCoche(g) {
  return g.items.length > 0 && g.items.every((t) => selection.has(cle(t)));
}

function groupePartiel(g) {
  const n = g.items.filter((t) => selection.has(cle(t))).length;
  return n > 0 && n < g.items.length;
}

function toggleGroupeSel(g, e) {
  if (e) e.stopPropagation();
  const s = new Set(selection);
  const tout = groupeToutCoche(g);
  for (const t of g.items) {
    if (tout) s.delete(cle(t));
    else s.add(cle(t));
  }
  selection = s;
}

function basculerAutoAccept() {
  if (!pair) return;
  const nv = !autoAcceptActif;
  setAutoAccept(pair, nv);
  toast(
    nv ? "Auto-acceptation activée" : "Auto-acceptation désactivée",
    nv
      ? `Les demandes de ${pair.nom} seront acceptées automatiquement.`
      : `Les demandes de ${pair.nom} repasseront par la confirmation.`,
    nv ? "success" : "info"
  );
}

// ── File priorisée ─────────────────────────────────────────

const PRIORITES = [
  { id: "haute", label: "Haute" },
  { id: "normale", label: "Normale" },
  { id: "basse", label: "Basse" },
];

// ════════════════════════════════════════════════════════════
// Exclusions d'un envoi de dossier
// ════════════════════════════════════════════════════════════
//
// Avant d'envoyer un dossier, l'utilisateur choisit ce qu'il ne veut pas
// transférer. Les motifs portent sur les segments du chemin relatif
// (node_modules, .git, …) ou sur l'extension. Les exclusions par défaut
// évitent d'expédier les dépendances et artefacts de build les plus
// courants ; elles restent désactivables dossier par dossier.

const PRESETS_EXCLUSION = [
  {
    id: "node_modules",
    label: "node_modules",
    defaut: true,
    match: (rel) => rel.split("/").includes("node_modules"),
  },
  {
    id: "git",
    label: ".git",
    defaut: true,
    match: (rel) => rel.split("/").includes(".git"),
  },
  {
    id: "dist",
    label: "dist / build",
    defaut: true,
    match: (rel) => {
      const segs = rel.split("/");
      return segs.includes("dist") || segs.includes("build");
    },
  },
  {
    id: "target",
    label: "target",
    defaut: true,
    match: (rel) => rel.split("/").includes("target"),
  },
  {
    id: "next",
    label: ".next / out",
    defaut: true,
    match: (rel) => {
      const segs = rel.split("/");
      return segs.includes(".next") || segs.includes("out");
    },
  },
  {
    id: "pycache",
    label: "__pycache__",
    defaut: true,
    match: (rel) => rel.split("/").includes("__pycache__"),
  },
  {
    id: "venv",
    label: ".venv / venv",
    defaut: true,
    match: (rel) => {
      const segs = rel.split("/");
      return segs.includes(".venv") || segs.includes("venv");
    },
  },
  {
    id: "idea",
    label: ".idea",
    defaut: false,
    match: (rel) => rel.split("/").includes(".idea"),
  },
  {
    id: "vscode",
    label: ".vscode",
    defaut: false,
    match: (rel) => rel.split("/").includes(".vscode"),
  },
  {
    id: "logs",
    label: "Journaux .log",
    defaut: false,
    match: (rel) => /\.log$/i.test(rel),
  },
  {
    id: "temporaires",
    label: "Fichiers temporaires",
    defaut: false,
    match: (rel) =>
      /(^|\/)(\.DS_Store|Thumbs\.db)$/i.test(rel) ||
      /\.(tmp|temp|bak|swp)$/i.test(rel) ||
      rel.endsWith("~"),
  },
];

function prioriteLabel(p) {
  return PRIORITES.find((x) => x.id === p)?.label || "Normale";
}

function deplacerDansFile(job, direction) {
  if (!pair) return;
  deplacerJob(job.id, direction, (j) => j.pairId === pair.id);
}

function changerPrioriteJob(job, priorite) {
  changerPriorite(job.id, priorite);
}

function retirerJobFile(job) {
  retirerJob(job.id);
}

function viderFilePair() {
  if (!pair) return;
  for (const j of jobsPair) retirerJob(j.id);
  toast("File vidée", `${jobsPair.length} envoi(s) retiré(s) de la file.`, "info");
}

// ════════════════════════════════════════════════════════════
// Sélection
// ════════════════════════════════════════════════════════════

function selectionner(t) {
  const k = cle(t);
  selectedKey = selectedKey === k ? null : k;
}

function toggleSel(t, e) {
  if (e) e.stopPropagation();
  const s = new Set(selection);
  const k = cle(t);
  if (s.has(k)) s.delete(k);
  else s.add(k);
  selection = s;
}

function toutSelectionner() {
  const s = new Set(selection);
  if (toutCoche) {
    for (const t of visibles) s.delete(cle(t));
  } else {
    for (const t of visibles) s.add(cle(t));
  }
  selection = s;
}

function viderSelection() {
  selection = new Set();
}

// ════════════════════════════════════════════════════════════
// Envoi
// ════════════════════════════════════════════════════════════

async function sendPaths(paths, peer, dest = "", priorite = "normale") {
  if (!peer) {
    toast("Aucun pair", "Connecte un appareil avant d'envoyer.", "warning");
    return;
  }

  const items = [];
  for (const path of paths) {
    let estDossier = false;
    try {
      estDossier = await tauri.fichiers.est_dossier(path);
    } catch {
      // on suppose un fichier si le backend ne répond pas
    }
    items.push({ path, nom: baseName(path), dossier: estDossier });
  }

  // Tout passe par la file priorisée : l'ordre choisi par l'utilisateur
  // est l'ordre réel d'envoi (un envoi à la fois par pair).
  const jobs = construireJobs({
    pairId: peer.id,
    pairPseudo: peer.nom,
    dest,
    priorite,
    items,
  });
  if (!jobs.length) {
    toast("Rien à envoyer", "La sélection est vide.", "warning");
    return;
  }
  ajouterJobs(jobs);
}

async function envoyerDepuisDrop(paths) {
  if (!pair) {
    toast(
      "Aucun pair",
      "Ouvre la page Transferts depuis un pair pour lui envoyer des fichiers.",
      "warning"
    );
    return;
  }
  if (!pairConnecte) {
    toast(
      "Pair non connecté",
      `Connecte ${pair.nom} avant d'envoyer des fichiers.`,
      "warning"
    );
    return;
  }

  // Un dossier déposé ne part jamais tel quel : on ouvre le processus de
  // sélection pour choisir les fichiers et appliquer les exclusions.
  let contientDossier = false;
  for (const p of paths) {
    try {
      if (await tauri.fichiers.est_dossier(p)) {
        contientDossier = true;
        break;
      }
    } catch {}
  }

  if (contientDossier) {
    openComposer();
    for (const p of paths) await ajouterChemin(p);
    return;
  }

  await sendPaths(paths, pair, "");
}

function openComposer() {
  if (!pair) return;
  composerPaths = [];
  composerDest = "";
  composerBusy = false;
  composerPriorite = "normale";
  composerArbresOuverts = new Set();
  composerToutAfficher = new Set();
  composerStep = 1;
  composerOpen = true;
}

function fermerComposer() {
  if (composerBusy) return;
  composerOpen = false;
}

function majComposerItem(path, patch) {
  composerPaths = composerPaths.map((p) =>
    p.path === path ? { ...p, ...patch } : p
  );
}

async function ajouterChemin(path, dossier = null) {
  if (!path || composerPaths.some((p) => p.path === path)) return;
  let estDossier = dossier === true;
  if (dossier === null) {
    try {
      estDossier = await tauri.fichiers.est_dossier(path);
    } catch {
      estDossier = false;
    }
  }

  const item = {
    path,
    nom: baseName(path),
    dossier: estDossier,
    entries: null,
    selection: new Set(),
    // Exclusions par défaut : l'utilisateur peut les retirer dossier par dossier.
    ignores: new Set(
      PRESETS_EXCLUSION.filter((p) => p.defaut).map((p) => p.id)
    ),
    reintegres: new Set(),
    treeLoading: false,
    treeError: "",
  };
  composerPaths = [...composerPaths, item];
  if (!estDossier) return;

  // Charge l'arborescence pour permettre une sélection partielle.
  majComposerItem(path, { treeLoading: true });
  try {
    const entrees = await tauri.fichiers.lister_arborescence(path);
    const fichiers = (entrees || []).filter((e) => !e.est_dossier);
    majComposerItem(path, {
      entries: entrees || [],
      selection: new Set(fichiers.map((e) => e.relatif)),
      treeLoading: false,
    });
  } catch (e) {
    majComposerItem(path, {
      treeLoading: false,
      treeError: String(e.message || e),
    });
    toast(
      "Arborescence indisponible",
      `Le dossier sera envoyé en entier : ${e.message || e}`,
      "warning"
    );
  }
}

async function choisirFichiers() {
  try {
    const files = await tauri.fichiers.pick_files();
    for (const f of files || []) await ajouterChemin(f);
  } catch (e) {
    toast("Erreur", `Sélection échouée : ${e.message || e}`, "error");
  }
}

async function choisirDossier() {
  try {
    const dossier = await tauri.fichiers.pick_folder();
    if (dossier) await ajouterChemin(dossier, true);
  } catch (e) {
    toast("Erreur", `Sélection échouée : ${e.message || e}`, "error");
  }
}

// ── Sélection partielle dans un dossier ────────────────────

// ── Sélection partielle et exclusions dans un dossier ─────

function fichiersDossierItem(item) {
  return (item.entries || []).filter((e) => !e.est_dossier);
}

function presetParId(id) {
  return PRESETS_EXCLUSION.find((p) => p.id === id);
}

function presetActif(item, id) {
  return !!item.ignores?.has(id);
}

/** Un fichier est-il exclu par un motif actif (sauf réintégration manuelle) ? */
function estIgnore(item, fichier) {
  if (!item.ignores?.size) return false;
  if (item.reintegres?.has(fichier.relatif)) return false;
  for (const id of item.ignores) {
    const preset = presetParId(id);
    if (preset && preset.match(fichier.relatif)) return true;
  }
  return false;
}

function presetCount(item, id) {
  const preset = presetParId(id);
  if (!preset) return 0;
  return fichiersDossierItem(item).filter((f) => preset.match(f.relatif)).length;
}

function presetsDisponibles(item) {
  return PRESETS_EXCLUSION.map((p) => ({
    ...p,
    count: presetCount(item, p.id),
  })).filter((p) => p.count > 0);
}

function basculerPreset(item, id) {
  const ignores = new Set(item.ignores || []);
  const reintegres = new Set(item.reintegres || []);
  if (ignores.has(id)) {
    ignores.delete(id);
  } else {
    ignores.add(id);
    // Une exclusion réactivée reprend les fichiers réintégrés manuellement.
    const preset = presetParId(id);
    if (preset) {
      for (const f of fichiersDossierItem(item)) {
        if (preset.match(f.relatif)) reintegres.delete(f.relatif);
      }
    }
  }
  majComposerItem(item.path, { ignores, reintegres });
}

function reintegrerTout(item) {
  majComposerItem(item.path, {
    ignores: new Set(),
    reintegres: new Set(),
  });
}

function fichiersEffectifs(item) {
  return fichiersDossierItem(item).filter((f) => !estIgnore(item, f));
}

function fichiersChoisis(item) {
  return fichiersEffectifs(item).filter((f) => item.selection?.has(f.relatif));
}

function fichiersSousDossier(item, dossier) {
  const prefixe = dossier ? `${dossier}/` : "";
  return fichiersDossierItem(item).filter((e) =>
    e.relatif.startsWith(prefixe)
  );
}

function dossierToutCoche(item, dossier) {
  const fichiers = fichiersSousDossier(item, dossier).filter(
    (f) => !estIgnore(item, f)
  );
  return (
    fichiers.length > 0 &&
    fichiers.every((f) => item.selection?.has(f.relatif))
  );
}

function dossierPartiel(item, dossier) {
  const fichiers = fichiersSousDossier(item, dossier).filter(
    (f) => !estIgnore(item, f)
  );
  const n = fichiers.filter((f) => item.selection?.has(f.relatif)).length;
  return n > 0 && n < fichiers.length;
}

function toggleFichierItem(item, relatif) {
  const s = new Set(item.selection || []);
  const reintegres = new Set(item.reintegres || []);
  const fichier = fichiersDossierItem(item).find((f) => f.relatif === relatif);

  if (s.has(relatif) && !(fichier && estIgnore(item, fichier))) {
    s.delete(relatif);
  } else {
    s.add(relatif);
    // Cliquer un fichier exclu le réintègre explicitement.
    if (fichier && estIgnore(item, fichier)) reintegres.add(relatif);
  }
  majComposerItem(item.path, { selection: s, reintegres });
}

function toggleDossierItem(item, dossier) {
  const fichiers = fichiersSousDossier(item, dossier).filter(
    (f) => !estIgnore(item, f)
  );
  const s = new Set(item.selection || []);
  const tout = dossierToutCoche(item, dossier);
  for (const f of fichiers) {
    if (tout) s.delete(f.relatif);
    else s.add(f.relatif);
  }
  majComposerItem(item.path, { selection: s });
}

function toutSelectionnerItem(item, actif) {
  const fichiers = fichiersEffectifs(item);
  majComposerItem(item.path, {
    selection: actif ? new Set(fichiers.map((f) => f.relatif)) : new Set(),
  });
}

/** Construit les nœuds (dossiers + fichiers) triés pour l'affichage. */
function noeudsArbre(item) {
  const entrees = item.entries || [];
  const dossiers = new Set();
  for (const e of entrees) {
    const parts = e.relatif.split("/");
    for (let i = 1; i < parts.length; i++) {
      dossiers.add(parts.slice(0, i).join("/"));
    }
  }
  const noeuds = [];
  for (const d of dossiers) {
    noeuds.push({
      type: "dir",
      relatif: d,
      nom: d.split("/").pop(),
      profondeur: d.split("/").length - 1,
    });
  }
  for (const e of entrees) {
    if (e.est_dossier) continue;
    noeuds.push({
      type: "file",
      relatif: e.relatif,
      nom: e.nom,
      chemin: e.chemin,
      taille: e.taille,
      profondeur: e.relatif.split("/").length - 1,
      ignore: estIgnore(item, e),
    });
  }
  noeuds.sort((a, b) =>
    a.relatif.localeCompare(b.relatif, "fr", { numeric: true })
  );
  return noeuds;
}

function noeudsVisibles(item) {
  const tous = noeudsArbre(item);
  if (composerToutAfficher.has(item.path)) return tous;
  return tous.slice(0, 400);
}

function basculerArbreComposer(path) {
  const s = new Set(composerArbresOuverts);
  if (s.has(path)) s.delete(path);
  else s.add(path);
  composerArbresOuverts = s;
}

function basculerToutAfficherComposer(path) {
  const s = new Set(composerToutAfficher);
  if (s.has(path)) s.delete(path);
  else s.add(path);
  composerToutAfficher = s;
}

function compteurSelectionItem(item) {
  const total = fichiersDossierItem(item).length;
  const ignores = fichiersDossierItem(item).filter((f) =>
    estIgnore(item, f)
  ).length;
  const choisis = fichiersChoisis(item).length;
  return { choisis, total, ignores };
}

// ── Processus d'envoi (3 étapes) ──────────────────────────

function itemSelectionVide(p) {
  if (!p.dossier || !p.entries?.length) return false;
  return fichiersChoisis(p).length === 0;
}

function verifierContenu(silencieux = false) {
  if (!composerPaths.length) {
    if (!silencieux) {
      toast(
        "Aucun contenu",
        "Ajoute au moins un fichier ou un dossier avant de continuer.",
        "warning"
      );
    }
    return false;
  }
  const vide = composerPaths.find(itemSelectionVide);
  if (vide) {
    if (!silencieux) {
      toast(
        "Sélection vide",
        `Aucun fichier coché dans « ${vide.nom} ». Désactive une exclusion ou coche des fichiers.`,
        "warning"
      );
    }
    return false;
  }
  return true;
}

function resumeComposer(paths = composerPaths) {
  let dossiers = 0;
  let fichiers = 0;
  let ignores = 0;
  let taille = 0;
  let tailleInconnue = false;

  for (const p of paths) {
    if (p.dossier) {
      dossiers++;
      if (p.entries?.length) {
        const tous = fichiersDossierItem(p);
        ignores += tous.filter((f) => estIgnore(p, f)).length;
        for (const f of fichiersChoisis(p)) {
          fichiers++;
          taille += f.taille || 0;
        }
      } else {
        tailleInconnue = true;
      }
    } else {
      fichiers++;
      tailleInconnue = true;
    }
  }
  return { dossiers, fichiers, ignores, taille, tailleInconnue };
}

function allerEtape(n) {
  if (n === composerStep) return;
  if (n > composerStep && !verifierContenu()) return;
  composerStep = n;
}

function etapeSuivante() {
  if (composerStep === 1) {
    if (!verifierContenu()) return;
    composerStep = 2;
    return;
  }
  if (composerStep === 2) {
    composerStep = 3;
    return;
  }
  envoyerComposer();
}

async function envoyerComposer() {
  if (!pair || !composerPaths.length) return;
  if (!pairConnecte) {
    toast("Pair non connecté", `Connecte ${pair.nom} avant d'envoyer.`, "warning");
    return;
  }
  if (composerBusy) return;

  const dest = composerDest.trim();

  if (!verifierContenu()) return;

  const items = composerPaths.map((p) => ({
    path: p.path,
    nom: p.nom,
    dossier: p.dossier,
    entries: p.entries,
    // On ne transmet que les fichiers réellement retenus : les exclusions
    // transforment un envoi de dossier complet en envoi fichier par fichier.
    selection:
      p.dossier && p.entries?.length
        ? new Set(fichiersChoisis(p).map((f) => f.relatif))
        : p.selection,
  }));

  const jobs = construireJobs({
    pairId: pair.id,
    pairPseudo: pair.nom,
    dest,
    priorite: composerPriorite,
    items,
  });

  if (!jobs.length) {
    toast("Rien à envoyer", "La sélection ne contient aucun fichier.", "warning");
    return;
  }

  ajouterJobs(jobs);
  const dossiers = items.filter((i) => i.dossier).length;
  toast(
    "Ajouté à la file",
    `${jobs.length} envoi${jobs.length > 1 ? "s" : ""}${
      dossiers ? ` (${dossiers} dossier${dossiers > 1 ? "s" : ""})` : ""
    } · priorité ${prioriteLabel(composerPriorite).toLowerCase()}`,
    "success"
  );

  composerOpen = false;
  composerPaths = [];
  composerDest = "";
  composerPriorite = "normale";
  composerArbresOuverts = new Set();
  composerToutAfficher = new Set();
  composerStep = 1;
}

// ════════════════════════════════════════════════════════════
// Actions sur les transferts
// ════════════════════════════════════════════════════════════

async function agirPause(t) {
  const enPause = t.etat === "pause" || t.enPause;

  if (enPause) reprendreTransfert(t.nom, t.pair_pseudo);
  else mettreEnPause(t.nom, t.pair_pseudo);

  try {
    if (enPause) await tauri.fichiers.reprendre(pair?.id, t.nom);
    else await tauri.fichiers.pause(pair?.id, t.nom);
  } catch (e) {
    if (enPause) mettreEnPause(t.nom, t.pair_pseudo);
    else reprendreTransfert(t.nom, t.pair_pseudo);
    toast("Erreur", `Pause/reprise : ${e.message || e}`, "error");
  }
}

async function annulerUn(t) {
  try {
    await tauri.fichiers.annuler(pair?.id, t.nom);
    toast("Annulation demandée", t.nom, "info");
  } catch (e) {
    toast("Erreur", `Annulation : ${e.message || e}`, "error");
  }
}

function annuler(t) {
  demanderConfirmation(
    "Annuler le transfert",
    `Annuler le transfert de « ${t.nom} » ? Les données déjà transférées peuvent être conservées par le pair selon son état.`,
    "Annuler le transfert",
    () => annulerUn(t)
  );
}

async function pauseGlobale() {
  const cibles = actifsPair.filter(
    (t) => t.sens === "envoi" && t.etat !== "pause"
  );
  if (cibles.length) {
    for (const t of cibles) await agirPause(t);
    return;
  }
  const reprises = actifsPair.filter(
    (t) => t.sens === "envoi" && t.etat === "pause"
  );
  for (const t of reprises) await agirPause(t);
}

async function pauseSelection() {
  for (const t of selPausables) await agirPause(t);
}

async function reprendreSelection() {
  for (const t of selReprisables) await agirPause(t);
}

function annulerSelection() {
  if (!selActifs.length) return;
  demanderConfirmation(
    "Annuler la sélection",
    `Annuler ${selActifs.length} transfert(s) actif(s) ?`,
    "Tout annuler",
    async () => {
      for (const t of selActifs) await annulerUn(t);
    }
  );
}

function retirer(t) {
  updateTermines((list) => list.filter((x) => cle(x) !== cle(t)));
  if (selectedKey === cle(t)) selectedKey = null;
  const s = new Set(selection);
  s.delete(cle(t));
  selection = s;
}

function retirerSelection() {
  if (!selTermines.length) return;
  const keys = new Set(selTermines.map(cle));
  updateTermines((list) => list.filter((x) => !keys.has(cle(x))));
  selection = new Set();
  selectedKey = null;
}

// ════════════════════════════════════════════════════════════
// Confirmation maison (remplace window.confirm)
// ════════════════════════════════════════════════════════════

function demanderConfirmation(titre, message, label, action, danger = true) {
  confirmAction = { titre, message, label, action, danger };
  tick().then(() => confirmBtnEl?.focus());
}

function fermerConfirmation() {
  if (confirmBusy) return;
  confirmAction = null;
}

async function executerConfirmation() {
  if (!confirmAction || confirmBusy) return;
  const action = confirmAction.action;
  confirmBusy = true;
  try {
    await action();
  } finally {
    confirmBusy = false;
    confirmAction = null;
  }
}

// ════════════════════════════════════════════════════════════
// Presse-papiers
// ════════════════════════════════════════════════════════════

async function ecrirePressePapiers(texte) {
  if (navigator.clipboard?.writeText) {
    await navigator.clipboard.writeText(texte);
    return;
  }
  const ta = document.createElement("textarea");
  ta.value = texte;
  ta.style.position = "fixed";
  ta.style.opacity = "0";
  document.body.appendChild(ta);
  ta.select();
  const ok = document.execCommand("copy");
  ta.remove();
  if (!ok) throw new Error("Presse-papiers indisponible");
}

async function copierTexte(texte, titre = "Copié") {
  if (!texte) {
    toast("Rien à copier", "Le contenu est vide.", "warning");
    return;
  }
  try {
    await ecrirePressePapiers(texte);
    toast(titre, texte.length > 120 ? `${texte.length} caractères copiés` : texte, "success");
  } catch (e) {
    toast("Copie impossible", String(e.message || e), "error");
  }
}

function copierChemin(t) {
  if (!t?.chemin) {
    toast("Chemin indisponible", "Ce transfert n'expose pas de chemin local.", "warning");
    return;
  }
  copierTexte(t.chemin, "Chemin copié");
}

function copierCheminsSelection() {
  const chemins = selChemins.map((t) => t.chemin);
  copierTexte(chemins.join("\n"), "Chemins copiés");
}

// ════════════════════════════════════════════════════════════
// Relance, dossier de réception
// ════════════════════════════════════════════════════════════

async function relancerListe(liste) {
  if (!pair) return;
  if (!pairConnecte) {
    toast(
      "Pair non connecté",
      `Connecte ${pair.nom} avant de relancer un envoi.`,
      "warning"
    );
    return;
  }

  const cibles = [];
  const vus = new Set();
  for (const t of liste) {
    // Seuls les envois disposant encore de leur fichier local peuvent être
    // réexpédiés. Un transfert reçu ne peut pas être « relancé » tel quel.
    if (t.sens !== "envoi" || !t.chemin) continue;
    const sig = `${t.pair_pseudo || ""}|${t.chemin}`;
    if (vus.has(sig)) continue;
    vus.add(sig);
    cibles.push(t);
  }
  const ignorees = liste.length - cibles.length;

  if (!cibles.length) {
    toast(
      "Relance impossible",
      "Aucun envoi en échec ne dispose d'un chemin local.",
      "warning"
    );
    return;
  }

  let relances = 0;
  for (const t of cibles) {
    await sendPaths([t.chemin], pair, "");
    relances++;
  }

  if (ignorees > 0) {
    toast(
      "Relance",
      `${relances} transfert(s) relancé(s), ${ignorees} ignoré(s) (réception ou chemin local absent).`,
      "warning"
    );
  } else {
    toast("Relance", `${relances} transfert(s) relancé(s).`, "success");
  }
}

function relancerEchecs() {
  relancerListe(terminesPair.filter((t) => estEchec(t) && t.sens === "envoi"));
}

function relancerSelection() {
  relancerListe(selRelancables);
}

async function ouvrirReception() {
  try {
    const chemin = receptionPath || (await tauri.fichiers.dossier_reception());
    if (!chemin) throw new Error("Dossier de réception inconnu");
    receptionPath = chemin;
    await tauri.fichiers.ouvrir_dossier(chemin);
  } catch (e) {
    toast("Dossier de réception", String(e.message || e), "error");
  }
}

async function renvoyer(t) {
  if (!t.chemin) {
    toast("Chemin indisponible", "Impossible de renvoyer cet élément.", "warning");
    return;
  }
  if (!pair) {
    toast("Aucun pair", "Ouvre la page Transferts depuis un pair.", "warning");
    return;
  }
  if (!pairConnecte) {
    toast("Pair non connecté", `Connecte ${pair.nom} avant de renvoyer.`, "warning");
    return;
  }
  await sendPaths([t.chemin], pair, "");
}

async function ouvrirFichier(t) {
  if (!t.chemin) {
    toast("Chemin indisponible", "Ce transfert n'expose pas de chemin local.", "warning");
    return;
  }
  try {
    await tauri.fichiers.ouvrir_fichier(t.chemin);
  } catch (e) {
    toast("Erreur", `Ouvrir fichier : ${e.message || e}`, "error");
  }
}

async function ouvrirDossier(t) {
  if (!t.chemin) {
    toast("Chemin indisponible", "Ce transfert n'expose pas de chemin local.", "warning");
    return;
  }
  const dossier = t.estDossier ? t.chemin : parentDir(t.chemin);
  try {
    await tauri.fichiers.ouvrir_dossier(dossier);
  } catch (e) {
    toast("Erreur", `Ouvrir dossier : ${e.message || e}`, "error");
  }
}

// ════════════════════════════════════════════════════════════
// Raccourcis clavier
// ════════════════════════════════════════════════════════════

function estChampSaisie(el) {
  if (!el) return false;
  const tag = el.tagName;
  return (
    tag === "INPUT" ||
    tag === "TEXTAREA" ||
    tag === "SELECT" ||
    el.isContentEditable
  );
}

function onKeydown(e) {
  if (e.key === "Escape") {
    if (confirmAction) {
      e.preventDefault();
      fermerConfirmation();
      return;
    }
    if (composerOpen) {
      e.preventDefault();
      fermerComposer();
      return;
    }
    if (selectedKey) {
      e.preventDefault();
      selectedKey = null;
      return;
    }
    if (selection.size) {
      e.preventDefault();
      viderSelection();
      return;
    }
  }

  if (estChampSaisie(e.target)) return;

  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
    e.preventDefault();
    rechercheEl?.focus();
    rechercheEl?.select?.();
    return;
  }
  if (e.key === "/") {
    e.preventDefault();
    rechercheEl?.focus();
    return;
  }
  if (e.code === "Space" && selection.size) {
    e.preventDefault();
    if (selPausables.length) pauseSelection();
    else if (selReprisables.length) reprendreSelection();
    return;
  }
  if ((e.key === "Delete" || e.key === "Backspace") && selTermines.length) {
    e.preventDefault();
    retirerSelection();
  }
}

// ════════════════════════════════════════════════════════════
// Cycle de vie
// ════════════════════════════════════════════════════════════

onMount(async () => {
  horlogeTimer = setInterval(() => {
    if (document.hidden) return;
    horloge = Date.now();
  }, 1000);

  tauri.fichiers
    .dossier_reception()
    .then((p) => {
      if (p) receptionPath = p;
    })
    .catch(() => {});

  try {
    dragUnlisten = await getCurrentWebview().onDragDropEvent(async (event) => {
      const type = event.payload.type;
      if (type === "over" || type === "enter") {
        isDragging = true;
      } else if (type === "leave") {
        isDragging = false;
      } else if (type === "drop") {
        isDragging = false;
        const paths = event.payload.paths || [];
        if (paths.length > 0) await envoyerDepuisDrop(paths);
      }
    });
  } catch (e) {
    console.warn("[drag-drop] non disponible:", e);
  }
});

onDestroy(() => {
  if (dragUnlisten) dragUnlisten();
  if (horlogeTimer) clearInterval(horlogeTimer);
});
</script>

<svelte:window on:keydown={onKeydown} />

{#snippet icon(name, s = 16)}
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"
       stroke-linecap="round" stroke-linejoin="round" width={s} height={s} aria-hidden="true">
    {#if name === "arrow-left"}
      <line x1="19" y1="12" x2="5" y2="12"/>
      <polyline points="12 19 5 12 12 5"/>
    {:else if name === "arrow-right"}
      <line x1="5" y1="12" x2="19" y2="12"/>
      <polyline points="12 5 19 12 12 19"/>
    {:else if name === "upload"}
      <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>
      <polyline points="17 8 12 3 7 8"/>
      <line x1="12" y1="3" x2="12" y2="15"/>
    {:else if name === "download"}
      <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>
      <polyline points="7 10 12 15 17 10"/>
      <line x1="12" y1="15" x2="12" y2="3"/>
    {:else if name === "folder"}
      <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>
    {:else if name === "file"}
      <path d="M13 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"/>
      <polyline points="13 2 13 9 20 9"/>
    {:else if name === "inbox"}
      <polyline points="22 12 16 12 14 15 10 15 8 12 2 12"/>
      <path d="M5.45 5.11L2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/>
    {:else if name === "send"}
      <line x1="22" y1="2" x2="11" y2="13"/>
      <polygon points="22 2 15 22 11 13 2 9 22 2"/>
    {:else if name === "pause"}
      <line x1="10" y1="4" x2="10" y2="20"/>
      <line x1="14" y1="4" x2="14" y2="20"/>
    {:else if name === "play"}
      <polygon points="5 3 19 12 5 21 5 3"/>
    {:else if name === "x"}
      <line x1="18" y1="6" x2="6" y2="18"/>
      <line x1="6" y1="6" x2="18" y2="18"/>
    {:else if name === "check"}
      <polyline points="20 6 9 17 4 12"/>
    {:else if name === "search"}
      <circle cx="11" cy="11" r="8"/>
      <line x1="21" y1="21" x2="16.65" y2="16.65"/>
    {:else if name === "activity"}
      <polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/>
    {:else if name === "open"}
      <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>
      <polyline points="15 3 21 3 21 9"/>
      <line x1="10" y1="14" x2="21" y2="3"/>
    {:else if name === "retry"}
      <polyline points="23 4 23 10 17 10"/>
      <path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10"/>
    {:else if name === "trash"}
      <polyline points="3 6 5 6 21 6"/>
      <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>
      <line x1="10" y1="11" x2="10" y2="17"/>
      <line x1="14" y1="11" x2="14" y2="17"/>
    {:else if name === "history"}
      <circle cx="12" cy="12" r="10"/>
      <polyline points="12 6 12 12 16 14"/>
    {:else if name === "copy"}
      <rect x="9" y="9" width="13" height="13" rx="2" ry="2"/>
      <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>
    {:else if name === "layers"}
      <polygon points="12 2 2 7 12 12 22 7 12 2"/>
      <polyline points="2 17 12 22 22 17"/>
      <polyline points="2 12 12 17 22 12"/>
    {:else if name === "arrow-up"}
      <line x1="12" y1="19" x2="12" y2="5"/>
      <polyline points="5 12 12 5 19 12"/>
    {:else if name === "arrow-down"}
      <line x1="12" y1="5" x2="12" y2="19"/>
      <polyline points="19 12 12 19 5 12"/>
    {:else if name === "chart"}
      <line x1="18" y1="20" x2="18" y2="10"/>
      <line x1="12" y1="20" x2="12" y2="4"/>
      <line x1="6" y1="20" x2="6" y2="14"/>
    {:else if name === "connection"}
      <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/>
      <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>
    {:else if name === "chevron"}
      <polyline points="9 18 15 12 9 6"/>
    {/if}
  </svg>
{/snippet}

{#snippet transfertRow(t, profondeur = 0, nomAffiche = null)}
  {@const sel = selection.has(cle(t))}
  {@const st = etatInfo(t)}
  <div
    class="trow"
    class:selected={selectedKey === cle(t)}
    class:picked={sel}
    class:child={profondeur > 0}
    style:--depth={profondeur}
    role="button"
    tabindex="0"
    on:click={() => selectionner(t)}
    on:keydown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); e.stopPropagation(); selectionner(t); } }}
  >
    <button
      class="row-check"
      class:on={sel}
      on:click={(e) => toggleSel(t, e)}
      aria-label={sel ? "Désélectionner" : "Sélectionner"}
    >
      {#if sel}{@render icon("check", 11)}{/if}
    </button>

    <div
      class="row-icon"
      class:recv={t.sens === "reception"}
      class:done={t.etat === "termine" && t.ok !== false}
      class:err={st.cls === "err"}
    >
      {@render icon(t.estDossier ? "folder" : "file", 17)}
    </div>

    <div class="row-main">
      <div class="row-title">
        <span class="row-name" title={t.nom}>{nomAffiche || t.nom}</span>
        <span class="row-pct {st.cls}">{pctAffiche(t)} %</span>
      </div>

      <div
        class="row-bar"
        class:recv={t.sens === "reception"}
        class:done={t.etat === "termine" && t.ok !== false}
        class:err={st.cls === "err"}
      >
        <span style:width="{pctAffiche(t)}%"></span>
      </div>

      <div class="row-meta">
        <span class="meta-dir" class:recv={t.sens === "reception"}>{dirLabel(t)}</span>
        {#if profondeur === 0}
          <span class="meta-dot">·</span>
          <span class="meta-peer">{t.pair_pseudo || "—"}</span>
        {/if}
        <span class="meta-dot">·</span>
        <span>{fmtSize(t.envoye)} / {t.total ? fmtSize(t.total) : "?"}</span>
        {#if t.etat === "actif"}
          <span class="meta-speed">{fmtSpeed(vitesseDe(t, horloge))}</span>
          {#if etaDe(t, horloge)}
            <span class="meta-eta">reste {etaDe(t, horloge)}</span>
          {/if}
        {/if}
      </div>
    </div>

    <div class="row-side">
      <span class="state-badge {st.cls}">{st.label}</span>
      <div class="row-btns">
        {#if (t.etat === "actif" || t.etat === "pause") && t.sens === "envoi"}
          <button
            class="icon-btn"
            on:click|stopPropagation={() => agirPause(t)}
            title={t.etat === "pause" ? "Reprendre" : "Mettre en pause"}
            aria-label={t.etat === "pause" ? "Reprendre" : "Mettre en pause"}
          >
            {@render icon(t.etat === "pause" ? "play" : "pause", 13)}
          </button>
        {/if}
        {#if t.etat === "actif" || t.etat === "pause"}
          <button
            class="icon-btn danger"
            on:click|stopPropagation={() => annuler(t)}
            title="Annuler"
            aria-label="Annuler"
          >
            {@render icon("x", 13)}
          </button>
        {:else}
          {#if t.chemin && !t.estDossier}
            <button
              class="icon-btn"
              on:click|stopPropagation={() => ouvrirFichier(t)}
              title="Ouvrir le fichier"
              aria-label="Ouvrir le fichier"
            >
              {@render icon("open", 13)}
            </button>
          {/if}
          {#if t.chemin}
            <button
              class="icon-btn"
              on:click|stopPropagation={() => ouvrirDossier(t)}
              title="Ouvrir le dossier"
              aria-label="Ouvrir le dossier"
            >
              {@render icon("folder", 13)}
            </button>
            <button
              class="icon-btn"
              on:click|stopPropagation={() => copierChemin(t)}
              title="Copier le chemin"
              aria-label="Copier le chemin"
            >
              {@render icon("copy", 13)}
            </button>
          {/if}
          {#if t.sens === "envoi" && t.chemin}
            <button
              class="icon-btn"
              on:click|stopPropagation={() => renvoyer(t)}
              title="Renvoyer"
              aria-label="Renvoyer"
            >
              {@render icon("retry", 13)}
            </button>
          {/if}
          <button
            class="icon-btn danger"
            on:click|stopPropagation={() => retirer(t)}
            title="Retirer de la liste"
            aria-label="Retirer de la liste"
          >
            {@render icon("trash", 13)}
          </button>
        {/if}
      </div>
    </div>
  </div>
{/snippet}

{#snippet groupeRow(g)}
  {@const st = etatGroupe(g)}
  {@const taille = tailleGroupe(g)}
  {@const tout = groupeToutCoche(g)}
  {@const partiel = groupePartiel(g)}
  {@const ouvert = estGroupeOuvert(g.cle)}
  {@const pausables = groupePausables(g)}
  {@const reprenables = groupeReprenables(g)}
  {@const relancables = groupeRelancables(g)}
  {@const enCours = groupeEnCours(g)}
  <div
    class="trow folder-row"
    class:picked={tout}
    role="button"
    tabindex="0"
    aria-expanded={ouvert}
    on:click={() => basculerGroupe(g.cle)}
    on:keydown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); e.stopPropagation(); basculerGroupe(g.cle); } }}
  >
    <button
      class="row-check"
      class:on={tout}
      class:partial={partiel}
      on:click={(e) => toggleGroupeSel(g, e)}
      aria-label={tout ? "Désélectionner le dossier" : "Sélectionner le dossier"}
    >
      {#if tout}{@render icon("check", 11)}{:else if partiel}<span class="dash"></span>{/if}
    </button>

    <button
      class="folder-caret"
      class:open={ouvert}
      on:click|stopPropagation={() => basculerGroupe(g.cle)}
      aria-label={ouvert ? "Replier le dossier" : "Déplier le dossier"}
    >
      {@render icon("chevron", 13)}
    </button>

    <div class="row-icon folder">
      {@render icon("folder", 17)}
    </div>

    <div class="row-main">
      <div class="row-title">
        <span class="row-name" title={g.nom}>{g.nom}</span>
        <span class="folder-count">{g.items.length} fichier{g.items.length > 1 ? "s" : ""}</span>
        <span class="row-pct {st.cls}">{pctAfficheGroupe(g)} %</span>
      </div>

      <div
        class="row-bar"
        class:done={st.cls === "ok"}
        class:err={st.cls === "err"}
      >
        <span style:width="{pctAfficheGroupe(g)}%"></span>
      </div>

      <div class="row-meta">
        <span class="meta-dir">Dossier</span>
        <span class="meta-dot">·</span>
        <span>{fmtSize(taille.envoye)} / {taille.total ? fmtSize(taille.total) : "?"}</span>
        {#if st.cls === "run"}
          <span class="meta-speed">{fmtSpeed(vitesseGroupe(g))}</span>
        {/if}
        <span class="folder-toggle-hint">{ouvert ? "Replier" : "Déplier"}</span>
      </div>
    </div>

    <div class="row-side">
      <span class="state-badge {st.cls}">{st.label}</span>
      <div class="row-btns">
        {#if pausables.length}
          <button
            class="icon-btn"
            on:click|stopPropagation={() => pauseGroupe(g)}
            title="Suspendre les fichiers du dossier"
            aria-label="Suspendre le dossier"
          >
            {@render icon("pause", 13)}
          </button>
        {/if}
        {#if reprenables.length}
          <button
            class="icon-btn"
            on:click|stopPropagation={() => pauseGroupe(g, true)}
            title="Reprendre les fichiers du dossier"
            aria-label="Reprendre le dossier"
          >
            {@render icon("play", 13)}
          </button>
        {/if}
        {#if enCours}
          <button
            class="icon-btn danger"
            on:click|stopPropagation={() => annulerGroupe(g)}
            title="Annuler les transferts du dossier"
            aria-label="Annuler le dossier"
          >
            {@render icon("x", 13)}
          </button>
        {:else}
          <button
            class="icon-btn"
            on:click|stopPropagation={() => ouvrirDossierGroupe(g)}
            title="Ouvrir le dossier local"
            aria-label="Ouvrir le dossier"
            disabled={!groupeChemin(g)}
          >
            {@render icon("folder", 13)}
          </button>
          <button
            class="icon-btn"
            on:click|stopPropagation={() => copierCheminsGroupe(g)}
            title="Copier les chemins des fichiers"
            aria-label="Copier les chemins"
            disabled={!groupeChemin(g)}
          >
            {@render icon("copy", 13)}
          </button>
          {#if relancables.length}
            <button
              class="icon-btn"
              on:click|stopPropagation={() => relancerGroupe(g)}
              title="Relancer les fichiers en échec"
              aria-label="Relancer les échecs du dossier"
            >
              {@render icon("retry", 13)}
            </button>
          {/if}
          <button
            class="icon-btn danger"
            on:click|stopPropagation={() => retirerGroupe(g)}
            title="Retirer le dossier de la liste"
            aria-label="Retirer le dossier"
          >
            {@render icon("trash", 13)}
          </button>
        {/if}
      </div>
    </div>
  </div>
{/snippet}

{#snippet sousGroupeRow(g, node)}
  {@const st = etatSousGroupe(node)}
  {@const tout = sousGroupeToutCoche(g, node)}
  {@const partiel = sousGroupePartiel(g, node)}
  {@const ouvert = estSousGroupeOuvert(g, node.relatif)}
  {@const taille = tailleSousGroupe(node)}
  <div
    class="trow subfolder-row child"
    class:picked={tout}
    style:--depth={node.niveau}
    role="button"
    tabindex="0"
    aria-expanded={ouvert}
    on:click={() => basculerSousGroupe(g, node.relatif)}
    on:keydown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); e.stopPropagation(); basculerSousGroupe(g, node.relatif); } }}
  >
    <button
      class="row-check"
      class:on={tout}
      class:partial={partiel}
      on:click={(e) => toggleSousGroupeSel(g, node, e)}
      aria-label={tout ? "Désélectionner le sous-dossier" : "Sélectionner le sous-dossier"}
    >
      {#if tout}{@render icon("check", 11)}{:else if partiel}<span class="dash"></span>{/if}
    </button>

    <button
      class="folder-caret"
      class:open={ouvert}
      on:click|stopPropagation={() => basculerSousGroupe(g, node.relatif)}
      aria-label={ouvert ? "Replier le sous-dossier" : "Déplier le sous-dossier"}
    >
      {@render icon("chevron", 13)}
    </button>

    <div class="row-icon folder small">
      {@render icon("folder", 15)}
    </div>

    <div class="row-main">
      <div class="row-title">
        <span class="row-name" title={node.relatif}>{node.nom}</span>
        <span class="folder-count">{node.items.length} fichier{node.items.length > 1 ? "s" : ""}</span>
        <span class="row-pct {st.cls}">{pctSousGroupe(node)} %</span>
      </div>

      <div
        class="row-bar"
        class:done={st.cls === "ok"}
        class:err={st.cls === "err"}
      >
        <span style:width="{pctSousGroupe(node)}%"></span>
      </div>

      <div class="row-meta">
        <span class="meta-dir">Sous-dossier</span>
        <span class="meta-dot">·</span>
        <span>{fmtSize(taille.envoye)} / {taille.total ? fmtSize(taille.total) : "?"}</span>
        {#if st.cls === "run"}
          <span class="meta-speed">{fmtSpeed(node.items.reduce((s, t) => s + vitesseDe(t, horloge), 0))}</span>
        {/if}
      </div>
    </div>

    <div class="row-side">
      <span class="state-badge {st.cls}">{st.label}</span>
    </div>
  </div>
{/snippet}

{#if !pair}
  <div class="page-shell">
    <header class="page-header">
      <button class="back-btn" on:click={() => vueActive.set("discovery")} aria-label="Retour">
        {@render icon("arrow-left", 16)}
      </button>
      <div class="console-title">
        <h1>Transferts</h1>
        <span>Aucun pair sélectionné</span>
      </div>
    </header>

    <div class="queue-pane no-pair">
      <div class="empty">
        <div class="empty-icon">{@render icon("inbox", 44)}</div>
        <h3>Aucun pair sélectionné</h3>
        <p>
          La page Transferts est propre à un pair : elle rassemble uniquement
          les transferts échangés avec lui. Sélectionne un pair connecté pour
          ouvrir sa file et son historique.
        </p>
        <button class="btn primary" on:click={() => vueActive.set("discovery")}>
          Choisir un pair
        </button>
      </div>
    </div>
  </div>
{:else}
<div class="page-shell">
  <header class="page-header">
    <button class="back-btn" on:click={() => vueActive.set("discovery")} aria-label="Retour">
      {@render icon("arrow-left", 16)}
    </button>

    <div class="console-title">
      <h1>Transferts</h1>
      <span>{pair?.nom || "Aucun pair"} · {nbActifs} actif{nbActifs > 1 ? "s" : ""} · {debitAffiche.texte}</span>
    </div>

    <PairPills />

    {#if pair}
      <div class="peer-chip">
        <span class="peer-avatar {pair.couleur}">{pair.initiale}</span>
        <span class="peer-name">{pair.nom}</span>
      </div>
      <button class="disconnect-btn" on:click={() => vueActive.set("discovery")}>
        Déconnecter
      </button>
    {/if}
  </header>

  <div class="console-body">
    <section class="queue-pane">
      <div class="queue-toolbar">
        <div class="qt-left">
          <h2>File d'attente</h2>
          <span class="qt-count">{visibles.length}</span>
        </div>
        <div class="qt-actions">
          {#if nbEchecsRelancables}
            <button
              class="btn ghost"
              on:click={relancerEchecs}
              title="Relancer les envois en échec disposant encore de leur fichier local"
            >
              {@render icon("retry", 14)}
              <span>Relancer {nbEchecsRelancables}</span>
            </button>
          {/if}
          <button
            class="btn ghost"
            on:click={pauseGlobale}
            disabled={!peutPauseGlobale && !peutReprendreGlobale}
            title={peutPauseGlobale ? "Mettre tous les envois en pause" : "Reprendre tous les envois en pause"}
          >
            {@render icon(peutPauseGlobale ? "pause" : "play", 14)}
            <span>{peutPauseGlobale ? "Tout suspendre" : "Tout reprendre"}</span>
          </button>
          <button class="btn primary" on:click={openComposer}>
            {@render icon("send", 14)}
            <span>Envoyer</span>
          </button>
        </div>
      </div>

      {#if jobsPair.length}
        <section class="prio-queue" aria-label="File d'envoi priorisée">
          <header class="prio-head">
            <div class="prio-title">
              {@render icon("layers", 14)}
              <strong>File priorisée</strong>
              <span class="prio-count">{jobsPair.length}</span>
            </div>
            <div class="prio-actions">
              <span class="prio-hint">L'ordre ci-dessous est l'ordre réel d'envoi.</span>
              <button
                class="btn sm ghost"
                on:click={viderFilePair}
                title="Retirer tous les envois en attente de ce pair"
              >
                {@render icon("trash", 12)}
                <span>Vider la file</span>
              </button>
            </div>
          </header>

          <div class="prio-list">
            {#each jobsAffiches as job, i (job.id)}
              <div class="prio-row">
                <span class="prio-rank">{i + 1}</span>
                <span class="prio-ico" class:folder={job.estDossier}>
                  {@render icon(job.estDossier ? "folder" : "file", 14)}
                </span>
                <span class="prio-name" title={job.nomDistant || job.chemin}>
                  {job.nom}
                  {#if job.estDossier}
                    <small>dossier</small>
                  {/if}
                </span>
                <select
                  class="prio-select prio-{job.priorite}"
                  value={job.priorite}
                  on:change={(e) => changerPrioriteJob(job, e.currentTarget.value)}
                  aria-label="Priorité de {job.nom}"
                >
                  {#each PRIORITES as p (p.id)}
                    <option value={p.id}>{p.label}</option>
                  {/each}
                </select>
                <button
                  class="icon-btn"
                  on:click={() => deplacerDansFile(job, -1)}
                  disabled={i === 0}
                  title="Monter dans la file"
                  aria-label="Monter"
                >
                  {@render icon("arrow-up", 12)}
                </button>
                <button
                  class="icon-btn"
                  on:click={() => deplacerDansFile(job, 1)}
                  disabled={i === jobsAffiches.length - 1}
                  title="Descendre dans la file"
                  aria-label="Descendre"
                >
                  {@render icon("arrow-down", 12)}
                </button>
                <button
                  class="icon-btn danger"
                  on:click={() => retirerJobFile(job)}
                  title="Retirer de la file"
                  aria-label="Retirer de la file"
                >
                  {@render icon("x", 12)}
                </button>
              </div>
            {/each}
          </div>

          {#if jobsPair.length > 80}
            <button
              class="prio-more btn sm ghost"
              on:click={() => (fileAfficherTout = !fileAfficherTout)}
            >
              {fileAfficherTout
                ? "Réduire la liste"
                : `Afficher les ${jobsPair.length - 80} autres envois`}
            </button>
          {/if}
        </section>
      {/if}

      <div class="qstats">
        <div class="qstat">
          <span>Actifs</span>
          <strong class="accent">{nbActifs}</strong>
        </div>
        <div class="qstat">
          <span>Débit</span>
          <strong class="success">{debitAffiche.valeur} <small>{debitAffiche.unite}</small></strong>
        </div>
        <div class="qstat">
          <span>En attente</span>
          <strong class="warning">{nbAttente}</strong>
        </div>
        <div class="qstat">
          <span>Terminés 24 h</span>
          <strong>{nbTermines24}</strong>
        </div>
      </div>

      <div class="queue-filters">
        <div class="tabs">
          <button class="tab" class:on={filtre === "tous"} on:click={() => (filtre = "tous")}>
            Tous <span>{nbTous}</span>
          </button>
          <button class="tab" class:on={filtre === "actifs"} on:click={() => (filtre = "actifs")}>
            En cours <span>{nbActifs}</span>
          </button>
          <button class="tab" class:on={filtre === "termines"} on:click={() => (filtre = "termines")}>
            Terminés <span>{terminesPair.length}</span>
          </button>
          <button class="tab" class:on={filtre === "echecs"} on:click={() => (filtre = "echecs")}>
            Échecs <span>{nbEchecs}</span>
          </button>
        </div>

        <div class="sortctl">
          <span>Trier</span>
          <select
            bind:value={tri}
            on:change={() => (triDesc = directionTri(tri))}
            aria-label="Trier les transferts"
          >
            <option value="recent">Plus récents</option>
            <option value="nom">Nom</option>
            <option value="taille">Taille</option>
            <option value="progression">Progression</option>
            <option value="etat">État</option>
            <option value="debit">Débit</option>
          </select>
          <button
            class="icon-btn"
            on:click={() => (triDesc = !triDesc)}
            title={triDesc ? "Ordre décroissant" : "Ordre croissant"}
            aria-label={triDesc ? "Inverser en ordre croissant" : "Inverser en ordre décroissant"}
          >
            {@render icon(triDesc ? "arrow-down" : "arrow-up", 13)}
          </button>
        </div>

        <label class="search">
          {@render icon("search", 14)}
          <input
            bind:this={rechercheEl}
            type="text"
            bind:value={recherche}
            placeholder="Rechercher un fichier…"
            spellcheck="false"
          >
        </label>
      </div>

      {#if selection.size > 0}
        <div class="bulkbar">
          <span>{selectionItems.length} sélectionné{selectionItems.length > 1 ? "s" : ""}</span>
          {#if selPausables.length}
            <button class="btn sm ghost" on:click={pauseSelection}>Pause</button>
          {/if}
          {#if selReprisables.length}
            <button class="btn sm ghost" on:click={reprendreSelection}>Reprendre</button>
          {/if}
          {#if selRelancables.length}
            <button class="btn sm ghost" on:click={relancerSelection}>Relancer</button>
          {/if}
          {#if selChemins.length}
            <button class="btn sm ghost" on:click={copierCheminsSelection}>Copier les chemins</button>
          {/if}
          {#if selActifs.length}
            <button class="btn sm danger" on:click={annulerSelection}>Annuler</button>
          {/if}
          {#if selTermines.length}
            <button class="btn sm ghost" on:click={retirerSelection}>Retirer</button>
          {/if}
          <button class="icon-btn bulk-close" on:click={viderSelection} aria-label="Vider la sélection">
            {@render icon("x", 13)}
          </button>
        </div>
      {/if}

      <div class="queue-list">
        {#if visibles.length === 0}
          <div class="empty">
            <div class="empty-icon">{@render icon("inbox", 44)}</div>
            <h3>{recherche ? "Aucun résultat" : "Aucun transfert"}</h3>
            <p>
              {#if recherche}
                Aucun transfert ne correspond à « {recherche} ».
              {:else}
                Dépose des fichiers ou un dossier dans la fenêtre pour les envoyer à {pair.nom}.
              {/if}
            </p>
            {#if !recherche}
              <button class="btn primary" on:click={openComposer}>
                {@render icon("send", 14)}
                <span>Envoyer des fichiers</span>
              </button>
            {/if}
          </div>
        {:else}
          {#each elementsListe as el (el.cle)}
            {#if el.type === "g"}
              {@render groupeRow(el)}
              {#if estGroupeOuvert(el.cle)}
                <div class="group-children">
                  {#each arbreGroupe(el) as n (n.key)}
                    {#if n.type === "dir"}
                      {@render sousGroupeRow(el, n)}
                    {:else}
                      {@render transfertRow(n.t, n.niveau, n.nom)}
                    {/if}
                  {/each}
                </div>
              {/if}
            {:else}
              {@render transfertRow(el.t)}
            {/if}
          {/each}
        {/if}
      </div>
    </section>

    {#if selectedKey}
      <button class="insp-scrim" on:click={() => (selectedKey = null)} aria-label="Fermer l'inspecteur"></button>
    {/if}

    <aside class="inspector" class:open={!!selectedKey}>
      {#if selectionTransfert}
        {@const t = selectionTransfert}
        {@const st = etatInfo(t)}
        {@const h = hashInfo(t)}
        <div class="insp-head">
          <div
            class="insp-file-icon"
            class:recv={t.sens === "reception"}
            class:done={t.etat === "termine" && t.ok !== false}
            class:err={st.cls === "err"}
          >
            {@render icon(t.estDossier ? "folder" : "file", 17)}
          </div>
          <div class="insp-title">
            <strong title={t.nom}>{t.nom}</strong>
            <span>{dirLabel(t)} · {t.pair_pseudo || "—"}</span>
          </div>
          <button class="icon-btn" on:click={() => (selectedKey = null)} aria-label="Fermer">
            {@render icon("x", 16)}
          </button>
        </div>

        <div class="insp-body">
          <div class="insp-state">
            <span class="state-badge {st.cls}">{st.label}</span>
            <span class="insp-pct">{pctAffiche(t)} %</span>
          </div>
          <div
            class="insp-bar"
            class:recv={t.sens === "reception"}
            class:done={t.etat === "termine" && t.ok !== false}
            class:err={st.cls === "err"}
          >
            <span style:width="{pctAffiche(t)}%"></span>
          </div>

          <div class="insp-grid">
            <div>
              <span>Transféré</span>
              <strong>{fmtSize(t.envoye)}</strong>
            </div>
            <div>
              <span>Taille</span>
              <strong>{t.total ? fmtSize(t.total) : "—"}</strong>
            </div>
            <div>
              <span>Débit</span>
              <strong class="accent">{fmtSpeed(vitesseDe(t, horloge))}</strong>
            </div>
            <div>
              <span>Temps restant</span>
              <strong>{etaDe(t, horloge) || "—"}</strong>
            </div>
            <div>
              <span>Sens</span>
              <strong>{dirLabel(t)}</strong>
            </div>
            <div>
              <span>Démarré</span>
              <strong>{heure(t.startedAt)}</strong>
            </div>
            <div>
              <span>Terminé</span>
              <strong>{heure(t.at)}</strong>
            </div>
            {#if t.hash_ok !== undefined}
              <div>
                <span>Intégrité</span>
                <strong class={h.cls}>{h.texte}</strong>
              </div>
            {/if}
          </div>

          {#if t.chemin}
            <div class="insp-path">
              <span>Emplacement</span>
              <code title={t.chemin}>{t.chemin}</code>
            </div>
          {/if}

          <div class="insp-actions">
            {#if (t.etat === "actif" || t.etat === "pause") && t.sens === "envoi"}
              <button class="btn ghost" on:click={() => agirPause(t)}>
                {@render icon(t.etat === "pause" ? "play" : "pause", 14)}
                <span>{t.etat === "pause" ? "Reprendre" : "Mettre en pause"}</span>
              </button>
            {/if}
            {#if t.etat === "actif" || t.etat === "pause"}
              <button class="btn danger" on:click={() => annuler(t)}>
                {@render icon("x", 14)}
                <span>Annuler le transfert</span>
              </button>
            {:else}
              {#if t.chemin && !t.estDossier}
                <button class="btn ghost" on:click={() => ouvrirFichier(t)}>
                  {@render icon("open", 14)}
                  <span>Ouvrir le fichier</span>
                </button>
              {/if}
              {#if t.chemin}
                <button class="btn ghost" on:click={() => ouvrirDossier(t)}>
                  {@render icon("folder", 14)}
                  <span>Ouvrir le dossier</span>
                </button>
                <button class="btn ghost" on:click={() => copierChemin(t)}>
                  {@render icon("copy", 14)}
                  <span>Copier le chemin</span>
                </button>
              {/if}
              {#if t.sens === "envoi" && t.chemin}
                <button class="btn ghost" on:click={() => renvoyer(t)}>
                  {@render icon("retry", 14)}
                  <span>Renvoyer</span>
                </button>
              {/if}
              <button class="btn danger" on:click={() => retirer(t)}>
                {@render icon("trash", 14)}
                <span>Retirer de la liste</span>
              </button>
            {/if}
          </div>
        </div>
      {:else}
        <div class="insp-head">
          <div class="insp-title">
            <strong title={pair.nom}>{pair.nom}</strong>
            <span>Transferts de ce pair</span>
          </div>
        </div>

        <div class="insp-body">
          <div class="pair-summary">
            <span class="peer-avatar {pair.couleur}">{pair.initiale}</span>
            <div>
              <strong>{pair.nom}</strong>
              <span class="pair-state" class:on={pairConnecte}>
                {pairConnecte ? "Connecté" : "Non connecté"}
              </span>
            </div>
          </div>

          <h3 class="insp-section">Réglages du pair</h3>
          <button
            class="peer-option"
            class:on={autoAcceptActif}
            on:click={basculerAutoAccept}
            aria-pressed={autoAcceptActif}
            title={autoAcceptActif
              ? `Accepter automatiquement les connexions de ${pair.nom}`
              : `Demander confirmation pour les connexions de ${pair.nom}`}
          >
            <span class="peer-option-ico">{@render icon("connection", 15)}</span>
            <span class="peer-option-text">
              <strong>Auto-accepter les connexions</strong>
              <small>
                {autoAcceptActif
                  ? "Les demandes de ce pair sont acceptées automatiquement."
                  : "Une confirmation est demandée à chaque connexion."}
              </small>
            </span>
            <span class="switch" class:on={autoAcceptActif} aria-hidden="true"></span>
          </button>

          <div class="insp-grid session-grid">
            <div>
              <span>En cours</span>
              <strong class="accent">{nbActifs}</strong>
            </div>
            <div>
              <span>Terminés</span>
              <strong>{nbTerminesPair}</strong>
            </div>
            <div>
              <span>Échecs</span>
              <strong class:bad={nbEchecs > 0}>{nbEchecs}</strong>
            </div>
            <div>
              <span>Volume</span>
              <strong>{volumePair ? fmtSize(volumePair) : "—"}</strong>
            </div>
          </div>

          <h3 class="insp-section">Activité récente</h3>
          {#if activiteRecente.length}
            <div class="recent-list">
              {#each activiteRecente as t (cle(t))}
                <button class="recent-row" on:click={() => (selectedKey = cle(t))}>
                  <span class="recent-ico" class:err={estEchec(t)}>
                    {@render icon(t.sens === "envoi" ? "upload" : "download", 13)}
                  </span>
                  <span class="recent-name" title={t.nom}>{t.nom}</span>
                  <span class="recent-time">{heure(t.at)}</span>
                </button>
              {/each}
            </div>
          {:else}
            <p class="muted">Aucune activité récente.</p>
          {/if}

          <h3 class="insp-section">Dossier de réception</h3>
          <button class="btn ghost full" on:click={ouvrirReception}>
            {@render icon("inbox", 14)}
            <span>Ouvrir le dossier</span>
          </button>
          {#if receptionPath}
            <div class="insp-path">
              <code title={receptionPath}>{receptionPath}</code>
            </div>
          {/if}
        </div>
      {/if}
    </aside>
  </div>
</div>
{/if}

{#if composerOpen}
  <div
    class="modal-backdrop"
    role="presentation"
    on:click={(e) => { if (e.target === e.currentTarget) fermerComposer(); }}
  >
    <div
      class="modal modal-lg"
      role="dialog"
      aria-modal="true"
      aria-labelledby="composer-title"
    >
      <header class="modal-head">
        <div>
          <h2 id="composer-title">Nouveau transfert</h2>
          <p>Envoyer vers {pair.nom} · {resume.fichiers} fichier{resume.fichiers > 1 ? "s" : ""} sélectionné{resume.fichiers > 1 ? "s" : ""}</p>
        </div>
        <button class="icon-btn" on:click={fermerComposer} aria-label="Fermer">
          {@render icon("x", 18)}
        </button>
      </header>

      <nav class="wizard-steps" aria-label="Étapes de l'envoi">
        {#each [{ n: 1, label: "Contenu" }, { n: 2, label: "Destination" }, { n: 3, label: "Confirmation" }] as s (s.n)}
          <button
            class="wizard-step"
            class:on={composerStep === s.n}
            class:done={composerStep > s.n}
            on:click={() => allerEtape(s.n)}
            disabled={s.n > 1 && !composerPaths.length}
          >
            <span class="wizard-num">
              {#if composerStep > s.n}{@render icon("check", 12)}{:else}{s.n}{/if}
            </span>
            <span class="wizard-label">{s.label}</span>
          </button>
          {#if s.n < 3}
            <span class="wizard-line" class:done={composerStep > s.n} aria-hidden="true"></span>
          {/if}
        {/each}
      </nav>

      <div class="modal-body composer-body">
        {#if composerStep === 1}
          <div class="wizard-intro">
            <strong>Choisir le contenu</strong>
            <span>Ajoute des fichiers ou un dossier, puis coche précisément ce qui doit partir.</span>
          </div>

          <div class="field">
            <span>Contenu à envoyer</span>
            <div class="pick-actions">
              <button class="btn ghost" on:click={choisirFichiers} disabled={composerBusy}>
                {@render icon("file", 14)}
                <span>Choisir des fichiers</span>
              </button>
              <button class="btn ghost" on:click={choisirDossier} disabled={composerBusy}>
                {@render icon("folder", 14)}
                <span>Choisir un dossier</span>
              </button>
            </div>
          </div>

          {#if composerPaths.length}
            <ul class="picked-list composer-list">
              {#each composerPaths as p, i (p.path)}
                {@const compteur = p.dossier && p.entries ? compteurSelectionItem(p) : null}
                <li class="picked-item">
                  <div class="picked-row">
                    <span class="picked-ico">{@render icon(p.dossier ? "folder" : "file", 14)}</span>
                    <span class="picked-name">
                      {p.nom}
                      <small title={p.path}>{p.path}</small>
                    </span>
                    {#if compteur}
                      <span class="pick-count" title="Fichiers retenus dans ce dossier">
                        {compteur.choisis}/{compteur.total}
                      </span>
                      {#if compteur.ignores}
                        <span class="pick-excluded">{compteur.ignores} exclu{compteur.ignores > 1 ? "s" : ""}</span>
                      {/if}
                    {/if}
                    {#if p.dossier}
                      <button
                        class="icon-btn pick-expand"
                        class:open={composerArbresOuverts.has(p.path)}
                        on:click={() => basculerArbreComposer(p.path)}
                        disabled={p.treeLoading || !p.entries?.length}
                        title="Choisir les fichiers à envoyer"
                        aria-label="Choisir les fichiers à envoyer"
                        aria-expanded={composerArbresOuverts.has(p.path)}
                      >
                        {@render icon("chevron", 13)}
                      </button>
                    {/if}
                    <button
                      class="icon-btn"
                      on:click={() => (composerPaths = composerPaths.filter((_, j) => j !== i))}
                      aria-label="Retirer"
                    >
                      {@render icon("x", 13)}
                    </button>
                  </div>

                  {#if p.dossier && p.treeLoading}
                    <div class="pick-note">Analyse du dossier…</div>
                  {:else if p.dossier && p.treeError}
                    <div class="pick-note warning">
                      Sélection indisponible : le dossier sera envoyé en entier.
                    </div>
                  {:else if p.dossier && p.entries?.length}
                    <div class="pick-exclusions">
                      <span class="excl-label">Ignorer</span>
                      {#each presetsDisponibles(p) as preset (preset.id)}
                        <button
                          class="excl-chip"
                          class:on={presetActif(p, preset.id)}
                          on:click={() => basculerPreset(p, preset.id)}
                          title={presetActif(p, preset.id)
                            ? `Réintégrer ${preset.label}`
                            : `Exclure ${preset.label}`}
                        >
                          {preset.label}
                          <small>{preset.count}</small>
                        </button>
                      {/each}
                      {#if compteur.ignores}
                        <button class="excl-reset" on:click={() => reintegrerTout(p)}>
                          Retirer les exclusions
                        </button>
                      {/if}
                    </div>

                    {#if composerArbresOuverts.has(p.path)}
                      <div class="pick-tree">
                        <div class="pick-tree-actions">
                          <button class="btn sm ghost" on:click={() => toutSelectionnerItem(p, true)}>
                            Tout sélectionner
                          </button>
                          <button class="btn sm ghost" on:click={() => toutSelectionnerItem(p, false)}>
                            Aucun
                          </button>
                          <span>{compteur.choisis}/{compteur.total} fichiers retenus</span>
                        </div>
                        <div class="pick-tree-list">
                          {#each noeudsVisibles(p) as n (n.relatif)}
                            {@const estDir = n.type === "dir"}
                            {@const ignore = !estDir && n.ignore}
                            {@const coche = estDir
                              ? dossierToutCoche(p, n.relatif)
                              : (!ignore && !!p.selection?.has(n.relatif))}
                            {@const partiel = estDir && dossierPartiel(p, n.relatif)}
                            <div
                              class="tree-row {estDir ? 'dir' : 'file'}"
                              class:ignored={ignore}
                              style:--depth={n.profondeur}
                              role="checkbox"
                              aria-checked={coche}
                              tabindex="0"
                              on:click={() => estDir ? toggleDossierItem(p, n.relatif) : toggleFichierItem(p, n.relatif)}
                              on:keydown={(e) => {
                                if (e.key === "Enter" || e.key === " ") {
                                  e.preventDefault();
                                  if (estDir) toggleDossierItem(p, n.relatif);
                                  else toggleFichierItem(p, n.relatif);
                                }
                              }}
                            >
                              <span class="tree-check" class:on={coche} class:partial={partiel}>
                                {#if coche}{@render icon("check", 10)}{:else if partiel}<span class="dash"></span>{/if}
                              </span>
                              <span class="tree-ico">{@render icon(estDir ? "folder" : "file", 12)}</span>
                              <span class="tree-name" title={n.relatif}>{n.nom}{estDir ? "/" : ""}</span>
                              {#if ignore}
                                <small class="tree-ignored">ignoré</small>
                              {:else if !estDir}
                                <small class="tree-size">{fmtSize(n.taille)}</small>
                              {/if}
                            </div>
                          {/each}
                        </div>
                        {#if noeudsArbre(p).length > 400}
                          <button
                            class="btn sm ghost pick-more"
                            on:click={() => basculerToutAfficherComposer(p.path)}
                          >
                            {composerToutAfficher.has(p.path)
                              ? "Réduire l'affichage"
                              : `Afficher les ${noeudsArbre(p).length - 400} entrées suivantes`}
                          </button>
                        {/if}
                      </div>
                    {/if}
                  {/if}
                </li>
              {/each}
            </ul>
          {:else}
            <div
              class="modal-drop"
              role="button"
              tabindex="0"
              on:click={choisirFichiers}
              on:keydown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); choisirFichiers(); } }}
            >
              {@render icon("upload", 26)}
              <span>Aucun élément sélectionné</span>
              <small>Choisis des fichiers ou un dossier pour commencer.</small>
            </div>
          {/if}
        {:else if composerStep === 2}
          <div class="wizard-intro">
            <strong>Destination et priorité</strong>
            <span>Précise où arriveront les fichiers et dans quel ordre ils seront envoyés.</span>
          </div>

          <label class="field">
            <span>Dossier distant <em>facultatif</em></span>
            <input
              type="text"
              bind:value={composerDest}
              placeholder="Dossier de réception du pair"
              spellcheck="false"
            >
            <small>Laisser vide pour utiliser le dossier de réception par défaut.</small>
          </label>

          <div class="field">
            <span>Priorité</span>
            <div class="prio-pick">
              {#each PRIORITES as p (p.id)}
                <button
                  class="prio-choice"
                  class:on={composerPriorite === p.id}
                  on:click={() => (composerPriorite = p.id)}
                >
                  {p.label}
                </button>
              {/each}
            </div>
            <small>Les envois haute priorité passent devant les autres dans la file.</small>
          </div>

          <div class="callout">
            {resume.fichiers} fichier{resume.fichiers > 1 ? "s" : ""} et {resume.dossiers} dossier{resume.dossiers > 1 ? "s" : ""} seront ajoutés à la file priorisée.
          </div>
        {:else}
          <div class="wizard-intro">
            <strong>Vérifier avant d'envoyer</strong>
            <span>Rien ne part tant que tu n'as pas validé cette étape.</span>
          </div>

          <div class="recap">
            <div class="recap-row">
              <span>Destinataire</span>
              <strong>{pair.nom}</strong>
            </div>
            <div class="recap-row">
              <span>Fichiers</span>
              <strong>{resume.fichiers}</strong>
            </div>
            <div class="recap-row">
              <span>Dossiers</span>
              <strong>{resume.dossiers}</strong>
            </div>
            <div class="recap-row">
              <span>Fichiers exclus</span>
              <strong class:bad={resume.ignores > 0}>{resume.ignores}</strong>
            </div>
            <div class="recap-row">
              <span>Taille</span>
              <strong>{resume.taille ? fmtSize(resume.taille) : "—"}</strong>
            </div>
            <div class="recap-row">
              <span>Destination</span>
              <strong title={composerDest.trim() || "Dossier de réception"}>
                {composerDest.trim() || "Dossier de réception"}
              </strong>
            </div>
            <div class="recap-row">
              <span>Priorité</span>
              <strong>{prioriteLabel(composerPriorite)}</strong>
            </div>
          </div>

          {#if !pairConnecte}
            <div class="callout warning">
              {pair.nom} n'est pas connecté. Reconnecte ce pair avant d'envoyer.
            </div>
          {/if}
          {#if resume.ignores > 0}
            <div class="callout">
              {resume.ignores} fichier{resume.ignores > 1 ? "s" : ""} exclu{resume.ignores > 1 ? "s" : ""} ne seront pas envoyés. Reviens à l'étape Contenu pour modifier les exclusions.
            </div>
          {/if}
          {#if resume.tailleInconnue}
            <div class="callout">
              La taille totale exacte sera précisée par le backend au démarrage de certains envois.
            </div>
          {/if}
        {/if}
      </div>

      <footer class="modal-foot">
        <span class="foot-info">
          {#if composerStep === 1}
            {resume.fichiers} fichier{resume.fichiers > 1 ? "s" : ""} · {resume.dossiers} dossier{resume.dossiers > 1 ? "s" : ""}{#if resume.ignores} · {resume.ignores} exclu{resume.ignores > 1 ? "s" : ""}{/if}
          {:else if composerStep === 2}
            Priorité {prioriteLabel(composerPriorite).toLowerCase()}
          {:else}
            {resume.taille ? fmtSize(resume.taille) : "Taille calculée à l'envoi"} à envoyer
          {/if}
        </span>
        <div>
          <button class="btn ghost" on:click={fermerComposer}>Annuler</button>
          {#if composerStep > 1}
            <button class="btn ghost" on:click={() => (composerStep -= 1)}>Retour</button>
          {/if}
          {#if composerStep < 3}
            <button
              class="btn primary"
              on:click={etapeSuivante}
              disabled={composerStep === 1 && (!composerPaths.length || composerPaths.some((p) => p.treeLoading))}
            >
              <span>Continuer</span>
              {@render icon("arrow-right", 14)}
            </button>
          {:else}
            <button
              class="btn primary"
              on:click={envoyerComposer}
              disabled={!composerPaths.length || !pairConnecte || composerBusy || composerPaths.some((p) => p.treeLoading)}
            >
              {@render icon("send", 14)}
              <span>{composerBusy ? "Envoi…" : "Envoyer"}</span>
            </button>
          {/if}
        </div>
      </footer>
    </div>
  </div>
{/if}

{#if confirmAction}
  <div
    class="modal-backdrop confirm-backdrop"
    role="presentation"
    on:click={(e) => { if (e.target === e.currentTarget) fermerConfirmation(); }}
  >
    <div
      class="modal modal-sm"
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="confirm-title"
      aria-describedby="confirm-message"
    >
      <header class="modal-head">
        <div>
          <h2 id="confirm-title">{confirmAction.titre}</h2>
        </div>
      </header>
      <div class="modal-body">
        <p id="confirm-message" class="confirm-message">{confirmAction.message}</p>
      </div>
      <footer class="modal-foot">
        <span class="foot-info"></span>
        <div>
          <button class="btn ghost" on:click={fermerConfirmation} disabled={confirmBusy}>
            Annuler
          </button>
          <button
            bind:this={confirmBtnEl}
            class="btn {confirmAction.danger ? "danger" : "primary"}"
            on:click={executerConfirmation}
            disabled={confirmBusy}
          >
            {confirmBusy ? "En cours…" : confirmAction.label}
          </button>
        </div>
      </footer>
    </div>
  </div>
{/if}

{#if isDragging}
  <div class="drop-overlay">
    {@render icon("upload", 40)}
    <span>Dépose pour envoyer{$pairActif ? ` à ${$pairActif.nom}` : ""}</span>
  </div>
{/if}

<style>
.page-shell {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  position: relative;
}

/* ═══ En-tête ═══════════════════════════════════════════════ */
.page-header {
  padding: 10px 16px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
  flex-shrink: 0;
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
  transition: background 0.15s, color 0.15s;
  flex-shrink: 0;
}
.back-btn:hover { background: var(--bg-hover); color: var(--text); }

.console-title { min-width: 0; }
.console-title h1 {
  font-size: 15px;
  font-weight: 700;
  letter-spacing: 0.2px;
  white-space: nowrap;
}
.console-title span {
  display: block;
  font-size: 11px;
  color: var(--text-faint);
  font-family: "SF Mono", Monaco, monospace;
  margin-top: 1px;
  white-space: nowrap;
}

.peer-chip {
  margin-left: auto;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 4px 11px 4px 4px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: var(--bg-elev);
  min-width: 0;
}
.peer-avatar {
  width: 24px;
  height: 24px;
  border-radius: 50%;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 11px;
  font-weight: 700;
  background: var(--accent-dim);
  color: var(--text);
  flex-shrink: 0;
}
.peer-avatar.bob { background: #5e35b1; color: #ce93d8; }
.peer-avatar.charlie { background: #00695c; color: #80cbc4; }
.peer-avatar.alice { background: #2b7a85; color: var(--accent); }
.peer-name {
  font-size: 12px;
  font-weight: 600;
  max-width: 130px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.disconnect-btn {
  padding: 6px 11px;
  background: rgba(239, 83, 80, 0.07);
  border: 1px solid rgba(239, 83, 80, 0.25);
  color: var(--error);
  border-radius: 7px;
  cursor: pointer;
  font-size: 11.5px;
  font-family: inherit;
  transition: background 0.15s, border-color 0.15s;
  flex-shrink: 0;
}
.disconnect-btn:hover {
  background: rgba(239, 83, 80, 0.16);
  border-color: var(--error);
}

/* ═══ Corps : file + inspecteur ═════════════════════════════ */
.console-body {
  flex: 1;
  display: grid;
  grid-template-columns: minmax(0, 1fr) 360px;
  min-height: 0;
  position: relative;
}

.queue-pane {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
}

.queue-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 16px 18px 12px;
  flex-wrap: wrap;
  flex-shrink: 0;
}
.qt-left { display: flex; align-items: baseline; gap: 8px; min-width: 0; }
.qt-left h2 { font-size: 15px; font-weight: 700; white-space: nowrap; }
.qt-count {
  font-size: 10.5px;
  color: var(--text-faint);
  font-family: "SF Mono", Monaco, monospace;
  background: var(--bg-elev);
  border: 1px solid var(--border);
  border-radius: 999px;
  padding: 1px 7px;
}
.qt-actions { display: flex; gap: 7px; flex-wrap: wrap; }

/* Boutons génériques */
.btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 7px 12px;
  border-radius: 8px;
  border: 1px solid var(--border-strong);
  background: var(--bg-elev);
  color: var(--text-dim);
  font-size: 12px;
  font-family: inherit;
  font-weight: 500;
  white-space: nowrap;
  transition: background 0.15s, border-color 0.15s, color 0.15s;
}
.btn:hover:not(:disabled) {
  background: var(--bg-hover);
  border-color: var(--border-strong);
  color: var(--text);
}
.btn:disabled { opacity: 0.4; cursor: not-allowed; }
.btn.primary {
  background: rgba(77, 208, 225, 0.12);
  border-color: var(--accent-dim);
  color: var(--accent);
}
.btn.primary:hover:not(:disabled) {
  background: rgba(77, 208, 225, 0.2);
  border-color: var(--accent);
}
.btn.ghost { background: transparent; }
.btn.danger {
  background: transparent;
  border-color: rgba(239, 83, 80, 0.28);
  color: var(--error);
}
.btn.danger:hover:not(:disabled) {
  background: rgba(239, 83, 80, 0.1);
  border-color: var(--error);
}
.btn.sm { padding: 4px 8px; font-size: 11px; border-radius: 6px; }
.btn.full { width: 100%; margin-top: 14px; }
.btn.on {
  color: var(--accent);
  border-color: var(--accent-dim);
  background: rgba(77, 208, 225, 0.09);
}

/* Statistiques */
.qstats {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  gap: 8px;
  padding: 0 18px 12px;
  flex-shrink: 0;
}
.qstat {
  background: var(--bg-panel);
  border: 1px solid var(--border);
  border-radius: 10px;
  padding: 8px 11px;
  min-width: 0;
}
.qstat span {
  display: block;
  font-size: 9px;
  text-transform: uppercase;
  letter-spacing: 0.5px;
  color: var(--text-faint);
  font-weight: 600;
  margin-bottom: 3px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.qstat strong {
  font-family: "SF Mono", Monaco, monospace;
  font-size: 16px;
  font-weight: 600;
  white-space: nowrap;
}
.qstat strong small { font-size: 9.5px; color: var(--text-faint); font-weight: 500; }
.qstat .accent { color: var(--accent); }
.qstat .success { color: var(--success); }
.qstat .warning { color: var(--warning); }

/* Filtres + recherche */
.queue-filters {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 18px 12px;
  border-bottom: 1px solid var(--border);
  flex-wrap: wrap;
  flex-shrink: 0;
}
.tabs {
  display: flex;
  gap: 2px;
  background: var(--bg-panel);
  border: 1px solid var(--border);
  border-radius: 9px;
  padding: 3px;
}
.tab {
  display: flex;
  align-items: center;
  gap: 5px;
  border: none;
  background: transparent;
  color: var(--text-faint);
  padding: 5px 9px;
  border-radius: 6px;
  font-size: 11.5px;
  font-family: inherit;
  font-weight: 500;
  white-space: nowrap;
  transition: background 0.12s, color 0.12s;
}
.tab:hover { color: var(--text); }
.tab.on {
  background: var(--bg-hover);
  color: var(--text);
  box-shadow: inset 0 0 0 1px var(--border-strong);
}
.tab span {
  font-family: "SF Mono", Monaco, monospace;
  font-size: 9px;
  color: var(--text-faint);
  background: var(--bg);
  border-radius: 999px;
  padding: 0 5px;
  min-width: 15px;
  text-align: center;
}
.tab.on span { color: var(--accent); }

.sortctl {
  display: flex;
  align-items: center;
  gap: 5px;
  color: var(--text-faint);
  font-size: 10px;
  flex-shrink: 0;
}
.sortctl > span {
  text-transform: uppercase;
  letter-spacing: 0.45px;
  font-weight: 600;
  font-size: 9px;
}
.sortctl select {
  background: var(--bg-panel);
  border: 1px solid var(--border);
  border-radius: 7px;
  color: var(--text-dim);
  font-family: inherit;
  font-size: 11px;
  padding: 5px 7px;
  height: 28px;
  outline: none;
  cursor: pointer;
}
.sortctl select:focus { border-color: var(--accent-dim); }

.search {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-left: auto;
  background: var(--bg-panel);
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 0 9px;
  height: 32px;
  min-width: 160px;
  max-width: 260px;
  flex: 1;
  color: var(--text-faint);
}
.search input {
  background: transparent;
  border: none;
  outline: none;
  color: var(--text);
  font-size: 12px;
  width: 100%;
  min-width: 0;
  padding: 0;
}
.search input::placeholder { color: var(--text-faint); }

/* Barre de sélection groupée */
.bulkbar {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 7px 18px;
  background: rgba(77, 208, 225, 0.06);
  border-bottom: 1px solid var(--border);
  flex-wrap: wrap;
  flex-shrink: 0;
}
.bulkbar > span {
  font-size: 11.5px;
  color: var(--accent);
  font-weight: 600;
  margin-right: 4px;
}
.bulk-close { margin-left: auto; }

/* ═══ File ══════════════════════════════════════════════════ */
.queue-list {
  flex: 1;
  overflow-y: auto;
  padding: 7px 9px 16px;
  min-height: 0;
}

.trow {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 8px 9px;
  border-radius: 9px;
  border: 1px solid transparent;
  cursor: pointer;
  transition: background 0.12s, border-color 0.12s;
}
.trow:hover { background: var(--bg-hover); }
.trow.selected {
  background: rgba(77, 208, 225, 0.055);
  border-color: rgba(77, 208, 225, 0.25);
}
.trow.picked { background: rgba(77, 208, 225, 0.09); }

.row-check {
  width: 18px;
  height: 18px;
  border-radius: 5px;
  border: 1.5px solid var(--border-strong);
  background: transparent;
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  color: #00171a;
  padding: 0;
  transition: background 0.12s, border-color 0.12s;
}
.row-check:hover { border-color: var(--accent-dim); }
.row-check.on { background: var(--accent); border-color: var(--accent); }

.row-icon {
  width: 32px;
  height: 32px;
  border-radius: 8px;
  display: flex;
  align-items: center;
  justify-content: center;
  background: var(--bg-elev);
  border: 1px solid var(--border);
  color: var(--accent);
  flex-shrink: 0;
}
.row-icon.recv { color: var(--magenta); }
.row-icon.done { color: var(--success); }
.row-icon.err { color: var(--error); }

.row-main { flex: 1; min-width: 0; }
.row-title {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 5px;
}
.row-name {
  font-size: 12.5px;
  font-weight: 500;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  flex: 1;
  min-width: 0;
}
.row-pct {
  font-family: "SF Mono", Monaco, monospace;
  font-size: 10.5px;
  color: var(--text-faint);
  flex-shrink: 0;
}
.row-pct.run { color: var(--accent); }
.row-pct.ok { color: var(--success); }
.row-pct.err { color: var(--error); }

.row-bar {
  height: 4px;
  background: var(--bg-elev);
  border-radius: 2px;
  overflow: hidden;
  margin-bottom: 5px;
}
.row-bar span {
  display: block;
  height: 100%;
  background: var(--accent);
  border-radius: 2px;
  transition: width 0.25s linear;
}
.row-bar.recv span { background: var(--magenta); }
.row-bar.done span { background: var(--success); }
.row-bar.err span { background: var(--error); }

.row-meta {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 10px;
  color: var(--text-faint);
  font-family: "SF Mono", Monaco, monospace;
  white-space: nowrap;
  overflow: hidden;
}
.row-meta > span { overflow: hidden; text-overflow: ellipsis; }
.meta-dir { color: var(--accent); flex-shrink: 0; }
.meta-dir.recv { color: var(--magenta); }
.meta-dot { opacity: 0.45; flex-shrink: 0; }
.meta-speed { color: var(--success); flex-shrink: 0; }
.meta-eta { flex-shrink: 0; }

.row-side {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 5px;
  flex-shrink: 0;
}
.state-badge {
  font-size: 9px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.4px;
  padding: 2px 6px;
  border-radius: 4px;
  border: 1px solid var(--border);
  color: var(--text-faint);
  background: var(--bg-elev);
  white-space: nowrap;
}
.state-badge.run {
  color: var(--accent);
  border-color: rgba(77, 208, 225, 0.3);
  background: rgba(77, 208, 225, 0.08);
}
.state-badge.ok {
  color: var(--success);
  border-color: rgba(102, 187, 106, 0.3);
  background: rgba(102, 187, 106, 0.08);
}
.state-badge.err {
  color: var(--error);
  border-color: rgba(239, 83, 80, 0.3);
  background: rgba(239, 83, 80, 0.08);
}
.state-badge.pause {
  color: var(--warning);
  border-color: rgba(255, 167, 38, 0.3);
  background: rgba(255, 167, 38, 0.08);
}
.state-badge.wait { color: var(--text-dim); }

.row-btns {
  display: flex;
  gap: 2px;
  opacity: 0.62;
  transition: opacity 0.12s;
}
.folder-row .row-btns { opacity: 0.78; }
.trow:hover .row-btns,
.trow.selected .row-btns { opacity: 1; }

.icon-btn {
  width: 24px;
  height: 24px;
  border-radius: 6px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--text-faint);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 0;
  flex-shrink: 0;
  transition: background 0.12s, border-color 0.12s, color 0.12s;
}
.icon-btn:hover {
  background: var(--bg-elev);
  border-color: var(--border-strong);
  color: var(--text);
}
.icon-btn.danger:hover {
  color: var(--error);
  border-color: rgba(239, 83, 80, 0.35);
  background: rgba(239, 83, 80, 0.08);
}

/* État vide */
.empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  text-align: center;
  padding: 46px 20px;
  gap: 4px;
  color: var(--text-faint);
}
.empty-icon { opacity: 0.22; margin-bottom: 8px; }
.empty h3 { font-size: 14px; color: var(--text-dim); font-weight: 600; }
.empty p { font-size: 12px; max-width: 320px; line-height: 1.5; }
.empty .btn { margin-top: 14px; }
.no-pair { flex: 1; }
.no-pair .empty { height: 100%; }

/* ═══ Inspecteur ════════════════════════════════════════════ */
.inspector {
  display: flex;
  flex-direction: column;
  min-height: 0;
  background: var(--bg-panel);
  border-left: 1px solid var(--border);
}
.insp-head {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 13px 15px;
  border-bottom: 1px solid var(--border);
  flex-shrink: 0;
  min-height: 60px;
}
.insp-file-icon {
  width: 34px;
  height: 34px;
  border-radius: 8px;
  display: flex;
  align-items: center;
  justify-content: center;
  background: var(--bg-elev);
  border: 1px solid var(--border);
  color: var(--accent);
  flex-shrink: 0;
}
.insp-file-icon.recv { color: var(--magenta); }
.insp-file-icon.done { color: var(--success); }
.insp-file-icon.err { color: var(--error); }
.insp-title { flex: 1; min-width: 0; }
.insp-title strong {
  display: block;
  font-size: 12.5px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.insp-title span {
  display: block;
  font-size: 10.5px;
  color: var(--text-faint);
  margin-top: 2px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.insp-body {
  flex: 1;
  overflow-y: auto;
  padding: 15px;
  min-height: 0;
}
.insp-state {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 8px;
}
.insp-pct {
  font-family: "SF Mono", Monaco, monospace;
  font-size: 12px;
  color: var(--accent);
  font-weight: 600;
}
.insp-bar {
  height: 6px;
  background: var(--bg-elev);
  border-radius: 3px;
  overflow: hidden;
  margin-bottom: 18px;
}
.insp-bar span {
  display: block;
  height: 100%;
  background: var(--accent);
  border-radius: 3px;
  transition: width 0.25s linear;
}
.insp-bar.recv span { background: var(--magenta); }
.insp-bar.done span { background: var(--success); }
.insp-bar.err span { background: var(--error); }

.insp-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 8px;
  margin-bottom: 14px;
}
.insp-grid > div {
  background: var(--bg-elev);
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 7px 9px;
  min-width: 0;
}
.insp-grid span {
  display: block;
  font-size: 8.5px;
  text-transform: uppercase;
  letter-spacing: 0.45px;
  color: var(--text-faint);
  font-weight: 600;
  margin-bottom: 3px;
}
.insp-grid strong {
  display: block;
  font-size: 11.5px;
  font-weight: 600;
  font-family: "SF Mono", Monaco, monospace;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.insp-grid strong.accent { color: var(--accent); }
.insp-grid strong.recv { color: var(--magenta); }
.insp-grid strong.good { color: var(--success); }
.insp-grid strong.bad { color: var(--error); }
.session-grid { margin-bottom: 4px; }

.pair-summary {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 11px;
  margin-bottom: 10px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--bg-elev);
  min-width: 0;
}
.pair-summary > div { min-width: 0; }
.pair-summary strong {
  display: block;
  font-size: 12.5px;
  font-weight: 700;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.pair-state {
  display: inline-block;
  margin-top: 2px;
  font-size: 9.5px;
  color: var(--text-faint);
  font-family: "SF Mono", Monaco, monospace;
}
.pair-state.on { color: var(--success); }

.insp-path { margin-bottom: 14px; }
.insp-path > span {
  display: block;
  font-size: 8.5px;
  text-transform: uppercase;
  letter-spacing: 0.45px;
  color: var(--text-faint);
  font-weight: 600;
  margin-bottom: 4px;
}
.insp-path code {
  display: block;
  background: var(--bg-elev);
  border: 1px solid var(--border);
  border-radius: 7px;
  padding: 7px 9px;
  font-size: 10px;
  color: var(--text-dim);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: "SF Mono", Monaco, monospace;
}

.insp-actions { display: flex; flex-direction: column; gap: 6px; padding-top: 2px; }
.insp-actions .btn { justify-content: flex-start; }

.insp-section {
  font-size: 9.5px;
  text-transform: uppercase;
  letter-spacing: 0.6px;
  color: var(--text-faint);
  font-weight: 700;
  margin: 18px 0 7px;
}
.recent-list { display: flex; flex-direction: column; gap: 4px; }
.recent-row {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 6px 7px;
  border-radius: 6px;
  background: transparent;
  border: none;
  color: var(--text-dim);
  text-align: left;
  font-family: inherit;
  min-width: 0;
  transition: background 0.12s;
}
.recent-row:hover { background: var(--bg-hover); }
.recent-ico { color: var(--accent); display: flex; flex-shrink: 0; }
.recent-ico.err { color: var(--error); }
.recent-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 10.5px;
}
.recent-time {
  font-family: "SF Mono", Monaco, monospace;
  font-size: 9px;
  color: var(--text-faint);
  flex-shrink: 0;
}
.muted { font-size: 11px; color: var(--text-faint); padding: 3px 2px; }

.insp-scrim { display: none; }

/* ═══ Modale ════════════════════════════════════════════════ */
.modal-backdrop {
  position: fixed;
  inset: 0;
  z-index: 200;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
  background: rgba(0, 0, 0, 0.66);
  backdrop-filter: blur(3px);
  animation: fadeIn 0.12s ease;
}
.modal {
  width: min(560px, 100%);
  max-height: min(84vh, 720px);
  display: flex;
  flex-direction: column;
  background: #151517;
  border: 1px solid var(--border-strong);
  border-radius: 14px;
  box-shadow: 0 24px 80px rgba(0, 0, 0, 0.7);
  animation: modalIn 0.14s ease;
  overflow: hidden;
}
.modal-sm { width: min(460px, 100%); }
.confirm-backdrop { z-index: 260; }
.confirm-message {
  font-size: 12.5px;
  line-height: 1.55;
  color: var(--text-dim);
  white-space: pre-line;
}
.modal-head {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  padding: 15px 18px;
  border-bottom: 1px solid var(--border);
  flex-shrink: 0;
}
.modal-head h2 { font-size: 15px; font-weight: 700; }
.modal-head p { font-size: 11.5px; color: var(--text-faint); margin-top: 2px; }
.modal-head .icon-btn { margin-left: auto; width: 28px; height: 28px; }

.modal-body {
  padding: 15px 18px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 13px;
  min-height: 0;
}

.field { display: flex; flex-direction: column; gap: 5px; }
.field > span {
  font-size: 9.5px;
  text-transform: uppercase;
  letter-spacing: 0.5px;
  color: var(--text-faint);
  font-weight: 600;
}
.field > span em {
  font-style: normal;
  text-transform: none;
  letter-spacing: 0;
  font-weight: 400;
}
.field input {
  background: var(--bg-elev);
  border: 1px solid var(--border-strong);
  border-radius: 8px;
  padding: 8px 10px;
  color: var(--text);
  font-size: 12.5px;
  font-family: inherit;
  width: 100%;
  outline: none;
}
.field input:focus { border-color: var(--accent-dim); }
.field small { font-size: 10.5px; color: var(--text-faint); }

.pick-actions { display: flex; gap: 8px; flex-wrap: wrap; }

.picked-list {
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 4px;
  max-height: 180px;
  overflow-y: auto;
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 4px;
  background: var(--bg);
}
.picked-list li {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 7px;
  border-radius: 6px;
  background: var(--bg-elev);
  min-width: 0;
}
.picked-ico { color: var(--accent); display: flex; flex-shrink: 0; }
.picked-name {
  flex: 1;
  min-width: 0;
  font-size: 11.5px;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.picked-name small {
  font-family: "SF Mono", Monaco, monospace;
  font-size: 9px;
  color: var(--text-faint);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.modal-drop {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 4px;
  padding: 22px 14px;
  border: 1.5px dashed var(--border-strong);
  border-radius: 10px;
  color: var(--text-faint);
  cursor: pointer;
  background: var(--bg);
  transition: border-color 0.15s, color 0.15s, background 0.15s;
}
.modal-drop:hover {
  border-color: var(--accent-dim);
  color: var(--accent);
  background: rgba(77, 208, 225, 0.04);
}
.modal-drop span { font-size: 12px; color: var(--text-dim); }
.modal-drop small { font-size: 10.5px; }

.callout {
  padding: 9px 11px;
  border-radius: 8px;
  background: rgba(77, 208, 225, 0.05);
  border: 1px solid var(--border);
  color: var(--text-dim);
  font-size: 11.5px;
  line-height: 1.45;
}
.callout.warning {
  background: rgba(255, 167, 38, 0.07);
  border-color: rgba(255, 167, 38, 0.25);
  color: var(--warning);
}

.modal-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 12px 18px;
  border-top: 1px solid var(--border);
  flex-wrap: wrap;
  flex-shrink: 0;
}
.foot-info {
  font-size: 10.5px;
  color: var(--text-faint);
  font-family: "SF Mono", Monaco, monospace;
}
.modal-foot > div { display: flex; gap: 8px; }

@keyframes fadeIn {
  from { opacity: 0; }
  to { opacity: 1; }
}
@keyframes modalIn {
  from { opacity: 0; transform: translateY(-8px) scale(0.99); }
  to { opacity: 1; transform: none; }
}

/* ═══ Overlay de dépôt ══════════════════════════════════════ */
.drop-overlay {
  position: fixed;
  inset: 0;
  z-index: 300;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 12px;
  background: rgba(10, 10, 10, 0.82);
  backdrop-filter: blur(3px);
  border: 2px dashed var(--accent);
  color: var(--accent);
  font-size: 16px;
  font-weight: 600;
  pointer-events: none;
}

/* ═══ Réglage du pair (auto-acceptation) ════════════════════ */
.peer-option {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 10px 11px;
  margin-bottom: 10px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--bg-elev);
  color: var(--text-dim);
  font-family: inherit;
  text-align: left;
  cursor: pointer;
  transition: background 0.15s, border-color 0.15s;
}
.peer-option:hover { border-color: var(--border-strong); background: var(--bg-hover); }
.peer-option.on {
  border-color: var(--accent-dim);
  background: rgba(77, 208, 225, 0.07);
}
.peer-option-ico { display: flex; color: var(--text-faint); flex-shrink: 0; }
.peer-option.on .peer-option-ico { color: var(--accent); }
.peer-option-text {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.peer-option-text strong { font-size: 11.5px; font-weight: 600; color: var(--text); }
.peer-option-text small { font-size: 9.5px; color: var(--text-faint); line-height: 1.35; }

.switch {
  position: relative;
  width: 26px;
  height: 14px;
  border-radius: 999px;
  background: var(--bg);
  border: 1px solid var(--border-strong);
  flex-shrink: 0;
  transition: background 0.15s, border-color 0.15s;
}
.switch::after {
  content: "";
  position: absolute;
  top: 1px;
  left: 1px;
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background: var(--text-faint);
  transition: transform 0.15s, background 0.15s;
}
.switch.on { background: rgba(77, 208, 225, 0.25); border-color: var(--accent-dim); }
.switch.on::after { transform: translateX(12px); background: var(--accent); }

/* ═══ File priorisée ════════════════════════════════════════ */
.prio-queue {
  margin: 0 14px 10px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--bg-panel);
  overflow: hidden;
}
.prio-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 9px 12px;
  border-bottom: 1px solid var(--border);
  flex-wrap: wrap;
}
.prio-title { display: flex; align-items: center; gap: 7px; color: var(--accent); }
.prio-title strong { font-size: 12px; }
.prio-count {
  min-width: 20px;
  padding: 1px 7px;
  border-radius: 999px;
  background: rgba(77, 208, 225, 0.12);
  color: var(--accent);
  font-size: 10px;
  text-align: center;
}
.prio-actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.prio-hint { font-size: 10px; color: var(--text-faint); }
.prio-list { max-height: 230px; overflow-y: auto; }
.prio-row {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 6px 10px;
  border-bottom: 1px solid var(--border);
  font-size: 11px;
}
.prio-row:last-child { border-bottom: none; }
.prio-row:hover { background: var(--bg-hover); }
.prio-rank {
  width: 20px;
  text-align: right;
  color: var(--text-faint);
  font-family: "SF Mono", Monaco, monospace;
  font-size: 10px;
  flex-shrink: 0;
}
.prio-ico { color: var(--text-dim); display: flex; }
.prio-ico.folder { color: var(--accent-dim); }
.prio-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  display: flex;
  align-items: baseline;
  gap: 6px;
}
.prio-name small { font-size: 9px; color: var(--text-faint); flex-shrink: 0; }
.prio-select {
  background: var(--bg-elev);
  border: 1px solid var(--border);
  color: var(--text-dim);
  border-radius: 6px;
  font-size: 10px;
  font-family: inherit;
  padding: 3px 5px;
}
.prio-select.prio-haute { color: var(--error); }
.prio-select.prio-basse { color: var(--text-faint); }
.prio-row .icon-btn:disabled { opacity: 0.25; cursor: default; }
.prio-more { margin: 6px 10px 8px; }

/* ═══ Arborescence dépliable ════════════════════════════════ */
.folder-row { cursor: pointer; }
.folder-row .row-name { font-weight: 600; }
.folder-caret {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  border: none;
  background: transparent;
  color: var(--text-dim);
  border-radius: 5px;
  cursor: pointer;
  flex-shrink: 0;
}
.folder-caret svg { transition: transform 0.15s; }
.folder-caret.open svg { transform: rotate(90deg); }
.folder-caret:hover { background: var(--bg-elev); color: var(--text); }
.folder-count {
  font-size: 9.5px;
  color: var(--text-faint);
  background: var(--bg-elev);
  border: 1px solid var(--border);
  border-radius: 999px;
  padding: 1px 6px;
  flex-shrink: 0;
}
.folder-toggle-hint {
  font-size: 9px;
  color: var(--text-faint);
  margin-left: auto;
  flex-shrink: 0;
}
.group-children {
  margin: 2px 0 8px 26px;
  padding-left: 3px;
  border-left: 1px solid var(--border);
}
.trow.child {
  position: relative;
  margin-left: calc((var(--depth, 1) - 1) * 14px);
  background: rgba(0, 0, 0, 0.1);
  border-radius: 7px;
}
.trow.child:hover { background: var(--bg-hover); }
.trow.subfolder-row {
  background: rgba(77, 208, 225, 0.035);
  box-shadow: inset 2px 0 0 rgba(77, 208, 225, 0.2);
}
.trow.subfolder-row:hover { background: var(--bg-hover); }
.trow.child .row-icon { width: 28px; height: 28px; border-radius: 7px; }
.trow .row-icon.folder.small { width: 26px; height: 26px; border-radius: 7px; }
.trow.child .row-name { font-size: 11.8px; }
.trow.subfolder-row .row-name { font-weight: 600; }
.trow.child .row-meta { font-size: 9.5px; }
.row-check.partial { border-color: var(--accent-dim); }
.row-check .dash,
.tree-check .dash {
  width: 7px;
  height: 2px;
  border-radius: 1px;
  background: var(--accent);
  display: block;
}

/* ═══ Sélection partielle du composeur ══════════════════════ */
.picked-item {
  display: flex;
  flex-direction: column;
  gap: 5px;
  background: var(--bg-elev);
  border-radius: 7px;
  padding: 6px 7px;
}
.picked-row { display: flex; align-items: center; gap: 8px; min-width: 0; }
.pick-count {
  font-size: 9.5px;
  color: var(--accent);
  background: rgba(77, 208, 225, 0.1);
  border-radius: 999px;
  padding: 1px 7px;
  flex-shrink: 0;
  font-family: "SF Mono", Monaco, monospace;
}
.pick-expand svg { transition: transform 0.15s; }
.pick-expand.open svg { transform: rotate(90deg); }
.pick-note { font-size: 10px; color: var(--text-faint); padding: 2px 4px 4px; }
.pick-note.warning { color: var(--warning, #ffb74d); }
.pick-tree {
  border-top: 1px solid var(--border);
  padding-top: 5px;
}
.pick-tree-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 3px 2px 6px;
  font-size: 10px;
  color: var(--text-faint);
}
.pick-tree-list { max-height: 200px; overflow-y: auto; }
.tree-row {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 3px 4px 3px calc(4px + var(--depth, 0) * 14px);
  border-radius: 5px;
  cursor: pointer;
  min-width: 0;
}
.tree-row:hover { background: var(--bg-hover); }
.tree-row.dir .tree-name { color: var(--text-dim); font-weight: 600; }
.tree-check {
  width: 13px;
  height: 13px;
  border-radius: 4px;
  border: 1px solid var(--border-strong);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--bg);
  flex-shrink: 0;
}
.tree-check.on { background: var(--accent); border-color: var(--accent); }
.tree-check.partial { border-color: var(--accent-dim); }
.tree-ico { display: flex; color: var(--text-faint); flex-shrink: 0; }
.tree-row.dir .tree-ico { color: var(--accent-dim); }
.tree-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 11px;
}
.tree-size { font-size: 9px; color: var(--text-faint); flex-shrink: 0; font-family: "SF Mono", Monaco, monospace; }
.tree-row.ignored { opacity: 0.5; }
.tree-row.ignored .tree-name { text-decoration: line-through; }
.tree-ignored {
  font-size: 8.5px;
  color: var(--warning);
  flex-shrink: 0;
  text-transform: uppercase;
  letter-spacing: 0.3px;
}
.pick-more { margin-top: 5px; }

.pick-excluded {
  font-size: 9px;
  color: var(--warning);
  background: rgba(255, 167, 38, 0.08);
  border: 1px solid rgba(255, 167, 38, 0.2);
  border-radius: 999px;
  padding: 1px 6px;
  flex-shrink: 0;
  font-family: "SF Mono", Monaco, monospace;
}
.pick-exclusions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 4px;
  padding: 2px 2px 3px;
  border-top: 1px solid var(--border);
}
.excl-label {
  font-size: 8.5px;
  text-transform: uppercase;
  letter-spacing: 0.4px;
  color: var(--text-faint);
  font-weight: 600;
  margin-right: 2px;
}
.excl-chip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 7px;
  border-radius: 999px;
  border: 1px solid var(--border);
  background: transparent;
  color: var(--text-faint);
  font-size: 9.5px;
  font-family: inherit;
  cursor: pointer;
  transition: color 0.12s, border-color 0.12s, background 0.12s;
}
.excl-chip small {
  font-family: "SF Mono", Monaco, monospace;
  font-size: 8.5px;
  opacity: 0.8;
}
.excl-chip:hover { border-color: var(--border-strong); color: var(--text); }
.excl-chip.on {
  color: var(--warning);
  border-color: rgba(255, 167, 38, 0.35);
  background: rgba(255, 167, 38, 0.07);
}
.excl-reset {
  border: none;
  background: transparent;
  color: var(--accent);
  font-size: 9.5px;
  font-family: inherit;
  cursor: pointer;
  text-decoration: underline;
  padding: 2px 4px;
}

/* ═══ Processus d'envoi (assistant) ═════════════════════════ */
.modal-lg { width: min(780px, 100%); max-height: min(88vh, 820px); }
.composer-body { gap: 14px; }
.composer-list { max-height: 340px; }
.wizard-steps {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 18px;
  border-bottom: 1px solid var(--border);
  background: var(--bg);
  flex-shrink: 0;
}
.wizard-step {
  display: flex;
  align-items: center;
  gap: 7px;
  border: none;
  background: transparent;
  color: var(--text-faint);
  font-family: inherit;
  font-size: 11.5px;
  font-weight: 600;
  padding: 4px 6px;
  border-radius: 7px;
  cursor: pointer;
  white-space: nowrap;
  transition: color 0.12s, background 0.12s;
}
.wizard-step:hover:not(:disabled) { color: var(--text); background: var(--bg-hover); }
.wizard-step:disabled { opacity: 0.4; cursor: not-allowed; }
.wizard-step.on { color: var(--accent); }
.wizard-step.done { color: var(--text-dim); }
.wizard-num {
  width: 21px;
  height: 21px;
  border-radius: 50%;
  display: flex;
  align-items: center;
  justify-content: center;
  border: 1px solid var(--border-strong);
  font-size: 10px;
  font-family: "SF Mono", Monaco, monospace;
  flex-shrink: 0;
}
.wizard-step.on .wizard-num {
  background: rgba(77, 208, 225, 0.15);
  border-color: var(--accent-dim);
  color: var(--accent);
}
.wizard-step.done .wizard-num {
  background: rgba(102, 187, 106, 0.15);
  border-color: rgba(102, 187, 106, 0.35);
  color: var(--success);
}
.wizard-line { flex: 1; height: 1px; background: var(--border); }
.wizard-line.done { background: var(--accent-dim); }
.wizard-intro { display: flex; flex-direction: column; gap: 3px; }
.wizard-intro strong { font-size: 13px; font-weight: 700; }
.wizard-intro span { font-size: 11px; color: var(--text-faint); line-height: 1.45; }

.recap {
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border);
  border-radius: 10px;
  overflow: hidden;
  background: var(--bg);
}
.recap-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 9px 12px;
  border-bottom: 1px solid var(--border);
  font-size: 11.5px;
  min-width: 0;
}
.recap-row:last-child { border-bottom: none; }
.recap-row > span { color: var(--text-faint); flex-shrink: 0; }
.recap-row > strong {
  font-weight: 600;
  text-align: right;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 62%;
}
.recap-row > strong.bad { color: var(--warning); }

.prio-pick { display: flex; gap: 4px; background: var(--bg-elev); border: 1px solid var(--border); border-radius: 7px; padding: 3px; }
.prio-choice {
  flex: 1;
  border: none;
  background: transparent;
  color: var(--text-dim);
  font-family: inherit;
  font-size: 11px;
  padding: 6px 8px;
  border-radius: 5px;
  cursor: pointer;
}
.prio-choice:hover { color: var(--text); }
.prio-choice.on { background: rgba(77, 208, 225, 0.14); color: var(--accent); }

/* ═══ Responsive ════════════════════════════════════════════ */
@media (max-width: 1180px) {
  .console-body { grid-template-columns: minmax(0, 1fr) 320px; }
  .qstat strong { font-size: 14px; }
}

@media (max-width: 980px) {
  .console-body { grid-template-columns: 1fr; }
  .inspector {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    width: min(380px, 92vw);
    z-index: 40;
    transform: translateX(105%);
    transition: transform 0.2s ease;
    box-shadow: -16px 0 40px rgba(0, 0, 0, 0.5);
  }
  .inspector.open { transform: none; }
  .insp-scrim {
    display: block;
    position: absolute;
    inset: 0;
    z-index: 39;
    border: none;
    padding: 0;
    background: rgba(0, 0, 0, 0.5);
    cursor: default;
  }
  .row-btns { opacity: 1; }
}

@media (max-width: 700px) {
  .page-header { padding: 9px 12px; gap: 8px; }
  .console-title h1 { font-size: 14px; }
  .console-title span { display: none; }
  .peer-chip { display: none; }
  .queue-toolbar { padding: 12px 12px 10px; }
  .qstats { padding: 0 12px 10px; gap: 6px; }
  .qstat { padding: 7px 8px; }
  .qstat strong { font-size: 13px; }
  .qstat span { font-size: 8px; }
  .queue-filters { padding: 0 12px 10px; gap: 6px; }
  .search { min-width: 120px; max-width: none; flex: 1; }
  .queue-list { padding: 6px 6px 12px; }
  .trow { gap: 8px; padding: 8px; }
  .row-icon { width: 28px; height: 28px; }
  .row-meta { gap: 4px; font-size: 9px; }
  .state-badge { display: none; }
  .bulkbar { padding: 7px 12px; }
  .inspector { width: 100%; }
}

@media (max-width: 550px) {
  .page-header { flex-wrap: wrap; }
  .disconnect-btn { display: none; }
  .qt-actions .btn span { display: none; }
  .qt-actions .btn { padding: 7px 9px; }
  .qstats { grid-template-columns: repeat(2, 1fr); }
  .tabs { width: 100%; overflow-x: auto; }
  .search { width: 100%; flex-basis: 100%; max-width: none; }
  .row-pct { display: none; }
  .meta-eta { display: none; }
  .row-meta { font-size: 8.5px; }
  .modal-backdrop { padding: 10px; }
  .modal { max-height: 92vh; }
}
</style>
