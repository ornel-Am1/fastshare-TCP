//! Acteur de session TLS.
//!
//! Un `SessionActor` possède la socket TLS et boucle jusqu'à `Fermer` ou
//! EOF. Il est le **seul** propriétaire des ressources réseau. Le reste
//! du monde (UI, CLI, Tauri) ne parle à l'acteur que via `SessionHandle`
//! (qui ne contient qu'un `mpsc::Sender<SessionCommand>`).
//!
//! Cela résout le problème des `tokio::spawn` détachés qui tuent la
//! session : l'acteur ne retourne **jamais** tant que la session est
//! ouverte. Le `SessionHandle` peut être cloné/droppé, la socket reste
//! vivante.
//!
//! ## Sens des transferts (V4)
//!
//! - `FichierDemande { sens: Envoi }` **entrant** = le pair veut nous
//!   envoyer un fichier → on appelle `recevoir_fichier_raw`.
//! - `FichierDemande { sens: Reception }` **entrant** = le pair nous
//!   demande un fichier (`get`) → on appelle `servir_get`.
//! - Côté émission, `envoyer_fichier_raw_v2` envoie `sens: Envoi` ;
//!   côté `get`, `GetFichier` envoie `sens: Reception`.
//!
//! ## Persistance
//!
//! - `state.db` (par compte) : sessions actives, transferts actifs,
//!   journal de reprise.
//! - `pairs/<hex8>.db` (par paire) : historique des transferts,
//!   permissions accordées. Mis à jour en fin de transfert et sur
//!   `PermUpdate` reçu.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot, Mutex};
use tokio_util::sync::CancellationToken;

use crate::etat::{Etat, SessionRow, TransfertRow};
use crate::fichiers;
use crate::ids::{AccountId, DeviceId, EtatTransfert, Sens, SessionId, TransferId};
use crate::offres::Offres;
use crate::pairs::PairsStore;
use crate::protocole::{self, Message};
use crate::serveur::{PauseState, TransfertConfig, UiEvent};

// ════════════════════════════════════════════════════════════
// Rôle de l'acteur
// ════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Session initiée par nous (on a envoyé le `Hello`).
    Client,
    /// Session acceptée (on a reçu le `Hello`).
    Serveur,
}

// ════════════════════════════════════════════════════════════
// Commandes acceptées par l'acteur
// ════════════════════════════════════════════════════════════

pub enum SessionCommand {
    EnvoyerTexte {
        contenu: String,
        id: String,
    },
    EnvoyerFichier {
        path: PathBuf,
        nom: String,
        transfer_id: TransferId,
        offset: u64,
        reply_tx: oneshot::Sender<Result<(), String>>,
    },
    Annuler {
        transfer_id: TransferId,
    },
    Pause {
        transfer_id: TransferId,
    },
    Reprendre {
        transfer_id: TransferId,
    },
    SupprimerTexte { id: String },
    PermUpdate { je_donne: Offres },
    LsDemande { chemin: String },
    GetFichier {
        transfer_id: TransferId,
        nom: String,
        chemin_distant: String,
    },
    GetDossier { chemin: String },
    FsOp { op: String, chemin: String, arg: String },
    Fermer,
}

// ════════════════════════════════════════════════════════════
// Handle exposé au monde extérieur
// ════════════════════════════════════════════════════════════

#[derive(Clone)]
pub struct SessionHandle {
    pub session_id: SessionId,
    pub pair_account_id: AccountId,
    pub pair_device_id: DeviceId,
    pub pair_pseudo: String,
    pub pair_device_type: String,
    cmd_tx: mpsc::Sender<SessionCommand>,
    // ⚡ Accès direct aux maps pour pause/annuler (non-bloquant)
    pub pause_states: Arc<Mutex<HashMap<TransferId, Arc<crate::serveur::PauseState>>>>,
    pub annulations: Arc<Mutex<HashMap<TransferId, tokio_util::sync::CancellationToken>>>,
}

impl SessionHandle {
    /// Expose le canal brut pour les commandes qui n'ont pas encore de
    /// méthode dédiée (ex. pause/reprendre/annuler dans Tauri).
    pub fn raw_cmd_tx(&self) -> mpsc::Sender<SessionCommand> {
        self.cmd_tx.clone()
    }

    pub async fn envoyer_texte(&self, contenu: String, id: String) -> Result<(), String> {
        self.cmd_tx
            .send(SessionCommand::EnvoyerTexte { contenu, id })
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn envoyer_fichier(
        &self,
        path: PathBuf,
        nom: String,
        transfer_id: TransferId,
        offset: u64,
    ) -> Result<(), String> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.cmd_tx
            .send(SessionCommand::EnvoyerFichier {
                path,
                nom,
                transfer_id,
                offset,
                reply_tx,
            })
            .await
            .map_err(|e| e.to_string())?;
        reply_rx.await.map_err(|e| e.to_string())?
    }

    pub async fn annuler(&self, transfer_id: TransferId) -> Result<(), String> {
        let map = self.annulations.lock().await;
        if let Some(token) = map.get(&transfer_id) {
            token.cancel();
            crate::debug!();
            Ok(())
        } else {
            Err(format!("transfert {:?} introuvable", transfer_id))
        }
    }

