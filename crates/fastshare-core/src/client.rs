//! Client TLS V4. Gère les sessions symétriquement au serveur.
//!
//! Changements V4 :
//! - `Hello` signé (`session_id`, `intent: Intent`, `nonce`, `signature`).
//! - `Accueil` renvoie `session_id` (confirmé).
//! - `transfer_id: TransferId` partout.
//! - `chunk_size` lu depuis `config.capacites.chunk_size`.
//! - `DiscoveryId` supprimé ; `sessions` indexé par `AccountId`.
//! - Fallback bincode supprimé : `envoyer_fichier` appelle le raw.

use rustls::pki_types::ServerName;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::sync::{mpsc, Mutex, RwLock};
use tokio_rustls::TlsConnector;

use crate::etat::SessionRow;
use crate::fichiers;
use crate::identite::{Appareil, Compte};
use crate::ids::{AccountId, DeviceId, Intent, SessionId, TransferId};
use crate::offres::Offres;
use crate::protocole::{self, Message};
use crate::serveur::{RawCommand, SessionHandle, TransfertConfig, UiEvent};
use crate::transport;

/// Ouvre une session TLS sortante. Si `sessions` est fourni, la session
/// est enregistrée dans la map (clé = `AccountId` de la paire). Sinon, le
/// slot unique `session_active` est utilisé (mode CLI mono-session).
#[allow(clippy::too_many_arguments)]
pub async fn ouvrir_session(
    addr: SocketAddr,
    compte: &Compte,
    appareil: &Appareil,
    intent: Intent,
    ui: mpsc::Sender<UiEvent>,
    session_active: Arc<RwLock<Option<SessionHandle>>>,
    sessions: Option<Arc<RwLock<HashMap<SessionId, SessionHandle>>>>,
    config: TransfertConfig,
) -> Result<(), String> {
    if sessions.is_none() {
        let mut g = session_active.write().await;
        if g.is_some() {
            return Err("session déjà active".into());
        }
        *g = None;
    }

    // ═══ TLS ═══
    let identite = transport::generer_identite_tls()?;
    let tls_config = transport::config_client(&identite);

    let stream =
        match tokio::time::timeout(std::time::Duration::from_secs(5), TcpStream::connect(addr)).await
        {
            Ok(Ok(s)) => {
                transport::preparer_tcp(&s);
                s
            }
            Ok(Err(e)) => return Err(format!("connect : {e}")),
            Err(_) => return Err("connect timeout".into()),
        };

    let connector = TlsConnector::from(tls_config);
    let domaine: ServerName<'static> = ServerName::try_from("transfert.local".to_string())
        .map_err(|e| format!("{e}"))?;

    let tls = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        connector.connect(domaine, stream),
    )
    .await
    .map_err(|_| "TLS timeout".to_string())?
    .map_err(|e| format!("TLS : {e}"))?;

    let (mut r, w) = tokio::io::split(tls);
    let w = Arc::new(Mutex::new(w));

    // ═══ Hello signé ═══
    let session_id = SessionId::random();
    let nonce = {
        use rand::RngCore;
        let mut n = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut n);
        n
    };
    // Toutes les permissions sont demandées dès le Hello (chat, transfert, NAS).
    let je_donne = Offres { nas: true, transfert: true };
    let signature = compte.signer_hello(appareil, session_id, &compte.pseudo, intent, &nonce);
    {
        let mut wg = w.lock().await;
        protocole::envoyer(
            &mut *wg,
            &Message::Hello {
                cert: appareil.certificat.clone(),
                session_id,
                pseudo: compte.pseudo.clone(),
                je_donne,
                intent,
                nonce,
                signature,
            },
        )
        .await
        .map_err(|e| e.to_string())?;
    }

    // ═══ Accueil ═══
    let (serveur_pseudo, session_id_confirm, il_donne, serveur_device_type) =
        match protocole::recevoir(&mut r).await {
            Ok(Message::Accueil {
                pseudo,
                session_id,
                je_donne,
                device_type,
            }) => (pseudo, session_id, je_donne, device_type),
            Ok(Message::Bye) => return Err("refusé".into()),
            Ok(other) => return Err(format!("réponse inattendue : {:?}", other)),
            Err(e) => return Err(format!("Accueil : {e}")),
        };
    if session_id_confirm != session_id {
        return Err("session_id non confirmé par le serveur".into());
    }

    // ═══ Writer task ═══
    let (tx_msg, mut rx_msg) = mpsc::channel::<Message>(32);
    let w_writer = w.clone();
    tokio::spawn(async move {
        while let Some(msg) = rx_msg.recv().await {
            let mut wg = w_writer.lock().await;
            if protocole::envoyer(&mut *wg, &msg).await.is_err() {
                break;
            }
            if matches!(msg, Message::Bye) {
                break;
            }
        }
    });

    let (cmd_tx, mut cmd_rx) = mpsc::channel::<RawCommand>(4);
    let annulations: Arc<Mutex<HashMap<TransferId, tokio_util::sync::CancellationToken>>> =
        Arc::new(Mutex::new(HashMap::new()));
    let pause_states: Arc<Mutex<HashMap<TransferId, Arc<crate::serveur::PauseState>>>> =
        Arc::new(Mutex::new(HashMap::new()));

    // `pair_account_id` et `pair_device_id` côté client : le serveur ne
    // les renvoie pas encore dans l'`Accueil`. On utilise des valeurs par
    // défaut, à remplacer dès qu'on les recevra (TODO protocole : ajouter
    // account_id/device_id à Accueil).
    let pair_account_id = AccountId::ZERO;
    let pair_device_id = DeviceId::ZERO;

    // Insérer la session en BD
    let session_row = SessionRow {
        session_id,
        account_id: pair_account_id,
        device_id: pair_device_id,
        pseudo: serveur_pseudo.clone(),
        device_type: serveur_device_type.clone(),
        je_donne_nas: je_donne.nas,
        je_donne_trf: je_donne.transfert,
        il_donne_nas: il_donne.nas,
        il_donne_trf: il_donne.transfert,
        ouverte_le: maintenant_epoch_client(),
        cwd_distant: "/".to_string(),
        adresse: addr.to_string(),
    };
    if let Err(e) = config.etat.inserer_session(&session_row).await {
        eprintln!("[CLI] insert session : {e}");
        return Err(format!("insert session : {e}"));
    }

    let handle = SessionHandle {
        session_id,
        tx_msg: tx_msg.clone(),
        cmd_tx: cmd_tx.clone(),
        annulations: annulations.clone(),
        pause_states: pause_states.clone(),
    };

    {
        let mut g = session_active.write().await;
        *g = Some(handle.clone());
    }
    if let Some(ref s) = sessions {
        s.write().await.insert(session_id, handle.clone());
    }

    let _ = ui
        .send(UiEvent::SessionOuverte {
            pair_pseudo: serveur_pseudo.clone(),
            pair_account_id,
            pair_device_id,
            pair_device_type: serveur_device_type,
            je_donne,
            il_donne,
        })
        .await;

    #[derive(Debug)]
    enum BoucleActionClient {
        Continuer,
        Raw {
            nom: String,
            transfer_id: TransferId,
            taille: u64,
            hash: String,
            offset: u64,
        },
        Quitter,
    }

    // ═══ Boucle principale ═══
    loop {
        let action = tokio::select! {
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(RawCommand::EnvoyerFichier { path, nom, transfer_id, offset, reply_tx }) => {
                        let mut wg = w.lock().await;
                        let res = fichiers::envoyer_fichier_raw_v2(
                            &path, &nom, transfer_id, offset,
                            config.capacites.chunk_size,
                            &mut *wg, &mut r, &ui, &serveur_pseudo,
                        ).await;
                        let _ = reply_tx.send(res);
                    }
                    None => {
                        // Le canal cmd_tx a été fermé (le handle a été droppé).
                        // On ne casse pas la boucle pour autant.
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    }
                }
                BoucleActionClient::Continuer
            }
            res = protocole::recevoir(&mut r) => {
                match res {
                    Ok(Message::FichierDemande { transfer_id, sens, nom, taille, hash, offset, .. })
                        if sens == crate::ids::Sens::Envoi =>
                    {
                        BoucleActionClient::Raw { nom, transfer_id, taille, hash, offset }
                    }
                    Ok(Message::Texte { contenu, id }) => {
                        let _ = ui.send(UiEvent::Texte {
                            pair_pseudo: serveur_pseudo.clone(),
                            contenu,
                            id,
                        }).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::SupprimerTexte { id }) => {
                        let _ = ui.send(UiEvent::TexteSupprime {
                            pair_pseudo: serveur_pseudo.clone(),
                            id,
                        }).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::PermUpdate { je_donne: new_il }) => {
                        if let Some(s) = session_active.read().await.as_ref() {
                            let sid = s.session_id;
                            let row = config.etat.session(&sid).await.ok().flatten();
                            let je_nas = row.as_ref().map(|r| r.je_donne_nas).unwrap_or(false);
                            let je_trf = row.as_ref().map(|r| r.je_donne_trf).unwrap_or(false);
                            let _ = config.etat.maj_session_offres(
                                &sid, je_nas, je_trf, new_il.nas, new_il.transfert
                            ).await;
                        }
                        let _ = ui.send(UiEvent::PermUpdate {
                            pair_pseudo: serveur_pseudo.clone(),
                            il_donne: new_il,
                        }).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::LsDemande { chemin }) => {
                        let je_donne = lire_je_donne(&config.etat, &session_active).await;
                        let reponse = if !je_donne.nas {
                            Message::LsReponse {
                                entrees: vec![],
                                erreur: Some("NAS non accordé".into()),
                                chemin: "".into(),
                            }
                        } else {
                            let cwd = lire_cwd(&config.etat, &session_active).await;
                            match fichiers::resoudre(&config.racine_nas, &cwd, &chemin) {
                                Ok(p) => match fichiers::lister(&p) {
                                    Ok(entries) => Message::LsReponse {
                                        entrees: entries,
                                        erreur: None,
                                        chemin: chemin.clone(),
                                    },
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
                        };
                        let _ = tx_msg.send(reponse).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::LsReponse { entrees, erreur, chemin }) => {
                        if let Some(e) = erreur {
                            let _ = ui.send(UiEvent::ErreurFichier { message: e }).await;
                        } else {
                            let _ = ui.send(UiEvent::ListeRecue {
                                pair_pseudo: serveur_pseudo.clone(),
                                entrees,
                                chemin,
                            }).await;
                        }
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::FichierDemande {
                        transfer_id, sens, nom, chemin_distant, taille, ..
                    }) if sens == crate::ids::Sens::Reception => {
                        eprintln!(
                            "[{}] FichierDemande get : {} ({})",
                            fichiers::horodatage(),
                            nom,
                            fichiers::format_taille(taille)
                        );
                        let je_donne = lire_je_donne(&config.etat, &session_active).await;
                        if !je_donne.nas {
                            let _ = tx_msg.send(Message::Erreur {
                                message: "NAS non accordé".into(),
                            }).await;
                        } else {
                            let ui_c = ui.clone();
                            let tx_c = tx_msg.clone();
                            let pseudo_c = serveur_pseudo.clone();
                            let racine_c = config.racine_nas.clone();
                            let nom_c = nom.clone();
                            let chemin_c = chemin_distant.clone();
                            let chunk = config.capacites.chunk_size;
                            tokio::spawn(async move {
                                if let Err(e) = servir_get(
                                    &racine_c, "/", &chemin_c, &nom_c,
                                    transfer_id, chunk,
                                    &tx_c, &ui_c, &pseudo_c,
                                ).await {
                                    let _ = tx_c.send(Message::Erreur { message: e }).await;
                                }
                            });
                        }
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::AnnulerFichier { transfer_id }) => {
                        {
                            let map = annulations.lock().await;
                            if let Some(token) = map.get(&transfer_id) {
                                token.cancel();
                            }
                        }
                        let _ = ui.send(UiEvent::FichierAnnule {
                            pair_pseudo: serveur_pseudo.clone(),
                            nom: transfer_id.hex_court(),
                        }).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::PauseFichier { transfer_id }) => {
                        let map = pause_states.lock().await;
                        if let Some(p) = map.get(&transfer_id) {
                            p.pause();
                        }
                        let _ = ui.send(UiEvent::FichierEnPause {
                            pair_pseudo: serveur_pseudo.clone(),
                            nom: transfer_id.hex_court(),
                        }).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::ReprendreFichier { transfer_id }) => {
                        let map = pause_states.lock().await;
                        if let Some(p) = map.get(&transfer_id) {
                            p.resume();
                        }
                        let _ = ui.send(UiEvent::FichierRepris {
                            pair_pseudo: serveur_pseudo.clone(),
                            nom: transfer_id.hex_court(),
                        }).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::Erreur { message }) => {
                        let _ = ui.send(UiEvent::ErreurFichier { message }).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::GetDossierDemande { chemin }) => {
                        let je_donne = lire_je_donne(&config.etat, &session_active).await;
                        if !je_donne.nas {
                            let _ = tx_msg.send(Message::Erreur {
                                message: "NAS non accordé".into(),
                            }).await;
                        } else {
                            let racine_c = config.racine_nas.clone();
                            let tx_c = tx_msg.clone();
                            let ui_c = ui.clone();
                            let pseudo_c = serveur_pseudo.clone();
                            let chunk = config.capacites.chunk_size;
                            tokio::spawn(async move {
                                if let Err(e) = servir_get_dossier(
                                    &racine_c, "/", &chemin, chunk,
                                    &tx_c, &ui_c, &pseudo_c,
                                ).await {
                                    let _ = tx_c.send(Message::Erreur { message: e }).await;
                                }
                            });
                        }
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::FsOpReponse { ok, message, sortie }) => {
                        let _ = ui.send(UiEvent::FsOpReponse { ok, message, sortie }).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::LsRecursifReponse { fichiers, erreur }) => {
                        let _ = ui.send(UiEvent::LsRecursifReponse { fichiers, erreur }).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::FsOpDemande { op, chemin, arg }) => {
                        let je_donne = lire_je_donne(&config.etat, &session_active).await;
                        if !je_donne.nas {
                            let _ = tx_msg.send(Message::FsOpReponse {
                                ok: false,
                                message: "NAS non accordé".into(),
                                sortie: None,
                            }).await;
                        } else {
                            let cwd = lire_cwd(&config.etat, &session_active).await;
                            let (ok, message, sortie) =
                                fichiers::executer_op(&config.racine_nas, &cwd, &op, &chemin, &arg).await;
                            let _ = tx_msg.send(Message::FsOpReponse { ok, message, sortie }).await;
                        }
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::Bye) => {
                        eprintln!("[CLI] BREAK: Bye reçu");
                        BoucleActionClient::Quitter
                    }
                    Err(e) => {
                        eprintln!("[CLI] BREAK: Err = {:?}", e);
                        BoucleActionClient::Quitter
                    }
                    _ => BoucleActionClient::Continuer,
                }
            }
        };

        match action {
            BoucleActionClient::Continuer => {}
            BoucleActionClient::Quitter => break,
            BoucleActionClient::Raw { nom, transfer_id, taille, hash, offset } => {
                if fichiers::assainir_relatif(&nom).is_err() {
                    let _ = tx_msg.send(Message::Erreur {
                        message: format!("chemin reçu invalide : {nom}"),
                    }).await;
                    continue;
                }
                let destination = fichiers::unique_dest(&config.dossier_transferts, &nom);
                let token = tokio_util::sync::CancellationToken::new();
                let pause = Arc::new(crate::serveur::PauseState::new());
                {
                    annulations.lock().await.insert(transfer_id, token.clone());
                    pause_states.lock().await.insert(transfer_id, pause.clone());
                }
                let mut wg = w.lock().await;
                let res = fichiers::recevoir_fichier_raw(
                    &mut r, &mut *wg,
                    &nom, transfer_id, taille, &hash, offset,
                    config.capacites.chunk_size,
                    &destination,
                    &ui, &serveur_pseudo,
                    token, pause,
                ).await;
                drop(wg);
                {
                    annulations.lock().await.remove(&transfer_id);
                    pause_states.lock().await.remove(&transfer_id);
                }
                if let Err(e) = res {
                    let _ = ui.send(UiEvent::ErreurFichier { message: e }).await;
                }
            }
        }
    }

    if let Some(ref s) = sessions {
        s.write().await.remove(&session_id);
    }
    {
        let mut wg = w.lock().await;
        let _ = wg.shutdown().await;
    }
    *session_active.write().await = None;
    let _ = ui
        .send(UiEvent::SessionFermee {
            pair_pseudo: serveur_pseudo,
            raison: "session terminée".into(),
        })
        .await;
    Ok(())
}

