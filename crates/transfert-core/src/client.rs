//! Client TLS. Gère les sessions symétriquement (comme le serveur).

use rustls::pki_types::ServerName;
use blake3::Hasher as Blake3;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::sync::{mpsc, Mutex, RwLock};
use tokio_rustls::TlsConnector;

use crate::fichiers::{self, TransfertEnCours, CHUNK_SIZE};
use crate::identite::{AccountId, Appareil, Compte, DiscoveryId};
use crate::offres::Offres;
use crate::protocole::{self, Message};
use crate::serveur::{SessionHandle, TransfertConfig, UiEvent};
use crate::transport;

pub async fn ouvrir_session(
    addr: SocketAddr,
    compte: &Compte,
    appareil: &Appareil,
    intent: Option<String>,
    ui: mpsc::Sender<UiEvent>,
    session_active: Arc<RwLock<Option<SessionHandle>>>,
    sessions: Option<Arc<RwLock<std::collections::HashMap<String, SessionHandle>>>>,
    config: TransfertConfig,
) -> Result<(), String> {
    if sessions.is_none() {
        let mut g = session_active.write().await;
        if g.is_some() {
            return Err("session déjà active".into());
        }
        let (cmd_tx_factice, _) = mpsc::channel::<crate::serveur::RawCommand>(1);
        *g = Some(SessionHandle {
            pair_pseudo: "ouverture…".into(),
                  pair_discovery_id: DiscoveryId::depuis_octets([0u8; 16]),
                  pair_device_type: "Unknown".to_string(),
                  pair_account_id: AccountId::depuis_octets([0u8; 16]),
                  je_donne: Offres::default(),
                  il_donne: Offres::default(),
                  tx_msg: {
                      let (tx, _) = mpsc::channel(1);
                      tx
                  },
                  transfert: Arc::new(Mutex::new(None)),
                  cwd_distant: Arc::new(RwLock::new("/".to_string())),
                  annulations: Arc::new(Mutex::new(std::collections::HashMap::new())),
                  pause_states: Arc::new(Mutex::new(std::collections::HashMap::new())),
                  cmd_tx: cmd_tx_factice,
        });
    }

    let identite = match transport::generer_identite_tls() {
        Ok(i) => i,
        Err(e) => {
            *session_active.write().await = None;
            return Err(e);
        }
    };
    let tls_config = transport::config_client(&identite);

    let stream =
    match tokio::time::timeout(std::time::Duration::from_secs(5), TcpStream::connect(addr))
    .await
    {
        Ok(Ok(s)) => {
            transport::preparer_tcp(&s);
            s
        }
        Ok(Err(e)) => {
            *session_active.write().await = None;
            return Err(format!("connect : {e}"));
        }
        Err(_) => {
            *session_active.write().await = None;
            return Err("connect timeout".into());
        }
    };

    let connector = TlsConnector::from(tls_config);
    let domaine: ServerName<'static> = match ServerName::try_from("transfert.local".to_string()) {
        Ok(d) => d,
        Err(e) => {
            *session_active.write().await = None;
            return Err(format!("{e}"));
        }
    };

    let tls = match tokio::time::timeout(
        std::time::Duration::from_secs(5),
                                         connector.connect(domaine, stream),
    )
    .await
    {
        Ok(Ok(t)) => t,
        Ok(Err(e)) => {
            *session_active.write().await = None;
            return Err(format!("TLS : {e}"));
        }
        Err(_) => {
            *session_active.write().await = None;
            return Err("TLS timeout".into());
        }
    };

    let (mut r, w) = tokio::io::split(tls);
    let w = Arc::new(tokio::sync::Mutex::new(w));

    let mut je_donne = Offres::default();
    je_donne.transfert = true;
    if intent.as_deref() == Some("periph") {
        je_donne.nas = true;
    }
    {
        let mut wg = w.lock().await;
        protocole::envoyer(
            &mut *wg,
            &Message::Hello {
                cert: appareil.certificat.clone(),
                           discovery_id: compte.discovery_id,
                           pseudo: compte.pseudo.clone(),
                           je_donne,
                           intent: intent.clone(),
            },
        )
        .await
        .map_err(|e| e.to_string())?;
    }

    let (serveur_pseudo, serveur_discovery, il_donne, serveur_device_type) =
    match protocole::recevoir(&mut r).await {
        Ok(Message::Accueil {
            pseudo,
            discovery_id,
            je_donne,
            device_type,
        }) => (pseudo, discovery_id, je_donne, device_type),
        Ok(Message::Bye) => {
            *session_active.write().await = None;
            return Err("refusé".into());
        }
        _ => {
            *session_active.write().await = None;
            return Err("réponse inattendue".into());
        }
    };

    let (tx_msg, mut rx_msg) = mpsc::channel::<Message>(32);

    // Writer task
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
        // Pas de shutdown ici : la boucle principale gère la fermeture via Bye
    });

    let transfert_shared = Arc::new(Mutex::new(None::<TransfertEnCours>));
    let (disk_tx, mut disk_rx) =
    mpsc::channel::<Message>(config.capacites.pipelining_depth.max(1));
    {
        let transfert_shared_w = transfert_shared.clone();
        let ui_w = ui.clone();
        let serveur_pseudo_w = serveur_pseudo.clone();
        let tx_msg_w = tx_msg.clone();
        tokio::spawn(async move {
            while let Some(msg) = disk_rx.recv().await {
                match msg {
                    Message::FichierChunk { data, dernier: _ } => {
                        let mut g = transfert_shared_w.lock().await;
                        let Some(t) = g.as_mut() else { continue };
                        let nom = t.nom.clone();
                        let total = t.taille_attendue;
                        let recu = t.recu + data.len() as u64;
                        let emettre = t.doit_emettre_prog();
                        drop(g);
                        if emettre {
                            let _ = ui_w.try_send(UiEvent::ProgressionReception {
                                pair_pseudo: serveur_pseudo_w.clone(),
                                                  nom,
                                                  recu,
                                                  total,
                            });
                        }
                        let mut g = transfert_shared_w.lock().await;
                        if let Some(t) = g.as_mut() {
                            if t.ajouter(&data).await.is_err() {
                                continue;
                            }
                        }
                    }
                    Message::FichierFin {
                        ok: _,
                        message: hash_attendu,
                    } => {
                        let mut g = transfert_shared_w.lock().await;
                        if let Some(t) = g.take() {
                            let nom = t.nom.clone();
                            let taille = t.recu;
                            let debut = t.debut;
                            match t.finaliser().await {
                                Ok((chemin, hash_local)) => {
                                    let hash_ok =
                                    hash_attendu.is_empty() || hash_attendu == hash_local;
                                    let _ = ui_w
                                    .send(UiEvent::FichierRecu {
                                        pair_pseudo: serveur_pseudo_w.clone(),
                                          nom: nom.clone(),
                                          chemin,
                                          hash_ok,
                                    })
                                    .await;
                                    let duree_s = debut.elapsed().as_secs_f64();
                                    let debit = if duree_s > 0.0 {
                                        (taille as f64 / 1_048_576.0) / duree_s
                                    } else {
                                        0.0
                                    };
                                    let notif = if hash_ok {
                                        format!(
                                            "📎 fichier reçu : {} ({}) en {:.2}s ({:.1} Mo/s) ✓",
                                                nom,
                                                fichiers::format_taille(taille),
                                                duree_s,
                                                debit
                                        )
                                    } else {
                                        format!("⚠ fichier reçu : {} — hash invalide", nom)
                                    };
                                    let _ = tx_msg_w
                                    .send(Message::Texte {
                                        contenu: notif,
                                        id: uuid::Uuid::new_v4().to_string(),
                                    })
                                    .await;
                                }
                                Err(e) => {
                                    let _ = ui_w.send(UiEvent::ErreurFichier { message: e }).await;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        });
    }
    let cwd_distant = Arc::new(RwLock::new("/".to_string()));

    let (cmd_tx, mut cmd_rx) = mpsc::channel::<crate::serveur::RawCommand>(4);
    let handle = SessionHandle {
        pair_pseudo: serveur_pseudo.clone(),
        pair_discovery_id: serveur_discovery,
        pair_device_type: serveur_device_type.clone(),
        pair_account_id: AccountId::depuis_octets([0u8; 16]),
        je_donne,
        il_donne,
        tx_msg: tx_msg.clone(),
        transfert: transfert_shared.clone(),
        cwd_distant: cwd_distant.clone(),
        annulations: Arc::new(Mutex::new(std::collections::HashMap::new())),
        pause_states: Arc::new(Mutex::new(std::collections::HashMap::new())),
        cmd_tx: cmd_tx.clone(),
    };
    *session_active.write().await = Some(handle.clone());
    if let Some(ref s) = sessions {
        s.write().await.insert(handle.pair_discovery_id.hex(), handle);
    }

    let _ = ui
    .send(UiEvent::SessionOuverte {
        pair_pseudo: serveur_pseudo.clone(),
          pair_discovery_id: serveur_discovery,
          pair_device_type: serveur_device_type,
          je_donne,
          il_donne,
    })
    .await;

    #[derive(Debug)]
    enum BoucleActionClient {
        Continuer,
        Raw { nom: String, taille: u64, hash: String },
        Quitter,
    }

    // ═══ Boucle principale ═══
    loop {
        let action = tokio::select! {
            Some(cmd) = cmd_rx.recv() => {
                match cmd {
                    crate::serveur::RawCommand::EnvoyerFichier { path, nom, reply_tx } => {
                        let mut wg = w.lock().await;
                        let res = fichiers::envoyer_fichier_raw_v2(
                            &path, &nom, &mut *wg, &mut r, &ui, &serveur_pseudo
                        ).await;
                        let _ = reply_tx.send(res);
                    }
                }
                BoucleActionClient::Continuer
            }
            res = protocole::recevoir(&mut r) => {
                match res {
                    Ok(Message::FichierDemande { sens, nom, taille, hash, .. })
                    if sens == "envoi" =>
                    {
                        BoucleActionClient::Raw { nom, taille, hash }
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
                        if let Some(s) = session_active.write().await.as_mut() {
                            s.il_donne = new_il;
                        }
                        let _ = ui.send(UiEvent::PermUpdate {
                            pair_pseudo: serveur_pseudo.clone(),
                                        il_donne: new_il,
                        }).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::LsDemande { chemin }) => {
                        let je_donne = session_active
                        .read().await.as_ref()
                        .map(|s| s.je_donne).unwrap_or_default();
                        let reponse = if !je_donne.nas {
                            Message::LsReponse {
                                entrees: vec![],
                                erreur: Some("NAS non accordé".into()),
                                chemin: "".into(),
                            }
                        } else {
                            let cwd = cwd_distant.read().await.clone();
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
                    Ok(Message::FichierDemande { sens, nom, chemin_distant, taille, hash }) if sens == "get" => {
                        eprintln!(
                            "[{}] FichierDemande get : {} ({})",
                                  fichiers::horodatage(),
                                  nom,
                                  fichiers::format_taille(taille)
                        );
                        let je_donne = session_active.read().await
                        .as_ref().map(|s| s.je_donne).unwrap_or_default();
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
                            tokio::spawn(async move {
                                if let Err(e) = servir_get(
                                    &racine_c, "/", &chemin_c, &nom_c,
                                    &tx_c, &ui_c, &pseudo_c,
                                ).await {
                                    let _ = tx_c.send(Message::Erreur { message: e }).await;
                                }
                            });
                        }
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::AnnulerFichier { nom }) => {
                        let annulations = session_active.read().await
                        .as_ref().map(|s| s.annulations.clone());
                        if let Some(map) = annulations {
                            let map = map.lock().await;
                            if let Some(token) = map.get(&nom) {
                                token.cancel();
                            }
                        }
                        let mut g = transfert_shared.lock().await;
                        if let Some(t) = g.take() {
                            if t.nom == nom {
                                let _ = tokio::fs::remove_file(&t.destination).await;
                            } else {
                                *g = Some(t);
                            }
                        }
                        let _ = ui.send(UiEvent::FichierAnnule {
                            pair_pseudo: serveur_pseudo.clone(),
                                        nom,
                        }).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::PauseFichier { nom }) => {
                        let _ = ui.send(UiEvent::FichierEnPause {
                            pair_pseudo: serveur_pseudo.clone(),
                                        nom,
                        }).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::ReprendreFichier { nom }) => {
                        let _ = ui.send(UiEvent::FichierRepris {
                            pair_pseudo: serveur_pseudo.clone(),
                                        nom,
                        }).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(msg @ Message::FichierChunk { .. }) => {
                        let _ = disk_tx.send(msg).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(msg @ Message::FichierFin { .. }) => {
                        let _ = disk_tx.send(msg).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::Erreur { message }) => {
                        let _ = ui.send(UiEvent::ErreurFichier { message }).await;
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::GetDossierDemande { chemin }) => {
                        let je_donne = session_active.read().await
                        .as_ref().map(|s| s.je_donne).unwrap_or_default();
                        if !je_donne.nas {
                            let _ = tx_msg.send(Message::Erreur {
                                message: "NAS non accordé".into(),
                            }).await;
                        } else {
                            let racine_c = config.racine_nas.clone();
                            let tx_c = tx_msg.clone();
                            let ui_c = ui.clone();
                            let pseudo_c = serveur_pseudo.clone();
                            tokio::spawn(async move {
                                if let Err(e) = servir_get_dossier(
                                    &racine_c, "/", &chemin,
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
                        let je_donne = session_active.read().await
                        .as_ref().map(|s| s.je_donne).unwrap_or_default();
                        if !je_donne.nas {
                            let _ = tx_msg.send(Message::FsOpReponse {
                                ok: false,
                                message: "NAS non accordé".into(),
                                                sortie: None,
                            }).await;
                        } else {
                            let cwd = cwd_distant.read().await.clone();
                            let (ok, message, sortie) =
                            fichiers::executer_op(&config.racine_nas, &cwd, &op, &chemin, &arg).await;
                            let _ = tx_msg.send(Message::FsOpReponse { ok, message, sortie }).await;
                        }
                        BoucleActionClient::Continuer
                    }
                    Ok(Message::Bye) => { eprintln!("[CLI] BREAK: Bye reçu"); BoucleActionClient::Quitter }, Err(e) => { eprintln!("[CLI] BREAK: Err = {:?}", e); BoucleActionClient::Quitter },
                    _ => BoucleActionClient::Continuer,
                }
            }
        };

        match action {
            BoucleActionClient::Continuer => {}
            BoucleActionClient::Quitter => break,
            BoucleActionClient::Raw { nom, taille, hash } => {
                if !fichiers::assainir_relatif(&nom).is_ok() {
                    let _ = tx_msg.send(Message::Erreur {
                        message: format!("chemin reçu invalide : {nom}"),
                    }).await;
                    continue;
                }
                let destination = fichiers::unique_dest(&config.dossier_transferts, &nom);
                let token = tokio_util::sync::CancellationToken::new();
                let pause = Arc::new(crate::serveur::PauseState::new());
                if let Some(s) = session_active.read().await.as_ref() {
                    s.annulations.lock().await.insert(nom.clone(), token.clone());
                    s.pause_states.lock().await.insert(nom.clone(), pause.clone());
                }
                let mut wg = w.lock().await;
                let res = fichiers::recevoir_fichier_raw(
                    &mut r, &mut *wg,
                    &nom, taille, &hash, &destination,
                    &ui, &serveur_pseudo, &tx_msg,
                    token, pause,
                ).await;
                drop(wg);
                if let Some(s) = session_active.read().await.as_ref() {
                    s.annulations.lock().await.remove(&nom);
                    s.pause_states.lock().await.remove(&nom);
                }
                if let Err(e) = res {
                    let _ = ui.send(UiEvent::ErreurFichier { message: e }).await;
                }
            }
        }
    }

    if let Some(ref s) = sessions {
        let key = session_active.read().await
        .as_ref().map(|h| h.pair_discovery_id.hex());
        if let Some(k) = key {
            s.write().await.remove(&k);
        }
    }
    // Fermeture propre : la boucle principale a le dernier mot
    {
        let mut wg = w.lock().await;
        let _ = wg.shutdown().await;
    }
    *session_active.write().await = None;
    let _ = ui.send(UiEvent::SessionFermee {
        pair_pseudo: serveur_pseudo,
        raison: "session terminée".into(),
    }).await;
    Ok(())
}

// ════════════════════════════════════════════════════════════
// Wrapper REPL : envoi bincode (fallback, petits fichiers)
// ════════════════════════════════════════════════════════════
pub async fn envoyer_fichier(
    tx: &mpsc::Sender<Message>,
    chemin_local: &std::path::Path,
    nom_distant: &str,
    ui: &mpsc::Sender<UiEvent>,
    pair_pseudo: &str,
    annulations: std::sync::Arc<tokio::sync::Mutex<std::collections::HashMap<String, tokio_util::sync::CancellationToken>>>,
    pause_states: std::sync::Arc<tokio::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<crate::serveur::PauseState>>>>,
) -> Result<(), String> {
    use tokio::io::AsyncReadExt;
    let debut = std::time::Instant::now();

    let token = tokio_util::sync::CancellationToken::new();
    {
        let mut map = annulations.lock().await;
        map.insert(nom_distant.to_string(), token.clone());
    }

    let pause_state = std::sync::Arc::new(crate::serveur::PauseState::new());
    {
        let mut map = pause_states.lock().await;
        map.insert(nom_distant.to_string(), pause_state.clone());
    }

    let meta = tokio::fs::metadata(chemin_local)
    .await
    .map_err(|e| format!("stat : {e}"))?;
    let taille = meta.len();
    eprintln!(
        "[{}] 📤 début envoi : {} ({})",
              fichiers::horodatage(),
              nom_distant,
              fichiers::format_taille(taille)
    );

    tx.send(Message::FichierDemande {
        sens: "envoi".into(),
            nom: nom_distant.into(),
            chemin_distant: "".into(),
            taille,
            hash: "".into(),
    })
    .await
    .map_err(|e| e.to_string())?;

    let mut f = tokio::fs::File::open(chemin_local)
    .await
    .map_err(|e| format!("open : {e}"))?;
    let mut hasher = Blake3::new();
    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut envoye = 0u64;
    let mut dernier_palier = std::time::Instant::now();

    loop {
        if token.is_cancelled() {
            return Err("annulé".into());
        }
        pause_state.wait_if_paused().await;
        let n = f.read(&mut buf).await.map_err(|e| format!("read : {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        envoye += n as u64;
        let dernier = envoye >= taille;
        let data_chunk = buf[..n].to_vec();
        tx.send(Message::FichierChunk {
            data: data_chunk,
            dernier,
        })
        .await
        .map_err(|e| e.to_string())?;
        if dernier_palier.elapsed().as_millis() >= 1000 || envoye >= taille {
            let _ = ui.try_send(UiEvent::ProgressionEnvoi {
                pair_pseudo: pair_pseudo.into(),
                                nom: nom_distant.into(),
                                envoye,
                                total: taille,
            });
            dernier_palier = std::time::Instant::now();
        }
    }

    let hash_hex: String = hasher.finalize().to_hex().to_string();
    tx.send(Message::FichierFin {
        ok: true,
        message: hash_hex,
    })
    .await
    .map_err(|e| e.to_string())?;

    let secs = debut.elapsed().as_secs_f64();
    let debit = if secs > 0.0 {
        (taille as f64 / 1_048_576.0) / secs
    } else {
        0.0
    };
    eprintln!(
        "[{}] ✅ envoi terminé : {} en {:.2}s ({:.1} Mo/s)",
              fichiers::horodatage(),
              nom_distant,
              secs,
              debit
    );

    let _ = ui
    .send(UiEvent::FichierEnvoye {
        pair_pseudo: pair_pseudo.into(),
          nom: nom_distant.into(),
    })
    .await;

    {
        let mut map = annulations.lock().await;
        map.remove(nom_distant);
    }
    {
        let mut map = pause_states.lock().await;
        map.remove(nom_distant);
    }
    Ok(())
}

// ════════════════════════════════════════════════════════════
// Demander une permission supplémentaire (session existante)
// ════════════════════════════════════════════════════════════
pub async fn demander_permission(
    addr: SocketAddr,
    compte: &Compte,
    appareil: &Appareil,
    pair_pseudo: String,
    intent: String,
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

    let mut je_donne = Offres::default();
    je_donne.transfert = true;
    if intent == "periph" {
        je_donne.nas = true;
    }
    protocole::envoyer(
        &mut w,
        &Message::Hello {
            cert: appareil.certificat.clone(),
                       discovery_id: compte.discovery_id,
                       pseudo: compte.pseudo.clone(),
                       je_donne,
                       intent: Some(intent.clone()),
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
    tx_msg: &mpsc::Sender<Message>,
    ui: &mpsc::Sender<UiEvent>,
    pair_pseudo: &str,
) -> Result<(), String> {
    use tokio::io::AsyncReadExt;
    let path = fichiers::resoudre(racine, cwd, chemin_distant)?;
    let meta = tokio::fs::metadata(&path)
    .await
    .map_err(|e| format!("stat : {e}"))?;
    let taille = meta.len();

    if tx_msg.send(Message::FichierDemande {
        sens: "envoi".into(),
                   nom: nom.into(),
                   chemin_distant: "".into(),
                   taille,
                   hash: "".into(),
    }).await.is_err() {
        return Err("canal fermé".into());
    }

    let mut f = tokio::fs::File::open(&path)
    .await
    .map_err(|e| format!("open : {e}"))?;
    let mut hasher = Blake3::new();
    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut envoye = 0u64;
    let debut = std::time::Instant::now();
    let mut dernier_prog = std::time::Instant::now();

    loop {
        let n = f.read(&mut buf).await.map_err(|e| format!("read : {e}"))?;
        if n == 0 { break; }
        hasher.update(&buf[..n]);
        envoye += n as u64;
        let dernier = envoye >= taille;
        let data_chunk = buf[..n].to_vec();
        if tx_msg.send(Message::FichierChunk {
            data: data_chunk,
            dernier,
        }).await.is_err() {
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
    let _ = tx_msg.send(Message::FichierFin {
        ok: true,
        message: hash_hex,
    }).await;

    let secs = debut.elapsed().as_secs_f64();
    let debit = if secs > 0.0 { (taille as f64 / 1_048_576.0) / secs } else { 0.0 };
    eprintln!(
        "[{}] ✅ envoi get : {} en {:.2}s ({:.1} Mo/s)",
              fichiers::horodatage(), nom, secs, debit
    );
    let _ = ui.send(UiEvent::FichierEnvoye {
        pair_pseudo: pair_pseudo.into(),
                    nom: nom.into(),
    }).await;
    Ok(())
}

pub async fn servir_get_dossier(
    racine: &std::path::Path,
    cwd: &str,
    chemin: &str,
    tx_msg: &mpsc::Sender<Message>,
    ui: &mpsc::Sender<UiEvent>,
    pair_pseudo: &str,
) -> Result<(), String> {
    let base_path = fichiers::resoudre(racine, cwd, chemin)?;
    let fichiers_liste = fichiers::parcourir_recursif(&base_path)?;
    if fichiers_liste.is_empty() {
        let _ = tx_msg.send(Message::Texte {
            contenu: format!("📁 {} est vide", chemin),
                            id: uuid::Uuid::new_v4().to_string(),
        }).await;
        return Ok(());
    }
    let base_name = std::path::Path::new(chemin)
    .file_name()
    .and_then(|s| s.to_str())
    .unwrap_or("dossier")
    .to_string();
    let _ = tx_msg.send(Message::Texte {
        contenu: format!(
            "📁 envoi de {} ({} fichier(s))…",
                         base_name,
                         fichiers_liste.len()
        ),
        id: uuid::Uuid::new_v4().to_string(),
    }).await;

    for rel in fichiers_liste.iter() {
        let local = base_path.join(rel);
        let nom_distant = format!("{}/{}", base_name, rel);
        let data = match tokio::fs::read(&local).await {
            Ok(d) => d,
            Err(_) => continue,
        };
        let hash = fichiers::hash_hex(&data);
        let taille = data.len() as u64;
        if tx_msg.send(Message::FichierDemande {
            sens: "envoi".into(),
                       nom: nom_distant.clone(),
                       chemin_distant: "".into(),
                       taille,
                       hash,
        }).await.is_err() {
            return Err("canal fermé".into());
        }
        let mut envoye = 0usize;
        let len = data.len();
        for (j, chunk) in data.chunks(CHUNK_SIZE).enumerate() {
            let dernier = (j + 1) * CHUNK_SIZE >= len;
            let data_chunk = chunk.to_vec();
            if tx_msg.send(Message::FichierChunk {
                data: data_chunk,
                dernier,
            }).await.is_err() {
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
        let _ = ui.send(UiEvent::FichierEnvoye {
            pair_pseudo: pair_pseudo.into(),
                        nom: nom_distant,
        }).await;
    }
    Ok(())
}