    pub async fn pause(&self, transfer_id: TransferId) -> Result<(), String> {
        // ⚡ Action directe : pas besoin de passer par select!
        let map = self.pause_states.lock().await;
        if let Some(p) = map.get(&transfer_id) {
            p.pause();
            crate::debug!();
            Ok(())
        } else {
            crate::debug!();
            Err(format!("transfert {:?} introuvable", transfer_id))
        }
    }

    pub async fn reprendre(&self, transfer_id: TransferId) -> Result<(), String> {
        let map = self.pause_states.lock().await;
        if let Some(p) = map.get(&transfer_id) {
            p.resume();
            crate::debug!();
            Ok(())
        } else {
            Err(format!("transfert {:?} introuvable", transfer_id))
        }
    }

    pub async fn supprimer_texte(&self, id: String) -> Result<(), String> {
        self.cmd_tx
            .send(SessionCommand::SupprimerTexte { id })
            .await
            .map_err(|e| e.to_string())
    }
    pub async fn envoyer_perm_update(&self, je_donne: Offres) -> Result<(), String> {
        self.cmd_tx
            .send(SessionCommand::PermUpdate { je_donne })
            .await
            .map_err(|e| e.to_string())
    }
    pub async fn ls_distant(&self, chemin: String) -> Result<(), String> {
        self.cmd_tx
            .send(SessionCommand::LsDemande { chemin })
            .await
            .map_err(|e| e.to_string())
    }
    pub async fn get_fichier(
        &self,
        transfer_id: TransferId,
        nom: String,
        chemin_distant: String,
    ) -> Result<(), String> {
        self.cmd_tx
            .send(SessionCommand::GetFichier {
                transfer_id,
                nom,
                chemin_distant,
            })
            .await
            .map_err(|e| e.to_string())
    }
    pub async fn get_dossier(&self, chemin: String) -> Result<(), String> {
        self.cmd_tx
            .send(SessionCommand::GetDossier { chemin })
            .await
            .map_err(|e| e.to_string())
    }
    pub async fn fs_op(&self, op: String, chemin: String, arg: String) -> Result<(), String> {
        self.cmd_tx
            .send(SessionCommand::FsOp { op, chemin, arg })
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn fermer(&self) -> Result<(), String> {
        self.cmd_tx
            .send(SessionCommand::Fermer)
            .await
            .map_err(|e| e.to_string())
    }
}

// ════════════════════════════════════════════════════════════
// Spawn de l'acteur
// ════════════════════════════════════════════════════════════

pub struct SessionInfo {
    pub session_id: SessionId,
    pub pair_account_id: AccountId,
    pub pair_device_id: DeviceId,
    pub pair_pseudo: String,
    pub pair_device_type: String,
    pub je_donne: Offres,
    pub il_donne: Offres,
}

/// Crée et lance l'acteur de session. Retourne un `SessionHandle` qui peut
/// être cloné/droppé sans tuer la session. L'acteur boucle jusqu'à
/// `Fermer` ou EOF, puis ferme proprement (envoie `Bye`, met à jour la
/// BD, émet `UiEvent::SessionFermee`).
pub async fn spawn<R, W>(
    reader: R,
    writer: W,
    info: SessionInfo,
    role: Role,
    etat: Arc<Etat>,
    config: TransfertConfig,
    pairs: Arc<PairsStore>,
    ui_tx: mpsc::Sender<UiEvent>,
    // ⚡ Optionnel : pour nettoyer manager.sessions à la fermeture
    sessions: Option<Arc<tokio::sync::RwLock<HashMap<DeviceId, SessionHandle>>>>,
) -> Result<SessionHandle, String>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    // 1. Insérer la session en BD (state.db)
    let session_row = SessionRow {
        session_id: info.session_id,
        account_id: info.pair_account_id,
        device_id: info.pair_device_id,
        pseudo: info.pair_pseudo.clone(),
        device_type: info.pair_device_type.clone(),
        je_donne_nas: info.je_donne.nas,
        je_donne_trf: info.je_donne.transfert,
        il_donne_nas: info.il_donne.nas,
        il_donne_trf: info.il_donne.transfert,
        ouverte_le: maintenant_epoch(),
        cwd_distant: "/".to_string(),
        adresse: String::new(),
    };
    etat.inserer_session(&session_row)
        .await
        .map_err(|e| format!("insert session : {e}"))?;

    // 2. Créer le canal de commandes
    let (cmd_tx, cmd_rx) = mpsc::channel::<SessionCommand>(64);

    // ⚡ Maps partagées (créées ICI pour être passées au handle ET à l'acteur)
    let annulations: Arc<Mutex<HashMap<TransferId, tokio_util::sync::CancellationToken>>> =
        Arc::new(Mutex::new(HashMap::new()));
    let pause_states: Arc<Mutex<HashMap<TransferId, Arc<crate::serveur::PauseState>>>> =
        Arc::new(Mutex::new(HashMap::new()));

    // 3. Créer le handle
    let handle = SessionHandle {
        session_id: info.session_id,
        pair_account_id: info.pair_account_id,
        pair_device_id: info.pair_device_id,
        pair_pseudo: info.pair_pseudo.clone(),
        pair_device_type: info.pair_device_type.clone(),
        cmd_tx: cmd_tx.clone(),
        pause_states: pause_states.clone(),
        annulations: annulations.clone(),
    };

