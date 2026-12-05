//! Commandes Tauri appelées depuis le frontend via `invoke()`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tauri::State;

use transfert_core::identite::Appareil;
use transfert_core::offres::Offres;
use transfert_core::protocole::Message;
use transfert_core::stockage;
use transfert_core::visibilite;
use transfert_core::{client, serveur};
use transfert_core::serveur::UiEvent;

use crate::dto::*;
use crate::etat::EtatApp;
use crate::config::{self, Config};

// ════════════════════════════════════════════════════════════
// Compte
// ════════════════════════════════════════════════════════════

#[tauri::command]
pub async fn compte_creer(
    pseudo: String,
    mdp: String,
    state: State<'_, EtatApp>,
) -> Result<CompteInfoDto, String> {
    let home = std::env::var("HOME").map_err(|e| e.to_string())?;
    let chemin = PathBuf::from(&home).join(".fastshare").join(format!("{}.trfcompte", pseudo));
    if let Some(p) = chemin.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }

    let cle = ed25519_dalek::SigningKey::generate(&mut rand::rngs::OsRng);
    let discovery = transfert_core::identite::DiscoveryId::random();
    let dev = ed25519_dalek::SigningKey::generate(&mut rand::rngs::OsRng);

    stockage::sauvegarder_compte(&chemin, &pseudo, &cle, discovery, &dev.verifying_key(), &mdp, true)
        .map_err(|e| format!("sauvegarde : {e}"))?;

    let charge = stockage::charger_compte(&chemin, &mdp, &dev.verifying_key())
        .map_err(|e| format!("chargement : {e}"))?;

    let compte = Arc::new(charge.vers_compte());
    let appareil = Arc::new(Appareil::generer(&compte));

    let info = CompteInfoDto {
        pseudo: compte.pseudo.clone(),
        account_id: compte.account_id.hex(),
        discovery_id: compte.discovery_id.hex(),
    };

    *state.compte.write().await = Some(compte);
    *state.appareil.write().await = Some(appareil);

    demarrer_services(&state).await?;

    Ok(info)
}

#[tauri::command]
pub async fn compte_charger(
    chemin: String,
    mdp: String,
    state: State<'_, EtatApp>,
) -> Result<CompteInfoDto, String> {
    let dev = ed25519_dalek::SigningKey::generate(&mut rand::rngs::OsRng);
    let charge = stockage::charger_compte(std::path::Path::new(&chemin), &mdp, &dev.verifying_key())
        .map_err(|e| format!("chargement : {e}"))?;

    let compte = Arc::new(charge.vers_compte());
    let appareil = Arc::new(Appareil::generer(&compte));

    let info = CompteInfoDto {
        pseudo: compte.pseudo.clone(),
        account_id: compte.account_id.hex(),
        discovery_id: compte.discovery_id.hex(),
    };

    *state.compte.write().await = Some(compte);
    *state.appareil.write().await = Some(appareil);

    demarrer_services(&state).await?;

    Ok(info)
}

#[tauri::command]
pub async fn compte_info(state: State<'_, EtatApp>) -> Result<CompteInfoDto, String> {
    let c = state.compte.read().await;
    let compte = c.as_ref().ok_or("Aucun compte chargé")?;
    Ok(CompteInfoDto {
        pseudo: compte.pseudo.clone(),
        account_id: compte.account_id.hex(),
        discovery_id: compte.discovery_id.hex(),
    })
}

#[tauri::command]
pub async fn logout(state: State<'_, EtatApp>) -> Result<(), String> {
    // 1. Fermer la session active
    if let Some(s) = state.session_active.write().await.take() {
        let _ = s.clone_tx().send(Message::Bye).await;
    }

    // 2. Arrêter le serveur TCP
    if let Some(h) = state.serveur.write().await.take() {
        h.arreter();
    }

    // 3. Arrêter la visibilité UDP
    if let Some(h) = state.visibilite.write().await.take() {
        h.arreter();
    }

    // 4. Nettoyer l'état
    *state.compte.write().await = None;
    *state.appareil.write().await = None;
    state.pairs.write().await.clear();

    Ok(())
}

