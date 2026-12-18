//! Serveur TLS V4. Gère sessions, fichiers, NAS complet.
//!
//! Changements V4 :
//! - `Message::Hello` porte `session_id`, `intent: Intent`, `nonce`,
//!   `signature` — vérifiés par `verification::verifier_hello_complet`.
//! - `PairsStore::autoriser` refuse les comptes inconnus **avant** toute
//!   décision UI (modèle « inconnu par défaut »).
//! - `Message::Accueil` renvoie `session_id` (confirmé tel quel).
//! - `transfer_id: TransferId` partout (corrélation robuste).
//! - `chunk_size` lu depuis `config.capacites.chunk_size`.
//! - `DiscoveryId` supprimé (cf. `ids.rs`).
//!
//! ## Nettoyage V4 (ce fichier)
//!
//! - `ConnectionPending`, `RawCommand`, `SessionHandle` (de ce module) et
//!   les helpers `lire_*` ont été **supprimés**. Le seul `SessionHandle`
//!   est `session::SessionHandle` ; les commandes passent par
//!   `SessionCommand` (cf. `session.rs`).
//! - `TransfertConfig` porte désormais `pairs: Arc<PairsStore>` (BD par
//!   paire, cf. `pairs.rs`), nécessaire à `session::spawn`.
//! - Le flux de décision UI (`UiEvent::ConnectionRequest` + `oneshot`)
//!   n'est **pas** encore câblé. `ConnectionRequest` reste défini pour
//!   compatibilité avec les binaires (Tauri/CLI) mais n'est jamais émis
//!   tant que `manager::accepter_serveur` refuse par défaut. À câbler
//!   dans `manager.rs` quand le flux interactif sera voulu.

use rustls::ServerConfig;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::capacites::Capacites;
use crate::etat::Etat;
use crate::fichiers::Entree;
use crate::manager::SessionManager;
use crate::identite::Compte;
use crate::ids::{AccountId, DeviceId, Intent};
use crate::offres::Offres;
use crate::pairs::PairsStore;
use crate::nas::NasExposure;

/// Décision utilisateur en attente pour une paire inconnue.
///
/// Le serveur émet `UiEvent::ConnectionRequest`, puis attend
/// `decision_tx.send(true|false)` (avec timeout). Le REPL appelle
/// `SessionManager::repondre_pending` sur `accept`/`reject`.
pub struct ConnectionPending {
    pub decision_tx: tokio::sync::oneshot::Sender<bool>,
}

/// État de pause pour un transfert (utilisé par la boucle raw).
/// `wait_if_paused` utilise un `Notify` avec boucle « notifier avant
/// tester » pour éviter la race entre `load` et `notified().await`.
pub struct PauseState {
    en_pause: std::sync::atomic::AtomicBool,
    notify: tokio::sync::Notify,
}

impl PauseState {
    pub fn new() -> Self {
        Self {
            en_pause: std::sync::atomic::AtomicBool::new(false),
            notify: tokio::sync::Notify::new(),
        }
    }
    pub fn pause(&self) {
        self.en_pause
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn resume(&self) {
        self.en_pause
            .store(false, std::sync::atomic::Ordering::Relaxed);
        self.notify.notify_waiters();
    }
    pub async fn wait_if_paused(&self) {
        loop {
            let notified = self.notify.notified();
            if !self.en_pause.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            notified.await;
        }
    }
}

/// Configuration partagée par toutes les sessions d'un processus.
///
/// `pairs` est la BD par paire du **compte local** (cf. `pairs.rs`) :
/// elle est utilisée par l'acteur de session pour lire les permissions
/// accordées et écrire l'historique des transferts.
#[derive(Clone)]
pub struct TransfertConfig {
    pub racine_nas: PathBuf,
    pub dossier_transferts: PathBuf,
    pub capacites: Capacites,
    /// BD partagée du compte (sessions, transferts, pendings, journal).
    pub etat: Arc<Etat>,
    /// BD par paire du compte local (`comptes/<hex8>/pairs/`).
    pub pairs: Arc<PairsStore>,
    /// Règles d'exposition NAS (visibilité + éléments exposés). Filtrage réel.
    pub nas_exposure: Arc<tokio::sync::RwLock<NasExposure>>,
}

#[derive(Debug, Clone)]
pub enum UiEvent {
    /// Demande de connexion entrante pour une paire inconnue.
    ///
    /// **Pas encore émis** : `manager::accepter_serveur` refuse par défaut
    /// les paires inconnues (politique V4). Ce variant est conservé pour
    /// que les binaires (Tauri/CLI) puissent le traiter quand le flux
    /// interactif sera câblé (ajout d'un `oneshot::Sender<bool>` dans
    /// `SessionManager` + attente de décision avec timeout).
    ConnectionRequest {
        pair_pseudo: String,
        pair_account_id: AccountId,
        pair_device_id: DeviceId,
        adresse: std::net::SocketAddr,
        intent: Intent,
    },
    SessionOuverte {
        pair_pseudo: String,
        pair_account_id: AccountId,
        pair_device_id: DeviceId,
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
        /// DeviceId stable de la paire (pour que le frontend sache quelle
        /// session est fermée, même si le SessionId a changé).
        pair_device_id: crate::ids::DeviceId,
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
    appareil: Arc<crate::identite::Appareil>,
    manager: Arc<SessionManager>,
    config: TransfertConfig,
) -> std::io::Result<ServeurHandle> {
    let _ = &config; // le manager porte déjà sa config ; gardé pour l'API
    let identite = crate::transport::generer_identite_tls()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    let tls_config = crate::transport::config_serveur(&identite);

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
                        let appareil = appareil.clone();
                        let manager = manager.clone();
                        crate::runtime_session::spawn(gerer(stream, addr, cfg, compte, appareil, manager));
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

#[allow(clippy::too_many_arguments)]
async fn gerer(
    stream: TcpStream,
    addr: SocketAddr,
    config_tls: Arc<ServerConfig>,
    compte: Arc<Compte>,
    appareil: Arc<crate::identite::Appareil>,
    manager: Arc<SessionManager>,
) {
    match manager
        .accepter_serveur(stream, addr, config_tls, &compte, &appareil)
        .await
    {
        Ok(_handle) => {
            eprintln!("[SRV] session acceptée pour {}", addr);
        }
        Err(e) => {
            eprintln!("[SRV] échec acceptation : {e}");
        }
    }
}