    // 4. Émettre SessionOuverte
    let _ = ui_tx
        .send(UiEvent::SessionOuverte {
            pair_pseudo: info.pair_pseudo.clone(),
            pair_account_id: info.pair_account_id,
            pair_device_id: info.pair_device_id,
            pair_device_type: info.pair_device_type.clone(),
            je_donne: info.je_donne,
            il_donne: info.il_donne,
        })
        .await;

    // 5. Spawn de l'acteur (boucle infinie)
    let session_id = info.session_id;
    let pair_account_id = info.pair_account_id;
    let pair_pseudo = info.pair_pseudo.clone();
    let pair_pseudo_for_acteur = info.pair_pseudo.clone();
    let etat_clone = etat.clone();
    let config_clone = config.clone();
    let pairs_clone = pairs.clone();
    let ui_clone = ui_tx.clone();
    let ui_for_cleanup = ui_tx.clone();
    // ⚡ Cloner les maps pour les passer à l'acteur
    let annulations_for_acteur = annulations.clone();
    let pause_states_for_acteur = pause_states.clone();

    let pair_device_id = info.pair_device_id;

    crate::runtime_session::spawn(async move {
        // ⚡ Capturer la raison de la fermeture
        let resultat = acteur(
            reader,
            writer,
            session_id,
            pair_account_id,
            pair_pseudo_for_acteur,
            role,
            etat_clone,
            config_clone,
            pairs_clone,
            ui_clone,
            cmd_rx,
            annulations_for_acteur,
            pause_states_for_acteur,
        )
        .await;

        // 6. Nettoyage final
        let _ = etat.retirer_session(&session_id).await;

        // ⚡ Nettoyer manager.sessions (évite les sessions zombies)
        if let Some(sessions) = sessions {
            let mut g = sessions.write().await;
            if let Some(handle) = g.remove(&pair_device_id) {
                crate::debug!();
                drop(handle);
            }
        }

        // ⚡ Raison réelle de la fermeture
        let raison = match resultat {
            Ok(()) => "fermeture volontaire".to_string(),
            Err(e) if e.contains("Bye") => "Bye reçu".to_string(),
            Err(e) => format!("perte de connexion : {e}"),
        };

        let _ = ui_for_cleanup
            .send(UiEvent::SessionFermee {
                pair_pseudo,
                pair_device_id,
                raison,
            })
            .await;
    });

    Ok(handle)
}

// ════════════════════════════════════════════════════════════
// L'acteur (boucle principale)
// ════════════════════════════════════════════════════════════