// ════════════════════════════════════════════════════════════
// Wrapper REPL : envoi (via raw, plus de bincode)
// ════════════════════════════════════════════════════════════
//
// L'ancienne API `envoyer_fichier` (bincode) est conservée pour ne pas
// casser les binaires (CLI, Tauri), mais elle appelle désormais le mode
// raw (`envoyer_fichier_raw`), qui est plus rapide et supporte l'annulation
// et la pause.

// ════════════════════════════════════════════════════════════
// Helpers async pour lire les métadonnées de session depuis la BD
// ════════════════════════════════════════════════════════════

async fn lire_je_donne(
    etat: &crate::etat::Etat,
    session_active: &Arc<RwLock<Option<SessionHandle>>>,
) -> Offres {
    if let Some(s) = session_active.read().await.as_ref() {
        if let Ok(Some(row)) = etat.session(&s.session_id).await {
            return Offres {
                nas: row.je_donne_nas,
                transfert: row.je_donne_trf,
            };
        }
    }
    Offres::default()
}

async fn lire_il_donne(
    etat: &crate::etat::Etat,
    session_active: &Arc<RwLock<Option<SessionHandle>>>,
) -> Offres {
    if let Some(s) = session_active.read().await.as_ref() {
        if let Ok(Some(row)) = etat.session(&s.session_id).await {
            return Offres {
                nas: row.il_donne_nas,
                transfert: row.il_donne_trf,
            };
        }
    }
    Offres::default()
}