// ════════════════════════════════════════════════════════════
// Visibilité
// ════════════════════════════════════════════════════════════

#[tauri::command(rename_all = "snake_case")]
pub async fn scanner(
    duree_s: u64,
    state: State<'_, EtatApp>,
) -> Result<Vec<PairDto>, String> {
    let discovery = {
        let c = state.compte.read().await;
        c.as_ref().ok_or("Aucun compte chargé")?.discovery_id
    };

    let pairs = visibilite::scanner(Duration::from_secs(duree_s), Some(discovery))
        .await
        .map_err(|e| e.to_string())?;

    *state.pairs.write().await = pairs.clone();

    Ok(pairs.into_iter().map(|p| PairDto {
        pseudo: p.pseudo,
        discovery_id: p.discovery_id.hex(),
        adresse: p.adresse.to_string(),
    }).collect())
}

#[tauri::command]
pub async fn visibilite_statut(state: State<'_, EtatApp>) -> Result<bool, String> {
    Ok(state.visibilite.read().await.is_some())
}

// ════════════════════════════════════════════════════════════
// Session
// ════════════════════════════════════════════════════════════

#[tauri::command(rename_all = "snake_case")]
pub async fn session_ouvrir(
    discovery_id: String,
    intent: Option<String>,
    state: State<'_, EtatApp>,
) -> Result<(), String> {
    eprintln!("[debug] session_ouvrir reçu : discovery_id = {:?}", discovery_id);
    // Résoudre le discovery_id complet à partir du préfixe
    let discovery_complet_hex = {
        let pairs = state.pairs.read().await;
        pairs.iter()
            .find(|p| p.discovery_id.hex().starts_with(&discovery_id))
            .map(|p| p.discovery_id.hex())
            .ok_or_else(|| format!("Pair {} introuvable", discovery_id))?
    };
    // Refuser seulement si CE pair précis est déjà connecté
    if state.session_par_id(&discovery_complet_hex).await.is_some() {
        return Err(format!("Session avec {} déjà ouverte", discovery_id));
    }

    let (compte, appareil) = {
        let c = state.compte.read().await.clone().ok_or("Aucun compte")?;
        let a = state.appareil.read().await.clone().ok_or("Pas d'appareil")?;
        (c, a)
    };

    let addr = {
        let pairs = state.pairs.read().await;
        pairs.iter()
            .find(|p| p.discovery_id.hex().starts_with(&discovery_id))
            .map(|p| p.adresse)
            .ok_or_else(|| format!("Pair {} introuvable", discovery_id))?
    };

    let ui_tx = state.ui_tx.clone();
    let session_active = state.session_active.clone();
    let sessions = state.sessions.clone();
    let config = state.config.clone();

    crate::runtime_transfert::spawn(async move {
        let _ = client::ouvrir_session(addr, &compte, &appareil, intent, ui_tx, session_active, Some(sessions), config).await;
    });

    Ok(())
}

#[tauri::command]
pub async fn session_fermer(
    pair_id: Option<String>,
    state: State<'_, EtatApp>,
) -> Result<(), String> {
    let handle = state.resoudre_session(pair_id.as_deref()).await;
    if let Some(s) = handle {
        let key = s.pair_discovery_id.hex();
        // Retirer de la HashMap sessions
        state.retirer_session(&key).await;
        // Retirer de session_active si c'est le même pair (backward-compat)
        let mut active = state.session_active.write().await;
        if active.as_ref().map(|h| h.pair_discovery_id.hex()) == Some(key.clone()) {
            *active = None;
        }
        drop(active);
        // Notifier le pair
        let _ = s.clone_tx().send(Message::Bye).await;
    }
    Ok(())
}