#[allow(clippy::too_many_arguments)]
async fn acteur<R, W>(
    mut reader: R,
    mut writer: W,
    session_id: SessionId,
    pair_account_id: AccountId,
    pair_pseudo: String,
    role: Role,
    etat: Arc<Etat>,
    config: TransfertConfig,
    pairs: Arc<PairsStore>,
    ui: mpsc::Sender<UiEvent>,
    mut cmd_rx: mpsc::Receiver<SessionCommand>,
    annulations: Arc<Mutex<HashMap<TransferId, tokio_util::sync::CancellationToken>>>,
    pause_states: Arc<Mutex<HashMap<TransferId, Arc<PauseState>>>>,
) -> Result<(), String>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    // ⚡ Ping/Pong : détection de timeout
    let mut ping_seq: u32 = 0;
    let mut last_pong = std::time::Instant::now();
    let mut ping_interval = tokio::time::interval(std::time::Duration::from_secs(10));
    const PING_TIMEOUT_SECS: u64 = 30;

    loop {
        tokio::select! {
            // ⚡ Ping toutes les 10s (détection timeout)
            _ = ping_interval.tick() => {
                if last_pong.elapsed() > std::time::Duration::from_secs(PING_TIMEOUT_SECS) {
                    return Err(format!("timeout : pair ne répond pas depuis {}s", PING_TIMEOUT_SECS));
                }
                ping_seq += 1;
                let msg = Message::Ping { seq: ping_seq };
                if protocole::envoyer(&mut writer, &msg).await.is_err() {
                    return Err("envoi ping échoué".into());
                }
            }

            // ─── Commandes de l'UI ───
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(SessionCommand::EnvoyerTexte { contenu, id }) => {
                        let msg = Message::Texte { contenu, id };
                        if protocole::envoyer(&mut writer, &msg).await.is_err() {
                            return Err("envoi échoué".into());
                        }
                    }
                    Some(SessionCommand::EnvoyerFichier { path, nom, transfer_id, offset, reply_tx }) => {
                        // ⚡ Insérer le transfert en BD pour pause/annuler
                        let taille = tokio::fs::metadata(&path).await.map(|m| m.len()).unwrap_or(0);
                        let token = tokio_util::sync::CancellationToken::new();
                        let pause = Arc::new(PauseState::new());
                        {
                            annulations.lock().await.insert(transfer_id, token.clone());
                            pause_states.lock().await.insert(transfer_id, pause.clone());
                        }
                        let _ = etat.inserer_transfert(&crate::etat::TransfertRow {
                            transfer_id,
                            session_id,
                            nom: nom.clone(),
                            sens: Sens::Envoi,
                            taille,
                            offset_courant: offset,
                            hash_attendu: String::new(),
                            destination: path.to_string_lossy().to_string(),
                            etat: EtatTransfert::EnCours,
                            debut_epoch: maintenant_epoch(),
                        }).await;

                        let res = fichiers::envoyer_fichier_raw(
                            &path, &nom, transfer_id, offset,
                            config.capacites.chunk_size,
                            &mut writer, &mut reader, &ui, &pair_pseudo,
                            token, pause,
                        ).await;

                        // Nettoyage
                        {
                            annulations.lock().await.remove(&transfer_id);
                            pause_states.lock().await.remove(&transfer_id);
                        }
                        let _ = etat.retirer_transfert(&transfer_id).await;

                        if res.is_ok() {
                            let _ = pairs.enregistrer_transfert(
                                &pair_account_id,
                                transfer_id,
                                &nom,
                                Sens::Envoi,
                                taille,
                                "",
                                EtatTransfert::Termine,
                            ).await;
                        }
                        let _ = reply_tx.send(res);
                    }
                    Some(SessionCommand::Annuler { transfer_id }) => {
                        crate::debug!();
                        {
                            let map = annulations.lock().await;
                            crate::debug!();
                            if let Some(token) = map.get(&transfer_id) {
                                crate::debug!();
                                token.cancel();
                            } else {
                                crate::debug!();
                            }
                        }
                        let _ = etat.maj_transfert_etat(&transfer_id, EtatTransfert::Annule).await;
                        let _ = ui.send(UiEvent::FichierAnnule {
                            pair_pseudo: pair_pseudo.clone(),
                            nom: transfer_id.hex_court(),
                        }).await;
                    }
                    Some(SessionCommand::Pause { transfer_id }) => {
                        crate::debug!();
                        let map = pause_states.lock().await;
                        crate::debug!();
                        if let Some(p) = map.get(&transfer_id) {
                            crate::debug!();
                            p.pause();
                        } else {
                            crate::debug!();
                            crate::debug!();
                        }
                        drop(map);
                        let _ = etat.maj_transfert_etat(&transfer_id, EtatTransfert::EnPause).await;
                        let _ = ui.send(UiEvent::FichierEnPause {
                            pair_pseudo: pair_pseudo.clone(),
                            nom: transfer_id.hex_court(),
                        }).await;
                    }
                    Some(SessionCommand::Reprendre { transfer_id }) => {
                        let map = pause_states.lock().await;
                        if let Some(p) = map.get(&transfer_id) {
                            p.resume();
                        }
                        drop(map);
                        let _ = etat.maj_transfert_etat(&transfer_id, EtatTransfert::EnCours).await;
                        let _ = ui.send(UiEvent::FichierRepris {
                            pair_pseudo: pair_pseudo.clone(),
                            nom: transfer_id.hex_court(),
                        }).await;
                    }
                    Some(SessionCommand::SupprimerTexte { id }) => {
                        let msg = Message::SupprimerTexte { id };
                        if protocole::envoyer(&mut writer, &msg).await.is_err() {
                            return Err("envoi échoué".into());
                        }
                    }
                    Some(SessionCommand::PermUpdate { je_donne }) => {
                        let msg = Message::PermUpdate { je_donne };
                        if protocole::envoyer(&mut writer, &msg).await.is_err() {
                            return Err("envoi échoué".into());
                        }
                    }
                    Some(SessionCommand::LsDemande { chemin }) => {
                        let msg = Message::LsDemande { chemin };
                        if protocole::envoyer(&mut writer, &msg).await.is_err() {
                            return Err("envoi échoué".into());
                        }
                    }
                    Some(SessionCommand::GetFichier { transfer_id, nom, chemin_distant }) => {
                        let msg = Message::FichierDemande {
                            transfer_id,
                            sens: Sens::Reception,
                            nom,
                            chemin_distant,
                            taille: 0,
                            hash: String::new(),
                            offset: 0,
                        };
                        if protocole::envoyer(&mut writer, &msg).await.is_err() {
                            return Err("envoi échoué".into());
                        }
                    }
                    Some(SessionCommand::GetDossier { chemin }) => {
                        let msg = Message::GetDossierDemande { chemin };
                        if protocole::envoyer(&mut writer, &msg).await.is_err() {
                            return Err("envoi échoué".into());
                        }
                    }
                    Some(SessionCommand::FsOp { op, chemin, arg }) => {
                        let msg = Message::FsOpDemande { op, chemin, arg };
                        if protocole::envoyer(&mut writer, &msg).await.is_err() {
                            return Err("envoi échoué".into());
                        }
                    }
                    Some(SessionCommand::Fermer) | None => {
                        return Ok(());
                    }
                }
            }

            // ─── Messages réseau ───
            res = protocole::recevoir(&mut reader) => {
                match res {
                    Ok(Message::Texte { contenu, id }) => {
                        let _ = ui.send(UiEvent::Texte {
                            pair_pseudo: pair_pseudo.clone(),
                            contenu,
                            id,
                        }).await;
                    }
                    Ok(Message::SupprimerTexte { id }) => {
                        let _ = ui.send(UiEvent::TexteSupprime {
                            pair_pseudo: pair_pseudo.clone(),
                            id,
                        }).await;
                    }
                    Ok(Message::PermUpdate { je_donne: new_il }) => {
                        let row = etat.session(&session_id).await.ok().flatten();
                        let je_nas = row.as_ref().map(|r| r.je_donne_nas).unwrap_or(false);
                        let je_trf = row.as_ref().map(|r| r.je_donne_trf).unwrap_or(false);
                        let _ = etat.maj_session_offres(
                            &session_id, je_nas, je_trf, new_il.nas, new_il.transfert
                        ).await;
                        let _ = pairs.modifier_perms(
                            &pair_account_id,
                            Some(new_il.nas),
                            Some(new_il.transfert),
                        ).await;
                        let _ = ui.send(UiEvent::PermUpdate {
                            pair_pseudo: pair_pseudo.clone(),
                            il_donne: new_il,
                        }).await;
                    }
                    Ok(Message::FichierDemande { transfer_id, sens, nom, chemin_distant, taille, hash, offset }) => {
                        let exposure = config.nas_exposure.read().await.clone();
                        match sens {
                            Sens::Envoi => {
                                // réception d'un fichier envoyé par le pair: autorisée si transfert accepté (contrôle existant côté commande)

                                if fichiers::assainir_relatif(&nom).is_err() {
                                    let _ = protocole::envoyer(
                                        &mut writer,
                                        &Message::FichierFin {
                                            transfer_id,
                                            ok: false,
                                            message: "chemin invalide".into(),
                                        },
                                    ).await;
                                    continue;
                                }
                                let destination = fichiers::unique_dest(&config.dossier_transferts, &nom);
                                let token = CancellationToken::new();
                                let pause = Arc::new(PauseState::new());
                                {
                                    annulations.lock().await.insert(transfer_id, token.clone());
                                    pause_states.lock().await.insert(transfer_id, pause.clone());
                                }
                                let _ = etat.inserer_transfert(&TransfertRow {
                                    transfer_id,
                                    session_id,
                                    nom: nom.clone(),
                                    sens: Sens::Reception,
                                    taille,
                                    offset_courant: offset,
                                    hash_attendu: hash.clone(),
                                    destination: destination.to_string_lossy().to_string(),
                                    etat: EtatTransfert::EnCours,
                                    debut_epoch: maintenant_epoch(),
                                }).await;

                                let res = fichiers::recevoir_fichier_raw(
                                    &mut reader, &mut writer,
                                    &nom, transfer_id, taille, &hash, offset,
                                    config.capacites.chunk_size,
                                    &destination,
                                    &ui, &pair_pseudo,
                                    token, pause,
                                ).await;
                                {
                                    annulations.lock().await.remove(&transfer_id);
                                    pause_states.lock().await.remove(&transfer_id);
                                }
                                let _ = etat.retirer_transfert(&transfer_id).await;
                                match res {
                                    Ok((_, hash_hex)) => {
                                        let _ = pairs.enregistrer_transfert(
                                            &pair_account_id,
                                            transfer_id,
                                            &nom,
                                            Sens::Reception,
                                            taille,
                                            &hash_hex,
                                            EtatTransfert::Termine,
                                        ).await;
                                    }
                                    Err(e) => {
                                        let _ = pairs.enregistrer_transfert(
                                            &pair_account_id,
                                            transfer_id,
                                            &nom,
                                            Sens::Reception,
                                            taille,
                                            "",
                                            EtatTransfert::Annule,
                                        ).await;
                                        let _ = ui.send(UiEvent::ErreurFichier { message: e }).await;
                                    }
                                }
                            }
                            Sens::Reception => {
                                let je_donne = lire_je_donne(&etat, &session_id).await;
                                let virt_norm = crate::nas::normaliser(&chemin_distant);
                                if !je_donne.nas || exposure.is_hidden() || !exposure.chemin_autorise(&virt_norm) {
                                    let _ = protocole::envoyer(
                                        &mut writer,
                                        &Message::FichierFin {
                                            transfer_id,
                                            ok: false,
                                            message: "NAS non accordé".into(),
                                        },
                                    ).await;
                                    continue;
                                }
                                let res = servir_get(
                                    &mut reader,
                                    &mut writer,
                                    &config.racine_nas,
                                    "/",
                                    &chemin_distant,
                                    &nom,
                                    transfer_id,
                                    config.capacites.chunk_size,
                                    &ui,
                                    &pair_pseudo,
                                ).await;
                                match res {
                                    Ok((taille_envoyee, hash_hex)) => {
                                        let _ = pairs.enregistrer_transfert(
                                            &pair_account_id,
                                            transfer_id,
                                            &nom,
                                            Sens::Envoi,
                                            taille_envoyee,
                                            &hash_hex,
                                            EtatTransfert::Termine,
                                        ).await;
                                    }
                                    Err(e) => {
                                        let _ = pairs.enregistrer_transfert(
                                            &pair_account_id,
                                            transfer_id,
                                            &nom,
                                            Sens::Envoi,
                                            0,
                                            "",
                                            EtatTransfert::Annule,
                                        ).await;
                                        let _ = protocole::envoyer(
                                            &mut writer,
                                            &Message::Erreur { message: e },
                                        ).await;
                                    }
                                }
                            }
                        }
                    }
                    Ok(Message::AnnulerFichier { transfer_id }) => {
                        {
                            let map = annulations.lock().await;
                            if let Some(token) = map.get(&transfer_id) {
                                token.cancel();
                            }
                        }
                        let _ = etat.maj_transfert_etat(&transfer_id, EtatTransfert::Annule).await;
                        let _ = ui.send(UiEvent::FichierAnnule {
                            pair_pseudo: pair_pseudo.clone(),
                            nom: transfer_id.hex_court(),
                        }).await;
                    }
                    Ok(Message::PauseFichier { transfer_id }) => {
                        let map = pause_states.lock().await;
                        if let Some(p) = map.get(&transfer_id) {
                            p.pause();
                        }
                        drop(map);
                        let _ = etat.maj_transfert_etat(&transfer_id, EtatTransfert::EnPause).await;
                        let _ = ui.send(UiEvent::FichierEnPause {
                            pair_pseudo: pair_pseudo.clone(),
                            nom: transfer_id.hex_court(),
                        }).await;
                    }
                    Ok(Message::ReprendreFichier { transfer_id }) => {
                        let map = pause_states.lock().await;
                        if let Some(p) = map.get(&transfer_id) {
                            p.resume();
                        }
                        drop(map);
                        let _ = etat.maj_transfert_etat(&transfer_id, EtatTransfert::EnCours).await;
                        let _ = ui.send(UiEvent::FichierRepris {
                            pair_pseudo: pair_pseudo.clone(),
                            nom: transfer_id.hex_court(),
                        }).await;
                    }
                    Ok(Message::LsDemande { chemin }) => {
                        let je_donne = lire_je_donne(&etat, &session_id).await;
                        let exposure = config.nas_exposure.read().await.clone();
                        let reponse = if !je_donne.nas || exposure.is_hidden() {
                            // masqué / non accordé : ne rien renvoyer
                            Message::LsReponse {
                                entrees: vec![],
                                erreur: if exposure.is_hidden() { None } else { Some("NAS non accordé".into()) },
                                chemin: chemin.clone(),
                            }
                        } else {
                            let cwd = lire_cwd(&etat, &session_id).await;
                            // normaliser le chemin demandé (virtuel) pour le contrôle d'exposition
                            let virt = if chemin.is_empty() { cwd.clone() } else if chemin.starts_with('/') { chemin.clone() } else {
                                let base = if cwd.is_empty() { "/".to_string() } else { cwd.clone() };
                                format!("{}/{}", base.trim_end_matches('/'), chemin)
                            };
                            let virt_norm = crate::nas::normaliser(&virt);
                            if !exposure.chemin_autorise(&virt_norm) {
                                Message::LsReponse {
                                    entrees: vec![],
                                    erreur: Some("Accès refusé".into()),
                                    chemin: "".into(),
                                }
                            } else {
                                match fichiers::resoudre(&config.racine_nas, &cwd, &chemin) {
                                    Ok(p) => match fichiers::lister(&p) {
                                        Ok(entries) => {
                                            // Filtrer: ne renvoyer que les entrées exposées
                                            let base = if virt_norm == "/" { String::new() } else { virt_norm.clone() };
                                            let filtered = entries.into_iter().filter(|e| {
                                                let child = if base.is_empty() { format!("/{}", e.nom) } else { format!("{}/{}", base, e.nom) };
                                                exposure.entree_visible(&child)
                                            }).collect();
                                            Message::LsReponse {
                                                entrees: filtered,
                                                erreur: None,
                                                chemin: chemin.clone(),
                                            }
                                        }
                                        Err(e) => Message::LsReponse {
                                            entrees: vec![],
                                            erreur: Some(e),
                                            chemin: "".into(),
                                        },
                                    },
                                    Err(e) => Message::LsReponse {
                                        entrees: vec![],
                                        erreur: Some(e),
                                        chemin: "".into(),
                                    },
                                }
                            }
                        };
                        let _ = protocole::envoyer(&mut writer, &reponse).await;
                    }
                    Ok(Message::LsReponse { entrees, erreur, chemin }) => {
                        // ⚡ Client reçoit la réponse du serveur
                        if let Some(e) = erreur {
                            let _ = ui.send(UiEvent::ErreurFichier { message: e }).await;
                        } else {
                            let _ = ui.send(UiEvent::ListeRecue {
                                pair_pseudo: pair_pseudo.clone(),
                                entrees,
                                chemin,
                            }).await;
                        }
                    }
                    Ok(Message::GetDossierDemande { chemin }) => {
                        let je_donne = lire_je_donne(&etat, &session_id).await;
                        let exposure = config.nas_exposure.read().await.clone();
                        let virt_norm = crate::nas::normaliser(&chemin);
                        if !je_donne.nas || exposure.is_hidden() || !exposure.chemin_autorise(&virt_norm) {
                            let _ = protocole::envoyer(
                                &mut writer,
                                &Message::Erreur { message: "NAS non accordé".into() },
                            ).await;
                            continue;
                        }
                        let res = servir_get_dossier(
                            &config.racine_nas,
                            "/",
                            &chemin,
                            config.capacites.chunk_size,
                            &mut writer,
                            &ui,
                            &pair_pseudo,
                            Some(&exposure),
                        ).await;
                        if let Err(e) = res {
                            let _ = protocole::envoyer(
                                &mut writer,
                                &Message::Erreur { message: e },
                            ).await;
                        }
                    }
                    Ok(Message::FsOpDemande { op, chemin, arg }) => {
                        let je_donne = lire_je_donne(&etat, &session_id).await;
                        let exposure = config.nas_exposure.read().await.clone();
                        let virt_norm = crate::nas::normaliser(&chemin);
                        let arg_norm = if arg.is_empty() { String::new() } else { crate::nas::normaliser(&arg) };
                        let op_ok = match op.as_str() {
                            "mkdir" | "touch" | "rm" | "rmdir" | "mv" => exposure.chemin_autorise(&virt_norm) && (arg_norm.is_empty() || exposure.chemin_autorise(&arg_norm) || op == "mv" || op == "mkdir" || op == "touch"),
                            _ => exposure.chemin_autorise(&virt_norm),
                        };
                        let (ok, message, sortie) = if !je_donne.nas || exposure.is_hidden() || !op_ok {
                            (false, "NAS non accordé".into(), None)
                        } else {
                            let cwd = lire_cwd(&etat, &session_id).await;
                            fichiers::executer_op(&config.racine_nas, &cwd, &op, &chemin, &arg).await
                        };
                        let _ = protocole::envoyer(
                            &mut writer,
                            &Message::FsOpReponse { ok, message, sortie },
                        ).await;
                    }
                    Ok(Message::Pong { .. }) => {
                        // ⚡ Pong reçu → reset le timer
                        last_pong = std::time::Instant::now();
                    }
                    Ok(Message::Ping { seq }) => {
                        // ⚡ Ping reçu → répondre Pong
                        let _ = protocole::envoyer(&mut writer, &Message::Pong { seq }).await;
                    }
                    Ok(Message::Bye) => {
                        return Err("Bye reçu".into());
                    }
                    Ok(other) => {
                        eprintln!("[{:?}] message inattendu : {:?}", role, other);
                    }
                    Err(e) => {
                        return Err(format!("erreur réseau : {e}"));
                    }
                }
            }
        }
    }

    // ⚡ Note : on n'atteint jamais ce point car tous les chemins
    // font un `return Ok(())` ou `return Err(...)`. Le compilateur
    // le signale, mais c'est volontaire (tous les break ont été
    // remplacés par des return explicites).
    #[allow(unreachable_code)]
    {
        let _ = protocole::envoyer(&mut writer, &Message::Bye).await;
        let _ = writer.flush().await;
        let _ = writer.shutdown().await;
    }

    Ok(())
}