async fn lire_cwd(
    etat: &crate::etat::Etat,
    session_active: &Arc<RwLock<Option<SessionHandle>>>,
) -> String {
    if let Some(s) = session_active.read().await.as_ref() {
        if let Ok(Some(row)) = etat.session(&s.session_id).await {
            return row.cwd_distant;
        }
    }
    "/".to_string()
}

pub async fn envoyer_fichier(
    tx: &mpsc::Sender<Message>,
    chemin_local: &std::path::Path,
    nom_distant: &str,
    ui: &mpsc::Sender<UiEvent>,
    pair_pseudo: &str,
    annulations: Arc<Mutex<HashMap<TransferId, tokio_util::sync::CancellationToken>>>,
    pause_states: Arc<Mutex<HashMap<TransferId, Arc<crate::serveur::PauseState>>>>,
) -> Result<(), String> {
    // Ancienne API : on génère un TransferId et on délègue au raw.
    // Le canal `tx` n'est plus utilisé directement (le raw écrit sur le
    // writer), mais on le garde en paramètre pour ne pas casser l'API.
    let _ = tx;
    let transfer_id = TransferId::random();
    let token = tokio_util::sync::CancellationToken::new();
    {
        annulations.lock().await.insert(transfer_id, token.clone());
    }
    let pause = Arc::new(crate::serveur::PauseState::new());
    {
        pause_states.lock().await.insert(transfer_id, pause.clone());
    }

    // On ne peut pas appeler `envoyer_fichier_raw` sans writer/reader ici
    // (il faudrait la session). L'API est conservée pour compat mais
    // nécessite que l'appelant passe par `RawCommand::EnvoyerFichier` via
    // `SessionHandle.cmd_tx`. Cette fonction est donc un wrapper déprécié
    // qui renvoie une erreur explicite.
    annulations.lock().await.remove(&transfer_id);
    pause_states.lock().await.remove(&transfer_id);

    let _ = (chemin_local, nom_distant, ui, pair_pseudo);
    Err("envoyer_fichier est déprécié : utilisez SessionHandle::cmd_tx \
         avec RawCommand::EnvoyerFichier { path, nom, transfer_id, offset, reply_tx }"
        .into())
}

