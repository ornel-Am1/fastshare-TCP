// Wrappers Tauri avec fallback mock pour développement hors Tauri
const isTauri = typeof window.__TAURI__ !== "undefined";
const invoke = isTauri ? window.__TAURI__.core.invoke : null;
const listen = isTauri ? window.__TAURI__.event.listen : null;

export { isTauri, invoke, listen };

const delay = (ms) => new Promise(r => setTimeout(r, ms));

// ───── Identité
export async function identite_creer(pseudo) {
  if (isTauri) return invoke("compte_creer", { pseudo, mdp: "" });
  await delay(0);
  return { pseudo, account_id: "c53a17c9d4b2e8f1a09b7c3d5e6f8a2b", discovery_id: "7f2a8e01b93c4d66" };
}

export async function identite_info() {
  if (isTauri) return invoke("compte_info");
  return null;
}

// ───── Scan
export async function scanner(duree_s = 3) {
  if (isTauri) return invoke("scanner", { duree_s });
  await delay(duree_s * 1000);
  return [
    { discovery_id: "99512e1daaaaaaaaaaaaaaaaaaaaaaaa", pseudo: "bob", adresse: "192.168.1.42:8443" },
    { discovery_id: "a81f0c33bbbbbbbbbbbbbbbbbbbbbbbb", pseudo: "charlie", adresse: "192.168.1.43:8443" },
  ];
}

// ───── Session
export async function session_ouvrir(discovery_id, intent = null) {
  if (isTauri) console.log("[debug] Envoi session_ouvrir:", discovery_id); return invoke("session_ouvrir", { discovery_id, intent });
  await delay(0);
}
export async function session_fermer(pair_id = null) {
  if (isTauri) return invoke("session_fermer", { pair_id });
}
export async function session_info() {
  if (isTauri) return invoke("session_info");
  return null;
}

// ───── Chat
export async function envoyer_texte(id, contenu, pair_id = null) {
  if (isTauri) return invoke("envoyer_texte", { pair_id, id, contenu });
}

export async function supprimer_texte(id, pair_id = null) {
  if (isTauri) return invoke("supprimer_texte", { pair_id, id });
}

// ───── Permissions
export async function share_nas(actif) {
  if (isTauri) return invoke("share_nas", { actif });
}
export async function share_transfert(actif) {
  if (isTauri) return invoke("share_transfert", { actif });
}

// ───── Fichiers
export async function ls_distant(chemin) {
  if (isTauri) return invoke("ls_distant", { chemin });
  await delay(0);
  return [];
}
export async function get_fichier(chemin, dest) {
  if (isTauri) return invoke("get_fichier", { chemin, dest });
}
export async function get_dossier(chemin) {
  if (isTauri) return invoke("get_dossier", { chemin });
}

export async function envoyer_fichier_vers(chemin, chemin_distant) {
  if (isTauri) return invoke("envoyer_fichier_vers", { chemin, cheminDistant: chemin_distant });
}

export async function envoyer_dossier_vers(chemin, chemin_distant) {
  if (isTauri) return invoke("envoyer_dossier_vers", { chemin, cheminDistant: chemin_distant });
}

export async function dossier_reception() {
  if (isTauri) return invoke("dossier_reception");
}

export async function envoyer_fichier(chemin, pair_id = null) {
  if (isTauri) return invoke("envoyer_fichier", { pair_id, chemin });
}

export async function envoyer_path(chemin, pair_id = null) {
  console.log("[debug] api envoyer_path - reçu pair_id =", pair_id);
  if (isTauri) return invoke("envoyer_path", { pair_id, chemin });
}

export async function ouvrir_dossier(chemin) {
  if (isTauri) return invoke("ouvrir_dossier", { chemin });
}

export async function ouvrir_fichier(chemin) {
  if (isTauri) return invoke("ouvrir_fichier", { chemin });
}

export async function annuler_transfert(nom) {
  if (isTauri) return invoke("annuler_transfert", { nom });
}

export async function pause_transfert(nom) {
  if (isTauri) return invoke("pause_transfert", { nom });
}

export async function reprendre_transfert(nom) {
  if (isTauri) return invoke("reprendre_transfert", { nom });
}

export async function path_is_dir(chemin) {
  if (isTauri) return invoke("path_is_dir", { chemin });
  return false;
}
export async function fs_op(op, chemin, arg = "") {
  if (isTauri) return invoke("fs_op", { op, chemin, arg });
}

// ───── Historique / Notifications (stubs locaux pour l'instant)
export async function historique_lister() {
  if (isTauri) {
    try { return await invoke("historique_lister"); } catch { return []; }
  }
  return [];
}
export async function notifications_lister() {
  if (isTauri) {
    try { return await invoke("notifications_lister"); } catch { return []; }
  }
  return [];
}

// ───── Dialog
export async function pick_files() {
  if (!isTauri) return [];
  const { open } = await import("@tauri-apps/plugin-dialog");
  const result = await open({ multiple: true });
  if (!result) return [];
  return Array.isArray(result) ? result : [result];
}
export async function pick_folder() {
  if (!isTauri) return null;
  const { open } = await import("@tauri-apps/plugin-dialog");
  return open({ directory: true, multiple: false });
}


// ───── Settings
export async function settings_load() {
  if (isTauri) {
    try { return await invoke("settings_load"); } catch { return null; }
  }
  // Mock : lit localStorage
  const raw = localStorage.getItem("fastshare_settings");
  return raw ? JSON.parse(raw) : null;
}

export async function settings_save(config) {
  if (isTauri) return invoke("settings_save", { config });
  localStorage.setItem("fastshare_settings", JSON.stringify(config));
}

export async function settings_reset() {
  if (isTauri) return invoke("settings_reset");
  localStorage.removeItem("fastshare_settings");
}



// ───── Charger un compte depuis .trfcompte
export async function compte_charger(chemin, mdp) {
  if (isTauri) return invoke("compte_charger", { chemin, mdp });
  await delay(0);
  return {
    pseudo: "alice",
    account_id: "c53a17c9d4b2e8f1a09b7c3d5e6f8a2b",
    discovery_id: "7f2a8e01b93c4d66",
    temporaire: false,
  };
}



// ───── Déconnexion
export async function logout() {
  if (isTauri) return invoke("logout");
}


// ───── Link d'appareil
export async function link_demander(discovery_id) {
  if (isTauri) return invoke("link_demander", { discovery_id });
  // Mock : simule latence
  await delay(0);
  return { ok: true };
}

export async function link_accepter() {
  if (isTauri) return invoke("link_accepter");
}

export async function link_refuser() {
  if (isTauri) return invoke("link_refuser");
}


// ───── Validation manuelle des connexions
export async function connection_accepter(conn_id) {
  if (isTauri) return invoke("connection_accepter", { conn_id });
}
export async function connection_refuser(conn_id) {
  if (isTauri) return invoke("connection_refuser", { conn_id });
}


export async function session_demander_perm(intent) {
  if (isTauri) return invoke("session_demander_perm", { intent });
}

export async function sessions_actives() {
  if (isTauri) {
    try { return await invoke("sessions_actives"); }
    catch { return []; }
  }
  return [];
}

export async function lancer_benchmark() {
  if (isTauri) return invoke("lancer_benchmark");
  return { lecture_mbs: 500, ecriture_mbs: 150 };
}


export async function lancer_benchmark_rafale(taille_mo = 10) {
  if (isTauri) return invoke("lancer_benchmark_rafale", { tailleMo: taille_mo });
  return 150.0;
}