#[tauri::command]
pub async fn sessions_actives(state: State<'_, EtatApp>) -> Result<Vec<SessionActiveDto>, String> {
    let sessions = state.lister_sessions().await;
    Ok(sessions.into_iter()
        .map(|(discovery_id, pseudo)| SessionActiveDto {
            discovery_id,
            pseudo,
        })
        .collect())
}

#[tauri::command]
pub async fn session_info(
    pair_id: Option<String>,
    state: State<'_, EtatApp>,
) -> Result<Option<SessionInfoDto>, String> {
    let Some(s) = state.resoudre_session(pair_id.as_deref()).await else {
        return Ok(None);
    };
    Ok(Some(SessionInfoDto {
        pair_pseudo: s.pair_pseudo.clone(),
        pair_discovery_id: s.pair_discovery_id.hex(),
        je_donne: OffresDto { nas: s.je_donne.nas, transfert: s.je_donne.transfert },
        il_donne: OffresDto { nas: s.il_donne.nas, transfert: s.il_donne.transfert },
    }))
}

#[tauri::command]
pub async fn session_actuelle(
    pair_id: Option<String>,
    state: State<'_, EtatApp>,
) -> Result<Option<SessionInfoDto>, String> {
    session_info(pair_id, state).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn envoyer_texte(
    pair_id: Option<String>,
    id: String,
    contenu: String,
    state: State<'_, EtatApp>,
) -> Result<(), String> {
    let s = state.resoudre_session(pair_id.as_deref()).await.ok_or("Aucune session active")?;
    s.clone_tx().send(Message::Texte { contenu, id }).await
        .map_err(|e| e.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn supprimer_texte(
    pair_id: Option<String>,
    id: String,
    state: State<'_, EtatApp>,
) -> Result<(), String> {
    let s = state.resoudre_session(pair_id.as_deref()).await.ok_or("Aucune session active")?;
    s.clone_tx().send(Message::SupprimerTexte { id }).await
        .map_err(|e| e.to_string())
}

// ════════════════════════════════════════════════════════════
// Permissions
// ════════════════════════════════════════════════════════════

#[tauri::command(rename_all = "snake_case")]
pub async fn share_nas(pair_id: Option<String>, actif: bool, state: State<'_, EtatApp>) -> Result<(), String> {
    modifier_perms(&state, pair_id, |o| o.nas = actif).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn share_transfert(pair_id: Option<String>, actif: bool, state: State<'_, EtatApp>) -> Result<(), String> {
    modifier_perms(&state, pair_id, |o| o.transfert = actif).await
}

async fn modifier_perms<F>(
    state: &State<'_, EtatApp>,
    pair_id: Option<String>,
    f: F,
) -> Result<(), String>
where F: FnOnce(&mut Offres) {
    let mut g = state.sessions.write().await;
    let key = if let Some(pid) = pair_id {
        pid
    } else if g.len() == 1 {
        g.keys().next().unwrap().clone()
    } else {
        return Err("Pas de session unique".into());
    };
    let s = g.get_mut(&key).ok_or("Aucune session active")?;
    f(&mut s.je_donne);
    let offres = s.je_donne;
    let tx = s.clone_tx();
    drop(g);
    tx.send(Message::PermUpdate { je_donne: offres }).await
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ════════════════════════════════════════════════════════════
// Fichiers
// ════════════════════════════════════════════════════════════

#[tauri::command(rename_all = "snake_case")]
pub async fn ls_distant(pair_id: Option<String>, chemin: String, state: State<'_, EtatApp>) -> Result<(), String> {
    let s = state.resoudre_session(pair_id.as_deref()).await.ok_or("Aucune session active")?;
    if !s.il_donne.nas { return Err("NAS non accordé".into()); }
    s.clone_tx().send(Message::LsDemande { chemin }).await
        .map_err(|e| e.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_fichier(pair_id: Option<String>, chemin: String, dest: String, state: State<'_, EtatApp>) -> Result<(), String> {
    let s = state.resoudre_session(pair_id.as_deref()).await.ok_or("Aucune session active")?;
    if !s.il_donne.nas { return Err("NAS non accordé".into()); }

    let nom = std::path::Path::new(&chemin)
        .file_name().and_then(|x| x.to_str())
        .unwrap_or("fichier").to_string();

    let dest_path = if PathBuf::from(&dest).exists() {
        let parent = PathBuf::from(&dest).parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        transfert_core::fichiers::unique_dest(&parent, &nom)
    } else {
        PathBuf::from(&dest)
    };
    let t = transfert_core::fichiers::TransfertEnCours::nouveau(
        nom.clone(), 0, "".into(), dest_path
    ).await.map_err(|e| e.to_string())?;
    *s.transfert.lock().await = Some(t);

    s.clone_tx().send(Message::FichierDemande {
        sens: "get".into(), nom,
        chemin_distant: chemin, taille: 0, hash: "".into(),
    }).await.map_err(|e| e.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_dossier(pair_id: Option<String>, chemin: String, state: State<'_, EtatApp>) -> Result<(), String> {
    let s = state.resoudre_session(pair_id.as_deref()).await.ok_or("Aucune session active")?;
    if !s.il_donne.nas { return Err("NAS non accordé".into()); }
    s.clone_tx().send(Message::GetDossierDemande { chemin }).await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn path_is_dir(chemin: String) -> Result<bool, String> {
    Ok(std::path::PathBuf::from(chemin).is_dir())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn envoyer_path(pair_id: Option<String>, chemin: String, state: State<'_, EtatApp>) -> Result<(), String> {
    eprintln!("[debug] envoyer_path reçu : pair_id = {:?}, chemin = {:?}", pair_id, chemin);
    let path = PathBuf::from(&chemin);
    if path.is_dir() {
        envoyer_dossier(pair_id, chemin, state).await
    } else {
        envoyer_fichier(pair_id, chemin, state).await
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn envoyer_fichier(pair_id: Option<String>, chemin: String, state: State<'_, EtatApp>) -> Result<(), String> {
    let (tx, pair, ui, annulations, pause_states) = {
        let s = state.resoudre_session(pair_id.as_deref()).await.ok_or("Aucune session active")?;
        if !s.il_donne.transfert { return Err("Transfert non accordé".into()); }
        (s.clone_tx(), s.pair_pseudo.clone(), state.ui_tx.clone(), s.annulations.clone(), s.pause_states.clone())
    };
    let path = PathBuf::from(&chemin);
    let nom = path.file_name().and_then(|x| x.to_str())
        .unwrap_or("fichier").to_string();
    crate::runtime_transfert::spawn(async move {
        let _ = client::envoyer_fichier(&tx, &path, &nom, &ui, &pair, annulations, pause_states).await;
    });
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn envoyer_dossier(pair_id: Option<String>, chemin: String, state: State<'_, EtatApp>) -> Result<(), String> {
    let (tx, pair, ui, annulations, pause_states) = {
        let s = state.resoudre_session(pair_id.as_deref()).await.ok_or("Aucune session active")?;
        if !s.il_donne.transfert { return Err("Transfert non accordé".into()); }
        (s.clone_tx(), s.pair_pseudo.clone(), state.ui_tx.clone(), s.annulations.clone(), s.pause_states.clone())
    };

    let dir = PathBuf::from(&chemin);
    if !dir.is_dir() { return Err(format!("{} n'est pas un dossier", chemin)); }

    let base_name = dir.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("dossier")
        .to_string();

    let pair_notif = pair.clone();
    let ui_notif = ui.clone();
    let base_name_notif = base_name.clone();
    tauri::async_runtime::spawn(async move {
        if let Ok(fichiers) = transfert_core::fichiers::parcourir_dossier(&dir) {
            for (local, rel) in fichiers {
                let nom_distant = format!("{}/{}", base_name, rel);
                let _ = client::envoyer_fichier(&tx, &local, &nom_distant, &ui, &pair, annulations.clone(), pause_states.clone()).await;
            }
            // Notification de fin de dossier
            let _ = ui_notif.send(transfert_core::serveur::UiEvent::FichierEnvoye {
                pair_pseudo: pair_notif,
                nom: base_name_notif,
            }).await;
        }
    });

    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn dossier_reception(state: State<'_, EtatApp>) -> Result<String, String> {
    Ok(state.config.dossier_transferts.to_string_lossy().to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn fs_op(
    pair_id: Option<String>,
    op: String,
    chemin: String,
    arg: String,
    state: State<'_, EtatApp>,
) -> Result<(), String> {
    let s = state.resoudre_session(pair_id.as_deref()).await.ok_or("Aucune session active")?;
    if !s.il_donne.nas { return Err("NAS non accordé".into()); }
    s.clone_tx().send(Message::FsOpDemande { op, chemin, arg }).await
        .map_err(|e| e.to_string())
}

// ════════════════════════════════════════════════════════════
// Historique / Notifications (stubs pour v1.0)
// ════════════════════════════════════════════════════════════

#[tauri::command]
pub async fn historique_lister() -> Result<Vec<EntreeHistDto>, String> {
    let list = crate::historique::lister();
    Ok(list.into_iter().map(|h| EntreeHistDto {
        id: h.id,
        date: h.date,
        date_key: h.date_key,
        type_: h.type_,
        icon: h.icon,
        nom: h.nom,
        taille: h.taille,
        pair: h.pair,
        integrite: h.integrite,
    }).collect())
}

#[tauri::command]
pub async fn notifications_lister() -> Result<Vec<NotifDto>, String> {
    // TODO v1.1 : notifications persistantes
    Ok(vec![])
}

// ════════════════════════════════════════════════════════════
// Statut
// ════════════════════════════════════════════════════════════

#[tauri::command]
pub async fn statut(state: State<'_, EtatApp>) -> Result<StatutDto, String> {
    Ok(StatutDto {
        compte_charge: state.compte.read().await.is_some(),
        serveur_actif: state.serveur.read().await.is_some(),
        visibilite_active: state.visibilite.read().await.is_some(),
        session_active: state.session_active.read().await.is_some(),
    })
}

// ════════════════════════════════════════════════════════════
// Démarrage des services
// ════════════════════════════════════════════════════════════

async fn demarrer_services(state: &State<'_, EtatApp>) -> Result<(), String> {
    let compte = state.compte.read().await.clone().ok_or("Aucun compte")?;
    let discovery = compte.discovery_id;
    let pseudo = compte.pseudo.clone();

    {
        let mut v = state.visibilite.write().await;
        if v.is_none() {
            let _g = crate::runtime_transfert::obtenir().enter();
            match visibilite::demarrer_annonce(pseudo.clone(), discovery, 8443) {
                Ok((h, _rx)) => { *v = Some(h); }
                Err(e) => eprintln!("[visibilite] {e}"),
            }
        }
    }

    {
        let mut s = state.serveur.write().await;
            let _g = crate::runtime_transfert::obtenir().enter();
        if s.is_none() {
            match serveur::demarrer(
                8443,
                compte.clone(),
                state.ui_tx.clone(),
                state.session_active.clone(),
                state.config.clone(),
                Some(state.connection_pending.clone()),
            ) {
                Ok(h) => { *s = Some(h); }
                Err(e) => return Err(format!("serveur : {e}")),
            }
        }
    }

    Ok(())
}


// ════════════════════════════════════════════════════════════
// Ouvrir dossier / fichier (via tauri-plugin-opener)
// ════════════════════════════════════════════════════════════

#[tauri::command(rename_all = "snake_case")]
pub async fn ouvrir_dossier(chemin: String) -> Result<(), String> {
    let path = PathBuf::from(&chemin);
    let dir = if path.is_file() {
        path.parent()
            .map(|p| p.to_path_buf())
            .ok_or_else(|| format!("Pas de dossier parent : {chemin}"))?
    } else {
        path
    };
    if !dir.exists() {
        return Err(format!("Dossier introuvable : {}", dir.display()));
    }
    std::process::Command::new("xdg-open")
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("xdg-open : {e}"))?;
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ouvrir_fichier(chemin: String) -> Result<(), String> {
    let path = PathBuf::from(&chemin);
    if !path.exists() {
        return Err(format!("Fichier introuvable : {chemin}"));
    }
    std::process::Command::new("xdg-open")
        .arg(&path)
        .spawn()
        .map_err(|e| format!("xdg-open : {e}"))?;
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn envoyer_fichier_vers(
    pair_id: Option<String>,
    chemin: String,
    chemin_distant: String,
    state: State<'_, EtatApp>,
) -> Result<(), String> {
    let (tx, pair, ui, annulations, pause_states) = {
        let s = state.resoudre_session(pair_id.as_deref()).await.ok_or("Aucune session active")?;
        if !s.il_donne.transfert { return Err("Transfert non accordé".into()); }
        (s.clone_tx(), s.pair_pseudo.clone(), state.ui_tx.clone(), s.annulations.clone(), s.pause_states.clone())
    };
    let path = PathBuf::from(&chemin);
    if !path.is_file() { return Err(format!("{} n'est pas un fichier", chemin)); }
    let nom_local = path.file_name().and_then(|x| x.to_str())
        .unwrap_or("fichier").to_string();
    let nom_distant = if chemin_distant == "/" || chemin_distant.is_empty() {
        nom_local
    } else {
        format!("{}/{}", chemin_distant.trim_end_matches('/'), nom_local)
    };
    crate::runtime_transfert::spawn(async move {
        let _ = client::envoyer_fichier(&tx, &path, &nom_distant, &ui, &pair, annulations, pause_states).await;
    });
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn envoyer_dossier_vers(
    pair_id: Option<String>,
    chemin: String,
    chemin_distant: String,
    state: State<'_, EtatApp>,
) -> Result<(), String> {
    let (tx, pair, ui, annulations, pause_states) = {
        let s = state.resoudre_session(pair_id.as_deref()).await.ok_or("Aucune session active")?;
        if !s.il_donne.transfert { return Err("Transfert non accordé".into()); }
        (s.clone_tx(), s.pair_pseudo.clone(), state.ui_tx.clone(), s.annulations.clone(), s.pause_states.clone())
    };
    let dir = PathBuf::from(&chemin);
    if !dir.is_dir() { return Err(format!("{} n'est pas un dossier", chemin)); }
    let base_name = dir.file_name().and_then(|s| s.to_str())
        .unwrap_or("dossier").to_string();
    let prefixe = if chemin_distant == "/" || chemin_distant.is_empty() {
        base_name
    } else {
        format!("{}/{}", chemin_distant.trim_end_matches('/'), base_name)
    };
    crate::runtime_transfert::spawn(async move {
        if let Ok(fichiers) = transfert_core::fichiers::parcourir_dossier(&dir) {
            for (local, rel) in fichiers {
                let nom_distant = format!("{}/{}", prefixe, rel);
                let _ = client::envoyer_fichier(&tx, &local, &nom_distant, &ui, &pair, annulations.clone(), pause_states.clone()).await;
            }
        }
    });
    Ok(())
}

// ════════════════════════════════════════════════════════════
// Pause / Reprise de transfert
// ════════════════════════════════════════════════════════════

#[tauri::command(rename_all = "snake_case")]
pub async fn pause_transfert(pair_id: Option<String>, nom: String, state: State<'_, EtatApp>) -> Result<(), String> {
    let (tx, pause_states) = {
        let s = state.resoudre_session(pair_id.as_deref()).await.ok_or("Aucune session active")?;
        (s.clone_tx(), s.pause_states.clone())
    };
    {
        let map = pause_states.lock().await;
        if let Some(ps) = map.get(&nom) {
            ps.pause();
        } else {
            return Err(format!("Transfert '{}' introuvable", nom));
        }
    }
    tx.send(Message::PauseFichier { nom }).await.map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reprendre_transfert(pair_id: Option<String>, nom: String, state: State<'_, EtatApp>) -> Result<(), String> {
    let (tx, pause_states) = {
        let s = state.resoudre_session(pair_id.as_deref()).await.ok_or("Aucune session active")?;
        (s.clone_tx(), s.pause_states.clone())
    };
    {
        let map = pause_states.lock().await;
        if let Some(ps) = map.get(&nom) {
            ps.resume();
        } else {
            return Err(format!("Transfert '{}' introuvable", nom));
        }
    }
    tx.send(Message::ReprendreFichier { nom }).await.map_err(|e| e.to_string())?;
    Ok(())
}

// ════════════════════════════════════════════════════════════
// Annulation de transfert
// ════════════════════════════════════════════════════════════

#[tauri::command(rename_all = "snake_case")]
pub async fn annuler_transfert(
    pair_id: Option<String>,
    nom: String,
    state: State<'_, EtatApp>,
) -> Result<(), String> {
    let (tx, ui, annulations, transfert_shared, pair) = {
        let s = state.resoudre_session(pair_id.as_deref()).await.ok_or("Aucune session active")?;
        (s.clone_tx(), state.ui_tx.clone(), s.annulations.clone(), s.transfert.clone(), s.pair_pseudo.clone())
    };

    // Annuler le token local si on est l'émetteur
    {
        let map = annulations.lock().await;
        if let Some(token) = map.get(&nom) {
            token.cancel();
        }
    }

    // Nettoyer le fichier partiel si on est le récepteur
    {
        let mut g = transfert_shared.lock().await;
        if let Some(t) = g.take() {
            if t.nom == nom {
                let _ = tokio::fs::remove_file(&t.destination).await;
            } else {
                *g = Some(t);
            }
        }
    }

    // Notifier le pair
    tx.send(Message::AnnulerFichier { nom: nom.clone() }).await
        .map_err(|e| e.to_string())?;

    // Émettre l'événement côté front
    let _ = ui.send(UiEvent::FichierAnnule {
        pair_pseudo: pair,
        nom,
    }).await;

    Ok(())
}

// ════════════════════════════════════════════════════════════
// Benchmark / Test de vitesse
// ════════════════════════════════════════════════════════════

#[tauri::command]
pub async fn lancer_benchmark(state: State<'_, EtatApp>) -> Result<serde_json::Value, String> {
    let dossier = state.config.dossier_transferts.clone();
    let cap = transfert_core::capacites::Capacites::benchmark(&dossier);
    Ok(serde_json::json!({
        "lecture_mbs": cap.debit_lecture_mbs,
        "ecriture_mbs": cap.debit_ecriture_mbs,
    }))
}

// ════════════════════════════════════════════════════════════
// Benchmark en Rafale (pour le cadran interactif)
// ════════════════════════════════════════════════════════════

#[tauri::command]
pub async fn lancer_benchmark_rafale(taille_mo: u64, state: State<'_, EtatApp>) -> Result<f64, String> {
    let dossier = state.config.dossier_transferts.clone();
    let path = dossier.join(".fastshare_bench_rafale.tmp");
    let taille_octets = (taille_mo * 1024 * 1024) as usize;
    let buf = vec![0u8; taille_octets];
    
    let start = std::time::Instant::now();
    let mut f = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    use std::io::Write;
    f.write_all(&buf).map_err(|e| e.to_string())?;
    f.sync_all().map_err(|e| e.to_string())?;
    
    let elapsed = start.elapsed().as_secs_f64();
    let speed = if elapsed > 0.0 { (taille_mo as f64) / elapsed } else { 0.0 };
    
    // On nettoie le fichier pour ne pas saturer le disque
    let _ = std::fs::remove_file(&path);
    Ok(speed)
}

// ════════════════════════════════════════════════════════════
// Settings
// ════════════════════════════════════════════════════════════

#[tauri::command]
pub async fn settings_load() -> Result<Config, String> {
    Ok(config::charger())
}

#[tauri::command]
pub async fn settings_save(config: Config) -> Result<(), String> {
    config::sauvegarder(&config)
}

#[tauri::command]
pub async fn settings_reset() -> Result<(), String> {
    config::reinitialiser()
}


// ════════════════════════════════════════════════════════════
// Link d'appareil (validation par clic)
// ════════════════════════════════════════════════════════════

#[tauri::command(rename_all = "snake_case")]
pub async fn link_demander(
    discovery_id: String,
    state: State<'_, EtatApp>,
) -> Result<(), String> {
    // TODO phase 2 :
    // 1. Ouvrir un canal TLS vers l'appareil cible
    // 2. Envoyer Message::LinkDemande { discovery_id_source, pseudo }
    // 3. Émettre UiEvent::LinkEnAttente
    // 4. Attendre LinkAccepte avec la clé chiffrée
    // 5. Déchiffrer + stocker dans le keyring
    // 6. Émettre UiEvent::LinkReussi

    let _ = (discovery_id, state);
    Err("Link d'appareil — implémentation en cours".into())
}

#[tauri::command]
pub async fn link_accepter(state: State<'_, EtatApp>) -> Result<(), String> {
    // TODO phase 2 :
    // 1. Récupérer la demande en attente (canal partagé dans EtatApp)
    // 2. Chiffrer la clé privée avec la clé de session TLS
    // 3. Envoyer Message::LinkAccepte { fichier_chiffre }
    // 4. Fermer le canal

    let _ = state;
    Err("Link d'appareil — implémentation en cours".into())
}

#[tauri::command]
pub async fn link_refuser(state: State<'_, EtatApp>) -> Result<(), String> {
    // TODO phase 2 : envoyer Message::LinkRefuse
    let _ = state;
    Ok(())
}


// ════════════════════════════════════════════════════════════
// Validation manuelle des connexions entrantes
// ════════════════════════════════════════════════════════════

#[tauri::command(rename_all = "snake_case")]
pub async fn connection_accepter(conn_id: String, state: State<'_, EtatApp>) -> Result<(), String> {
    let mut g = state.connection_pending.write().await;
    if let Some(pending) = g.remove(&conn_id) {
        let _ = pending.decision_tx.send(true);
        Ok(())
    } else {
        Err("Demande introuvable".into())
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn connection_refuser(conn_id: String, state: State<'_, EtatApp>) -> Result<(), String> {
    let mut g = state.connection_pending.write().await;
    if let Some(pending) = g.remove(&conn_id) {
        let _ = pending.decision_tx.send(false);
        Ok(())
    } else {
        Err("Demande introuvable".into())
    }
}


#[tauri::command(rename_all = "snake_case")]
pub async fn session_demander_perm(
    pair_id: Option<String>,
    intent: String,
    state: State<'_, EtatApp>,
) -> Result<(), String> {
    let (compte, appareil) = {
        let c = state.compte.read().await.clone().ok_or("Aucun compte")?;
        let a = state.appareil.read().await.clone().ok_or("Pas d'appareil")?;
        (c, a)
    };

    let (discovery_id, pair_pseudo) = {
        let s = state.resoudre_session(pair_id.as_deref()).await.ok_or("Aucune session active")?;
        (s.pair_discovery_id, s.pair_pseudo.clone())
    };

    let addr = {
        let pairs = state.pairs.read().await;
        pairs
            .iter()
            .find(|p| p.discovery_id == discovery_id)
            .map(|p| p.adresse)
            .ok_or_else(|| "Adresse du pair introuvable".to_string())?
    };

    let ui = state.ui_tx.clone();
    tauri::async_runtime::spawn(async move {
        let _ = client::demander_permission(addr, &compte, &appareil, pair_pseudo, intent, ui).await;
    });

    Ok(())
}