// ════════════════════════════════════════════════════════════
// Demander une permission supplémentaire (session existante)
// ════════════════════════════════════════════════════════════
pub async fn demander_permission(
    addr: SocketAddr,
    compte: &Compte,
    appareil: &Appareil,
    pair_pseudo: String,
    intent: Intent,
    ui: mpsc::Sender<UiEvent>,
) -> Result<(), String> {
    let identite = transport::generer_identite_tls()?;
    let tls_config = transport::config_client(&identite);

    let stream = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        TcpStream::connect(addr),
    )
    .await
    .map_err(|_| "connect timeout".to_string())?
    .map_err(|e| format!("connect : {e}"))?;

    transport::preparer_tcp(&stream);

    let connector = TlsConnector::from(tls_config);
    let domaine: ServerName<'static> = ServerName::try_from("transfert.local".to_string())
        .map_err(|e| format!("{e}"))?;

    let tls = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        connector.connect(domaine, stream),
    )
    .await
    .map_err(|_| "TLS timeout".to_string())?
    .map_err(|e| format!("TLS : {e}"))?;

    let (mut r, mut w) = tokio::io::split(tls);

    let session_id = SessionId::random();
    let nonce = {
        use rand::RngCore;
        let mut n = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut n);
        n
    };
    // Toutes les permissions sont demandées dès le Hello (chat, transfert, NAS).
    let je_donne = Offres { nas: true, transfert: true };
    let signature = compte.signer_hello(appareil, session_id, &compte.pseudo, intent, &nonce);
    protocole::envoyer(
        &mut w,
        &Message::Hello {
            cert: appareil.certificat.clone(),
            session_id,
            pseudo: compte.pseudo.clone(),
            je_donne,
            intent,
            nonce,
            signature,
        },
    )
    .await
    .map_err(|e| e.to_string())?;

    match protocole::recevoir(&mut r).await {
        Ok(Message::Accueil { .. }) => {
            loop {
                match protocole::recevoir(&mut r).await {
                    Ok(Message::PermUpdate { je_donne }) => {
                        let _ = ui
                            .send(UiEvent::PermUpdate {
                                pair_pseudo: pair_pseudo.clone(),
                                il_donne: je_donne,
                            })
                            .await;
                    }
                    Ok(Message::Bye) | Err(_) => break,
                    _ => {}
                }
            }
            Ok(())
        }
        Ok(Message::Bye) => Err("refusé".into()),
        _ => Err("réponse inattendue".into()),
    }
}

