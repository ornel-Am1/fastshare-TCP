//! Serveur TLS. Gère sessions, fichiers, NAS complet.

use rustls::ServerConfig;
use blake3::Hasher as Blake3;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, Mutex, RwLock};
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;
use tokio_util::sync::CancellationToken;

use crate::fichiers::{self, Entree, TransfertEnCours, CHUNK_SIZE};
use crate::identite::{AccountId, Compte, DiscoveryId};
use crate::offres::Offres;
use crate::protocole::{self, Message};
use crate::transport;
use crate::verification;

pub struct ConnectionPending {
    pub decision_tx: tokio::sync::oneshot::Sender<bool>,
}

pub struct PauseState {
    pub en_pause: std::sync::atomic::AtomicBool,
    pub notify: tokio::sync::Notify,
}

impl PauseState {
    pub fn new() -> Self {
        Self {
            en_pause: std::sync::atomic::AtomicBool::new(false),
            notify: tokio::sync::Notify::new(),
        }
    }
    pub fn pause(&self) {
        self.en_pause.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn resume(&self) {
        self.en_pause.store(false, std::sync::atomic::Ordering::Relaxed);
        self.notify.notify_waiters();
    }
    pub async fn wait_if_paused(&self) {
        while self.en_pause.load(std::sync::atomic::Ordering::Relaxed) {
            self.notify.notified().await;
        }
    }
}

#[derive(Clone)]
pub struct TransfertConfig {
    pub racine_nas: PathBuf,
    pub dossier_transferts: PathBuf,
    pub capacites: crate::capacites::Capacites,
}

#[derive(Debug, Clone)]
pub enum UiEvent {
    ConnectionRequest {
        pair_pseudo: String,
        pair_discovery_id: DiscoveryId,
        adresse: std::net::SocketAddr,
        intent: Option<String>,
    },
    SessionOuverte {
        pair_pseudo: String,
        pair_discovery_id: DiscoveryId,
        pair_device_type: String,
        je_donne: Offres,
        il_donne: Offres,
    },
    Texte {
        pair_pseudo: String,
        contenu: String,
        id: String,
    },
    TexteSupprime {
        pair_pseudo: String,
        id: String,
    },
    PermUpdate {
        pair_pseudo: String,
        il_donne: Offres,
    },
    SessionFermee {
        pair_pseudo: String,
        raison: String,
    },
    ProgressionEnvoi {
        pair_pseudo: String,
        nom: String,
        envoye: u64,
        total: u64,
    },
    ProgressionReception {
        pair_pseudo: String,
        nom: String,
        recu: u64,
        total: u64,
    },
    FichierRecu {
        pair_pseudo: String,
        nom: String,
        chemin: PathBuf,
        hash_ok: bool,
    },
    FichierEnvoye {
        pair_pseudo: String,
        nom: String,
    },
    FichierAnnule {
        pair_pseudo: String,
        nom: String,
    },
    FichierEnPause {
        pair_pseudo: String,
        nom: String,
    },
    FichierRepris {
        pair_pseudo: String,
        nom: String,
    },
    ListeRecue {
        pair_pseudo: String,
        entrees: Vec<Entree>,
        chemin: String,
    },
    ErreurFichier {
        message: String,
    },
    FsOpReponse {
        ok: bool,
        message: String,
        sortie: Option<String>,
    },
    LsRecursifReponse {
        fichiers: Vec<String>,
        erreur: Option<String>,
    },
}

/// Commande envoyée par le REPL à la boucle principale
/// pour exécuter un envoi raw (suspend la boucle le temps du transfert).
pub enum RawCommand {
    EnvoyerFichier {
        path: std::path::PathBuf,
        nom: String,
        reply_tx: tokio::sync::oneshot::Sender<Result<(), String>>,
    },
}

#[derive(Clone)]
pub struct SessionHandle {
    pub pair_pseudo: String,
    pub pair_discovery_id: DiscoveryId,
    pub pair_device_type: String,
    pub pair_account_id: AccountId,
    pub je_donne: Offres,
    pub il_donne: Offres,
    pub(crate) tx_msg: mpsc::Sender<Message>,
    pub transfert: Arc<Mutex<Option<TransfertEnCours>>>,
    pub cwd_distant: Arc<RwLock<String>>,
    pub annulations: Arc<Mutex<std::collections::HashMap<String, tokio_util::sync::CancellationToken>>>,
    pub pause_states: Arc<Mutex<std::collections::HashMap<String, Arc<PauseState>>>>,
    pub cmd_tx: mpsc::Sender<RawCommand>,
}

impl SessionHandle {
    pub fn clone_tx(&self) -> mpsc::Sender<Message> {
        self.tx_msg.clone()
    }
}

pub struct ServeurHandle {
    pub port: u16,
    jeton: CancellationToken,
    handle: JoinHandle<()>,
}

impl ServeurHandle {
    pub fn arreter(self) {
        self.jeton.cancel();
        self.handle.abort();
    }
}

pub fn demarrer(
    port: u16,
    compte: Arc<Compte>,
    ui_tx: mpsc::Sender<UiEvent>,
    session_active: Arc<RwLock<Option<SessionHandle>>>,
    config: TransfertConfig,
    connection_pending: Option<Arc<RwLock<HashMap<String, ConnectionPending>>>>,
) -> std::io::Result<ServeurHandle> {
    let identite = transport::generer_identite_tls()
    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    let tls_config = transport::config_serveur(&identite);

    let std_listener = std::net::TcpListener::bind(("0.0.0.0", port))?;
    std_listener.set_nonblocking(true)?;
    let port_effectif = std_listener.local_addr()?.port();

    let jeton = CancellationToken::new();
    let j = jeton.clone();
    let handle = tokio::spawn(async move {
        let listener = match TcpListener::from_std(std_listener) {
            Ok(l) => l,
                              Err(_) => return,
        };
        loop {
            tokio::select! {
                _ = j.cancelled() => break,
                              res = listener.accept() => {
                                  if let Ok((stream, addr)) = res {
                                      let cfg = tls_config.clone();
                                      let compte = compte.clone();
                                      let ui = ui_tx.clone();
                                      let active = session_active.clone();
                                      let config = config.clone();
                                      let cp = connection_pending.clone();
                                      tokio::spawn(gerer(stream, addr, cfg, compte, ui, active, config, cp));
                                  }
                              }
            }
        }
    });

    Ok(ServeurHandle {
        port: port_effectif,
       jeton,
       handle,
    })
}

async fn gerer(
    stream: TcpStream,
    addr: SocketAddr,
    config_tls: Arc<ServerConfig>,
    compte: Arc<Compte>,
    ui: mpsc::Sender<UiEvent>,
    session_active: Arc<RwLock<Option<SessionHandle>>>,
    config: TransfertConfig,
    connection_pending: Option<Arc<RwLock<HashMap<String, ConnectionPending>>>>,
) {
    transport::preparer_tcp(&stream);
    let acceptor = TlsAcceptor::from(config_tls);
    let tls = match acceptor.accept(stream).await {
        Ok(t) => t,
        Err(_) => return,
    };
    let (mut r, w) = tokio::io::split(tls);
    let w = Arc::new(tokio::sync::Mutex::new(w));

    // Lecture du Hello
    let (cert, pair_discovery, pair_pseudo, il_donne, intent_client) =
    match protocole::recevoir(&mut r).await {
        Ok(Message::Hello {
            cert,
            discovery_id,
            pseudo,
            je_donne,
            intent,
        }) => (cert, discovery_id, pseudo, je_donne, intent),
        _ => return,
    };

    if verification::verifier_certificat(&cert).is_err() {
        let mut wg = w.lock().await;
        let _ = protocole::envoyer(&mut *wg, &Message::Bye).await;
        return;
    }

    // Refus si session active ET pas d'intent
    if session_active.read().await.is_some() && intent_client.is_none() {
        let mut wg = w.lock().await;
        let _ = protocole::envoyer(&mut *wg, &Message::Bye).await;
        return;
    }

    // ═══ Demande d'autorisation ═══
    if let Some(cp_shared) = connection_pending {
        let intent_key = intent_client.clone().unwrap_or_else(|| "connect".into());
        let pair_key = format!("{}:{}", pair_discovery.hex(), intent_key);
        let (decision_tx, decision_rx) = tokio::sync::oneshot::channel::<bool>();

        {
            let mut g = cp_shared.write().await;
            if g.contains_key(&pair_key) {
                let mut wg = w.lock().await;
                let _ = protocole::envoyer(&mut *wg, &Message::Bye).await;
                return;
            }
            g.insert(pair_key.clone(), ConnectionPending { decision_tx });
        }

        let _ = ui
        .send(UiEvent::ConnectionRequest {
            pair_pseudo: pair_pseudo.clone(),
              pair_discovery_id: pair_discovery,
              adresse: addr,
              intent: intent_client.clone(),
        })
        .await;

        let decision = decision_rx.await;

        {
            let mut g = cp_shared.write().await;
            g.remove(&pair_key);
        }

        if !matches!(decision, Ok(true)) {
            let mut wg = w.lock().await;
            let _ = protocole::envoyer(&mut *wg, &Message::Bye).await;
            return;
        }
    }

    // ═══ Si session déjà active : ajouter permission + fermer ═══
    {
        let mut session_g = session_active.write().await;
        if let Some(existing) = session_g.as_mut() {
            match intent_client.as_deref() {
                Some("transfert") => existing.je_donne.transfert = true,
                Some("periph") => existing.je_donne.nas = true,
                _ => {}
            }
            let offres = existing.je_donne;
            let tx = existing.clone_tx();
            drop(session_g);

            let mut wg = w.lock().await;
            let _ = protocole::envoyer(
                &mut *wg,
                &Message::Accueil {
                    pseudo: compte.pseudo.clone(),
                                       discovery_id: compte.discovery_id,
                                       je_donne: offres,
                                       device_type: crate::identite::DeviceType::detecter().label().to_string(),
                },
            )
            .await;
            let _ = tx.send(Message::PermUpdate { je_donne: offres }).await;
            let _ = protocole::envoyer(&mut *wg, &Message::Bye).await;
            return;
        }
    }

    // Chat + Transfert auto-accordés ; NAS seulement si intent=periph
    let mut je_donne = Offres::default();
    je_donne.transfert = true;
    if intent_client.as_deref() == Some("periph") {
        je_donne.nas = true;
    }

    {
        let mut wg = w.lock().await;
        let _ = protocole::envoyer(
            &mut *wg,
            &Message::Accueil {
                pseudo: compte.pseudo.clone(),
                                   discovery_id: compte.discovery_id,
                                   je_donne,
                                   device_type: crate::identite::DeviceType::detecter().label().to_string(),
            },
        )
        .await;
    }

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
    // Writer disk (pipelining fallback bincode)
    let (disk_tx, mut disk_rx) =
    mpsc::channel::<Message>(config.capacites.pipelining_depth.max(1));
    {
        let transfert_shared_w = transfert_shared.clone();
        let ui_w = ui.clone();
        let pair_pseudo_w = pair_pseudo.clone();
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
                                pair_pseudo: pair_pseudo_w.clone(),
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
                                        pair_pseudo: pair_pseudo_w.clone(),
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
                                    let _ =
                                    ui_w.send(UiEvent::ErreurFichier { message: e }).await;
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
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<RawCommand>(4);

    let handle = SessionHandle {
        pair_pseudo: pair_pseudo.clone(),
        pair_discovery_id: pair_discovery,
        pair_device_type: cert.device_type.label().to_string(),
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
    *session_active.write().await = Some(handle);

    let _ = ui
    .send(UiEvent::SessionOuverte {
        pair_pseudo: pair_pseudo.clone(),
          pair_discovery_id: pair_discovery,
          pair_device_type: cert.device_type.label().to_string(),
          je_donne,
          il_donne,
    })
    .await;

    #[derive(Debug)]
    enum BoucleAction {
        Continuer,
        Raw { nom: String, taille: u64, hash: String },
        Quitter,
    }

    // ═══ Boucle principale ═══
    loop {
        let action = tokio::select! {
            Some(cmd) = cmd_rx.recv() => {
                match cmd {
                    RawCommand::EnvoyerFichier { path, nom, reply_tx } => {
                        let mut wg = w.lock().await;
                        let res = fichiers::envoyer_fichier_raw_v2(
                            &path, &nom, &mut *wg, &mut r, &ui, &pair_pseudo
                        ).await;
                        let _ = reply_tx.send(res);
                    }
                }
                BoucleAction::Continuer
            }
            res = protocole::recevoir(&mut r) => {
                match res {
                    Ok(Message::FichierDemande { sens, nom, taille, hash, .. })
                    if sens == "envoi" =>
                    {
                        // On sort du select! pour prendre r et w en exclusif
                        BoucleAction::Raw { nom, taille, hash }
                    }
                    Ok(Message::Texte { contenu, id }) => {
                        let _ = ui.send(UiEvent::Texte {
                            pair_pseudo: pair_pseudo.clone(),
                                        contenu,
                                        id,
                        }).await;
                        BoucleAction::Continuer
                    }
                    Ok(Message::SupprimerTexte { id }) => {
                        let _ = ui.send(UiEvent::TexteSupprime {
                            pair_pseudo: pair_pseudo.clone(),
                                        id,
                        }).await;
                        BoucleAction::Continuer
                    }
                    Ok(Message::PermUpdate { je_donne: new_il }) => {
                        if let Some(s) = session_active.write().await.as_mut() {
                            s.il_donne = new_il;
                        }
                        let _ = ui.send(UiEvent::PermUpdate {
                            pair_pseudo: pair_pseudo.clone(),
                                        il_donne: new_il,
                        }).await;
                        BoucleAction::Continuer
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
                                    Ok(entries) => {
                                        let chemin_affiche = if chemin.is_empty() {
                                            cwd.clone()
                                        } else {
                                            chemin.clone()
                                        };
                                        Message::LsReponse {
                                            entrees: entries,
                                            erreur: None,
                                            chemin: chemin_affiche,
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
                        };
                        let _ = tx_msg.send(reponse).await;
                        BoucleAction::Continuer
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
                            let cwd = cwd_distant.read().await.clone();
                            let racine = config.racine_nas.clone();
                            let chemin_c = chemin_distant.clone();
                            let nom_c = nom.clone();
                            let tx_c = tx_msg.clone();
                            let ui_c = ui.clone();
                            let pseudo_c = pair_pseudo.clone();
                            tokio::spawn(async move {
                                if let Err(e) = crate::client::servir_get(
                                    &racine, &cwd, &chemin_c, &nom_c,
                                    &tx_c, &ui_c, &pseudo_c,
                                ).await {
                                    let _ = tx_c.send(Message::Erreur { message: e }).await;
                                }
                            });
                        }
                        BoucleAction::Continuer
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
                            pair_pseudo: pair_pseudo.clone(),
                                        nom,
                        }).await;
                        BoucleAction::Continuer
                    }
                    Ok(Message::PauseFichier { nom }) => {
                        let _ = ui.send(UiEvent::FichierEnPause {
                            pair_pseudo: pair_pseudo.clone(),
                                        nom,
                        }).await;
                        BoucleAction::Continuer
                    }
                    Ok(Message::ReprendreFichier { nom }) => {
                        let _ = ui.send(UiEvent::FichierRepris {
                            pair_pseudo: pair_pseudo.clone(),
                                        nom,
                        }).await;
                        BoucleAction::Continuer
                    }
                    Ok(msg @ Message::FichierChunk { .. }) => {
                        let _ = disk_tx.send(msg).await;
                        BoucleAction::Continuer
                    }
                    Ok(msg @ Message::FichierFin { .. }) => {
                        let _ = disk_tx.send(msg).await;
                        BoucleAction::Continuer
                    }
                    Ok(Message::LsReponse { entrees, erreur, chemin }) => {
                        if let Some(e) = erreur {
                            let _ = ui.send(UiEvent::ErreurFichier { message: e }).await;
                        } else {
                            let _ = ui.send(UiEvent::ListeRecue {
                                pair_pseudo: pair_pseudo.clone(),
                                            entrees,
                                            chemin,
                            }).await;
                        }
                        BoucleAction::Continuer
                    }
                    Ok(Message::Erreur { message }) => {
                        let _ = ui.send(UiEvent::ErreurFichier { message }).await;
                        BoucleAction::Continuer
                    }
                    Ok(Message::GetDossierDemande { chemin }) => {
                        let je_donne = session_active.read().await
                        .as_ref().map(|s| s.je_donne).unwrap_or_default();
                        if !je_donne.nas {
                            let _ = tx_msg.send(Message::Erreur {
                                message: "NAS non accordé".into(),
                            }).await;
                        } else {
                            let cwd = cwd_distant.read().await.clone();
                            let racine = config.racine_nas.clone();
                            let tx_c = tx_msg.clone();
                            let ui_c = ui.clone();
                            let pseudo_c = pair_pseudo.clone();
                            tokio::spawn(async move {
                                if let Err(e) = crate::client::servir_get_dossier(
                                    &racine, &cwd, &chemin, &tx_c, &ui_c, &pseudo_c,
                                ).await {
                                    let _ = tx_c.send(Message::Erreur { message: e }).await;
                                }
                            });
                        }
                        BoucleAction::Continuer
                    }
                    Ok(Message::FsOpReponse { ok, message, sortie }) => {
                        let _ = ui.send(UiEvent::FsOpReponse { ok, message, sortie }).await;
                        BoucleAction::Continuer
                    }
                    Ok(Message::LsRecursifReponse { fichiers, erreur }) => {
                        let _ = ui.send(UiEvent::LsRecursifReponse { fichiers, erreur }).await;
                        BoucleAction::Continuer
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
                        BoucleAction::Continuer
                    }
                    Ok(Message::Bye) => { eprintln!("[SRV] BREAK: Bye reçu"); BoucleAction::Quitter }, Err(e) => { eprintln!("[SRV] BREAK: Err = {:?}", e); BoucleAction::Quitter },
                    _ => BoucleAction::Continuer,
                }
            }
        };

        match action {
            BoucleAction::Continuer => {}
            BoucleAction::Quitter => break,
            BoucleAction::Raw { nom, taille, hash } => {
                if !fichiers::assainir_relatif(&nom).is_ok() {
                    let _ = tx_msg.send(Message::Erreur {
                        message: format!("chemin reçu invalide : {nom}"),
                    }).await;
                    continue;
                }
                let destination = fichiers::unique_dest(&config.dossier_transferts, &nom);
                let token = tokio_util::sync::CancellationToken::new();
                let pause = Arc::new(PauseState::new());
                // Enregistrer le token pour annulation
                if let Some(s) = session_active.read().await.as_ref() {
                    s.annulations.lock().await.insert(nom.clone(), token.clone());
                    s.pause_states.lock().await.insert(nom.clone(), pause.clone());
                }
                let mut wg = w.lock().await;
                let res = fichiers::recevoir_fichier_raw(
                    &mut r, &mut *wg,
                    &nom, taille, &hash, &destination,
                    &ui, &pair_pseudo, &tx_msg,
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

    *session_active.write().await = None;
    // Fermeture propre : la boucle principale a le dernier mot
    {
        let mut wg = w.lock().await;
        let _ = wg.shutdown().await;
    }
    let _ = ui
    .send(UiEvent::SessionFermee {
        pair_pseudo,
        raison: "session terminée".into(),
    })
    .await;
}