// ════════════════════════════════════════════════════════════
// Helpers de lecture de session
// ════════════════════════════════════════════════════════════

async fn lire_je_donne(etat: &Etat, session_id: &SessionId) -> Offres {
    if let Ok(Some(row)) = etat.session(session_id).await {
        return Offres {
            nas: row.je_donne_nas,
            transfert: row.je_donne_trf,
        };
    }
    Offres::default()
}

async fn lire_cwd(etat: &Etat, session_id: &SessionId) -> String {
    if let Ok(Some(row)) = etat.session(session_id).await {
        return row.cwd_distant;
    }
    "/".to_string()
}

// ════════════════════════════════════════════════════════════
// Servir un fichier (écrit directement sur writer, lit reader)
// ════════════════════════════════════════════════════════════

/// Sert un fichier demandé par le pair (`get`). Écrit `FichierDemande`
/// (émetteur = nous, `sens: Envoi`), attend `FichierOK`, puis les chunks
/// bruts, puis `FichierFin`. Retourne `(taille_envoyee, hash_hex)`.
async fn servir_get<R, W>(
    reader: &mut R,
    writer: &mut W,
    racine: &Path,
    cwd: &str,
    chemin_distant: &str,
    nom: &str,
    transfer_id: TransferId,
    chunk_size: usize,
    ui: &mpsc::Sender<UiEvent>,
    pair_pseudo: &str,
) -> Result<(u64, String), String>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let chunk_size = if chunk_size == 0 {
        fichiers::CHUNK_SIZE
    } else {
        chunk_size
    };
    let path = fichiers::resoudre(racine, cwd, chemin_distant)?;
    let meta = tokio::fs::metadata(&path)
        .await
        .map_err(|e| format!("stat : {e}"))?;
    let taille = meta.len();

    // 1. Header (émetteur = nous, sens: Envoi)
    protocole::envoyer(
        writer,
        &Message::FichierDemande {
            transfer_id,
            sens: Sens::Envoi,
            nom: nom.into(),
            chemin_distant: "".into(),
            taille,
            hash: "".into(),
            offset: 0,
        },
    )
    .await
    .map_err(|e| e.to_string())?;

    // 2. Attendre FichierOK
    let offset_accepte = match protocole::recevoir(reader).await {
        Ok(Message::FichierOK {
            transfer_id: tid,
            offset_accepte,
        }) if tid == transfer_id => offset_accepte,
        Ok(other) => return Err(format!("attendu FichierOK, reçu {:?}", other)),
        Err(e) => return Err(format!("attente OK : {e}")),
    };
    if offset_accepte > taille {
        return Err(format!(
            "offset_accepte ({offset_accepte}) > taille ({taille})"
        ));
    }

    // 3. Stream raw
    let mut f = tokio::fs::File::open(&path)
        .await
        .map_err(|e| format!("open : {e}"))?;
    if offset_accepte > 0 {
        use tokio::io::AsyncSeekExt;
        f.seek(std::io::SeekFrom::Start(offset_accepte))
            .await
            .map_err(|e| format!("seek : {e}"))?;
    }
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; chunk_size];
    let mut envoye = offset_accepte;
    let mut dernier_prog = std::time::Instant::now();

    loop {
        let n = f.read(&mut buf).await.map_err(|e| format!("read : {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        envoye += n as u64;
        writer
            .write_all(&buf[..n])
            .await
            .map_err(|e| format!("write : {e}"))?;
        if dernier_prog.elapsed().as_millis() >= 1000 || envoye >= taille {
            let _ = ui.try_send(UiEvent::ProgressionEnvoi {
                pair_pseudo: pair_pseudo.into(),
                nom: nom.into(),
                envoye,
                total: taille,
            });
            dernier_prog = std::time::Instant::now();
        }
    }
    writer.flush().await.map_err(|e| format!("flush : {e}"))?;

    crate::debug!();

    // 4. Attendre FichierFin (le récepteur a vérifié le hash)
    match protocole::recevoir(reader).await {
        Ok(Message::FichierFin {
            transfer_id: tid,
            ok: true,
            ..
        }) if tid == transfer_id => {}
        Ok(Message::FichierFin {
            transfer_id: tid,
            ok: false,
            message,
        }) if tid == transfer_id => {
            return Err(format!("rejet récepteur : {message}"))
        }
        Ok(other) => return Err(format!("attendu FichierFin, reçu {:?}", other)),
        Err(e) => return Err(format!("attente fin : {e}")),
    }

    let hash_hex = hasher.finalize().to_hex().to_string();
    let _ = ui
        .send(UiEvent::FichierEnvoye {
            pair_pseudo: pair_pseudo.into(),
            nom: nom.into(),
        })
        .await;
    Ok((taille, hash_hex))
}

/// Sert un dossier récursivement (get dossier). Écrit directement sur
/// `writer`. Pour chaque fichier, envoie `FichierDemande` + chunks +
/// `FichierFin`.
async fn servir_get_dossier<W>(
    racine: &Path,
    cwd: &str,
    chemin: &str,
    chunk_size: usize,
    writer: &mut W,
    ui: &mpsc::Sender<UiEvent>,
    pair_pseudo: &str,
    exposure: Option<&crate::nas::NasExposure>,
) -> Result<(), String>
where
    W: AsyncWrite + Unpin,
{
    let chunk_size = if chunk_size == 0 {
        fichiers::CHUNK_SIZE
    } else {
        chunk_size
    };
    let base_path = fichiers::resoudre(racine, cwd, chemin)?;
    let fichiers_liste = fichiers::parcourir_recursif(&base_path)?;
    if fichiers_liste.is_empty() {
        let _ = protocole::envoyer(
            writer,
            &Message::Texte {
                contenu: format!("📁 {} est vide", chemin),
                id: uuid::Uuid::new_v4().to_string(),
            },
        )
        .await;
        return Ok(());
    }
    let base_name = Path::new(chemin)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("dossier")
        .to_string();
    let _ = protocole::envoyer(
        writer,
        &Message::Texte {
            contenu: format!(
                "📁 envoi de {} ({} fichier(s))…",
                base_name,
                fichiers_liste.len()
            ),
            id: uuid::Uuid::new_v4().to_string(),
        },
    )
    .await;

    for rel in fichiers_liste.iter() {
        let local = base_path.join(rel);
        let nom_distant = format!("{}/{}", base_name, rel);
        if let Some(exp) = exposure {
            let virt_child = crate::nas::normaliser(&format!("{}/{}", chemin.trim_end_matches('/'), rel));
            if !exp.chemin_autorise(&virt_child) { continue; }
        }
        let data = match tokio::fs::read(&local).await {
            Ok(d) => d,
            Err(_) => continue,
        };
        let hash = fichiers::hash_hex(&data);
        let taille = data.len() as u64;
        let transfer_id = TransferId::random();
        protocole::envoyer(
            writer,
            &Message::FichierDemande {
                transfer_id,
                sens: Sens::Envoi,
                nom: nom_distant.clone(),
                chemin_distant: "".into(),
                taille,
                hash,
                offset: 0,
            },
        )
        .await
        .map_err(|e| e.to_string())?;
        let mut envoye = 0usize;
        let len = data.len();
        for (j, chunk) in data.chunks(chunk_size).enumerate() {
            let dernier = (j + 1) * chunk_size >= len;
            writer
                .write_all(chunk)
                .await
                .map_err(|e| format!("write : {e}"))?;
            envoye += chunk.len();
            let _ = ui.send(UiEvent::ProgressionEnvoi {
                pair_pseudo: pair_pseudo.into(),
                nom: nom_distant.clone(),
                envoye: envoye as u64,
                total: taille,
            }).await;
            let _ = dernier;
        }
        let _ = ui
            .send(UiEvent::FichierEnvoye {
                pair_pseudo: pair_pseudo.into(),
                nom: nom_distant,
            })
            .await;
    }
    Ok(())
}

fn maintenant_epoch() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