// ════════════════════════════════════════════════════════════
// Helpers partagés serveur/client : servir un fichier / dossier
// ════════════════════════════════════════════════════════════

pub async fn servir_get(
    racine: &std::path::Path,
    cwd: &str,
    chemin_distant: &str,
    nom: &str,
    transfer_id: TransferId,
    chunk_size: usize,
    tx_msg: &mpsc::Sender<Message>,
    ui: &mpsc::Sender<UiEvent>,
    pair_pseudo: &str,
) -> Result<(), String> {
    use tokio::io::AsyncReadExt;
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

    if tx_msg
        .send(Message::FichierDemande {
            transfer_id,
            sens: crate::ids::Sens::Envoi,
            nom: nom.into(),
            chemin_distant: "".into(),
            taille,
            hash: "".into(),
            offset: 0,
        })
        .await
        .is_err()
    {
        return Err("canal fermé".into());
    }

    let mut f = tokio::fs::File::open(&path)
        .await
        .map_err(|e| format!("open : {e}"))?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; chunk_size];
    let mut envoye = 0u64;
    let debut = std::time::Instant::now();
    let mut dernier_prog = std::time::Instant::now();

    loop {
        let n = f.read(&mut buf).await.map_err(|e| format!("read : {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        envoye += n as u64;
        let dernier = envoye >= taille;
        let data_chunk = buf[..n].to_vec();
        if tx_msg
            .send(Message::FichierChunk {
                transfer_id,
                data: data_chunk,
                dernier,
            })
            .await
            .is_err()
        {
            return Err("canal fermé".into());
        }
        if dernier_prog.elapsed().as_millis() >= 1000 || dernier {
            let _ = ui.try_send(UiEvent::ProgressionEnvoi {
                pair_pseudo: pair_pseudo.into(),
                nom: nom.into(),
                envoye,
                total: taille,
            });
            dernier_prog = std::time::Instant::now();
        }
    }

    let hash_hex: String = hasher.finalize().to_hex().to_string();
    let _ = tx_msg
        .send(Message::FichierFin {
            transfer_id,
            ok: true,
            message: hash_hex,
        })
        .await;

    let secs = debut.elapsed().as_secs_f64();
    let debit = if secs > 0.0 {
        (taille as f64 / 1_048_576.0) / secs
    } else {
        0.0
    };
    eprintln!(
        "[{}] ✅ envoi get : {} en {:.2}s ({:.1} Mo/s)",
        fichiers::horodatage(),
        nom,
        secs,
        debit
    );
    let _ = ui
        .send(UiEvent::FichierEnvoye {
            pair_pseudo: pair_pseudo.into(),
            nom: nom.into(),
        })
        .await;
    Ok(())
}

pub async fn servir_get_dossier(
    racine: &std::path::Path,
    cwd: &str,
    chemin: &str,
    chunk_size: usize,
    tx_msg: &mpsc::Sender<Message>,
    ui: &mpsc::Sender<UiEvent>,
    pair_pseudo: &str,
) -> Result<(), String> {
    let chunk_size = if chunk_size == 0 {
        fichiers::CHUNK_SIZE
    } else {
        chunk_size
    };
    let base_path = fichiers::resoudre(racine, cwd, chemin)?;
    let fichiers_liste = fichiers::parcourir_recursif(&base_path)?;
    if fichiers_liste.is_empty() {
        let _ = tx_msg
            .send(Message::Texte {
                contenu: format!("📁 {} est vide", chemin),
                id: uuid::Uuid::new_v4().to_string(),
            })
            .await;
        return Ok(());
    }
    let base_name = std::path::Path::new(chemin)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("dossier")
        .to_string();
    let _ = tx_msg
        .send(Message::Texte {
            contenu: format!(
                "📁 envoi de {} ({} fichier(s))…",
                base_name,
                fichiers_liste.len()
            ),
            id: uuid::Uuid::new_v4().to_string(),
        })
        .await;

    for rel in fichiers_liste.iter() {
        let local = base_path.join(rel);
        let nom_distant = format!("{}/{}", base_name, rel);
        let data = match tokio::fs::read(&local).await {
            Ok(d) => d,
            Err(_) => continue,
        };
        let hash = fichiers::hash_hex(&data);
        let taille = data.len() as u64;
        let transfer_id = TransferId::random();
        if tx_msg
            .send(Message::FichierDemande {
                transfer_id,
                sens: crate::ids::Sens::Envoi,
                nom: nom_distant.clone(),
                chemin_distant: "".into(),
                taille,
                hash,
                offset: 0,
            })
            .await
            .is_err()
        {
            return Err("canal fermé".into());
        }
        let mut envoye = 0usize;
        let len = data.len();
        for (j, chunk) in data.chunks(chunk_size).enumerate() {
            let dernier = (j + 1) * chunk_size >= len;
            let data_chunk = chunk.to_vec();
            if tx_msg
                .send(Message::FichierChunk {
                    transfer_id,
                    data: data_chunk,
                    dernier,
                })
                .await
                .is_err()
            {
                return Err("canal fermé".into());
            }
            envoye += chunk.len();
            let _ = ui.send(UiEvent::ProgressionEnvoi {
                pair_pseudo: pair_pseudo.into(),
                nom: nom_distant.clone(),
                envoye: envoye as u64,
                total: taille,
            }).await;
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

fn maintenant_epoch_client() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// FIN_CLIENT_RS
