//! Gestionnaire de sessions.
//!
//! Politique d'autorisation (V4) :
//!
//! - **Serveur** (`accepter_serveur`) : paire inconnue → flux interactif.
//!   Le serveur émet `UiEvent::ConnectionRequest` et attend une décision
//!   (`accept`/`reject`, timeout 30 s). C'est **lui** qui a le droit
//!   d'accepter ou de refuser un correspondant entrant.
//!
//! - **Client** (`ouvrir_client`) : le client a **initié** la connexion
//!   (généralement après un scan qui lui a donné `account_id`/`device_id`
//!   du serveur). Il vérifie la signature de l'`Accueil` (preuve que le
//!   serveur possède bien la clé privée de l'appareil annoncé), puis
//!   **ajoute automatiquement** la paire si elle est inconnue (TOFU).
//!   Pas de flux interactif côté client : il a déjà manifesté son
//!   intention en initiant, et la crypto garantit l'identité du serveur.
//!
//! Cette asymétrie est volontaire : c'est le modèle client-serveur
//! classique (le serveur décide, le client initie et vérifie).

use std::collections::HashMap;
use std::sync::Arc;

use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::sync::{oneshot, Mutex, RwLock};
use tokio_rustls::TlsConnector;

use crate::etat::Etat;
use crate::identite::{Appareil, Compte, DeviceType};
use crate::ids::{AccountId, DeviceId, Intent, PendingKey, SessionId};
use crate::offres::Offres;
use crate::pairs::{PairEntry, PairsStore};
use crate::protocole::{self, Message};
use crate::serveur::{ConnectionPending, TransfertConfig, UiEvent};
use crate::session::{self, Role, SessionHandle, SessionInfo};
use crate::transport;
use crate::verification;

/// Timeout d'attente d'une décision utilisateur côté serveur (30 s).
const TIMEOUT_DECISION: std::time::Duration = std::time::Duration::from_secs(30);

pub struct SessionManager {
    etat: Arc<Etat>,
    config: TransfertConfig,
    ui_tx: tokio::sync::mpsc::Sender<UiEvent>,
    pairs: Arc<PairsStore>,
    sessions: Arc<RwLock<HashMap<SessionId, SessionHandle>>>,
    pending: Arc<Mutex<HashMap<PendingKey, ConnectionPending>>>,
}

impl SessionManager {
    pub fn nouveau(
        etat: Arc<Etat>,
        config: TransfertConfig,
        ui_tx: tokio::sync::mpsc::Sender<UiEvent>,
        pairs: Arc<PairsStore>,
    ) -> Self {
        Self {
            etat,
            config,
            ui_tx,
            pairs,
            sessions: Arc::new(RwLock::new(HashMap::new())),
            pending: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn sessions(&self) -> Vec<SessionHandle> {
        self.sessions.read().await.values().cloned().collect()
    }

    pub async fn resoudre(&self, prefix: &str) -> Option<SessionHandle> {
        if prefix.is_empty() {
            let g = self.sessions.read().await;
            return g.values().next().cloned();
        }

        let g = self.sessions.read().await;

        // 1. SessionId complet (32 chars hex)
        if let Some(sid) = SessionId::depuis_hex(prefix) {
            if let Some(h) = g.get(&sid) {
                return Some(h.clone());
            }
        }

        // 2. PRIORITE : match par pair_device_id (ce que le frontend envoie)
        if let Some(h) = g
            .values()
            .find(|h| h.pair_device_id.hex().starts_with(prefix))
        {
            return Some(h.clone());
        }

        // 3. Match par pair_account_id
        if let Some(h) = g
            .values()
            .find(|h| h.pair_account_id.hex().starts_with(prefix))
        {
            return Some(h.clone());
        }

        // 4. Match par pseudo (fallback)
        if let Some(h) = g.values().find(|h| h.pair_pseudo == prefix) {
            return Some(h.clone());
        }

        // 5. Prefixe de SessionId (fallback)
        g.iter()
            .find(|(sid, _)| sid.hex().starts_with(prefix))
            .map(|(_, h)| h.clone())
    }

    pub async fn fermer(&self, session_id: &SessionId) -> Result<(), String> {
        let handle = {
            let mut g = self.sessions.write().await;
            g.remove(session_id)
        };
        if let Some(h) = handle {
            let _ = h.fermer().await;
        }
        Ok(())
    }

    /// Répond à une demande de connexion en attente (côté **serveur**
    /// uniquement). Le client n'utilise pas ce flux.
    pub async fn repondre_pending(&self, key: &PendingKey, accepte: bool) -> bool {
        let mut g = self.pending.lock().await;
        if let Some(p) = g.remove(key) {
            let _ = p.decision_tx.send(accepte);
            true
        } else {
            false
        }
    }

    pub async fn pending_existe(&self, key: &PendingKey) -> bool {
        self.pending.lock().await.contains_key(key)
    }

    /// Demande une décision utilisateur pour une paire inconnue (côté
    /// **serveur**). Émet `ConnectionRequest`, attend `repondre_pending`
    /// ou timeout.
    async fn demander_decision(
        &self,
        pair_pseudo: &str,
        pair_account_id: AccountId,
        pair_device_id: DeviceId,
        adresse: std::net::SocketAddr,
        intent: Intent,
    ) -> bool {
        let key = PendingKey::nouveau(pair_account_id, pair_device_id, intent);
        let (tx, rx) = oneshot::channel::<bool>();
        {
            let mut g = self.pending.lock().await;
            g.insert(key, ConnectionPending { decision_tx: tx });
        }
        let _ = self
            .ui_tx
            .send(UiEvent::ConnectionRequest {
                pair_pseudo: pair_pseudo.to_string(),
                pair_account_id,
                pair_device_id,
                adresse,
                intent,
            })
            .await;

        let accepte = match tokio::time::timeout(TIMEOUT_DECISION, rx).await {
            Ok(Ok(v)) => v,
            Ok(Err(_)) => false,
            Err(_) => {
                eprintln!("[MGR] timeout décision pour {}", pair_pseudo);
                false
            }
        };
        let _ = self.pending.lock().await.remove(&key);
        accepte
    }

    /// Ajoute une paire inconnue avec les permissions par défaut.
    async fn ajouter_paire_par_defaut(
        &self,
        pair_account_id: AccountId,
        pair_pseudo: &str,
    ) -> Result<PairEntry, String> {
        let entry = PairEntry {
            account_id: pair_account_id,
            pseudo: pair_pseudo.to_string(),
            je_donne_nas: true,
            je_donne_transfert: true,
            ajoute_le: crate::pairs::maintenant_epoch_str(),
            devices: vec![],
        };
        self.pairs.ajouter(entry.clone()).await?;
        Ok(entry)
    }

    // ════════════════════════════════════════════════════════════
    // Client : ouverture d'une session sortante (TOFU, pas de demande)
    // ════════════════════════════════════════════════════════════

    pub async fn ouvrir_client(
        &self,
        addr: std::net::SocketAddr,
        compte: &Compte,
        appareil: &Appareil,
        intent: Intent,
    ) -> Result<SessionHandle, String> {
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
        let domaine = rustls::pki_types::ServerName::try_from("transfert.local".to_string())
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

        let accueil = match protocole::recevoir(&mut r).await {
            Ok(Message::Accueil {
                pseudo,
                session_id: sid,
                je_donne: il_donne,
                device_type,
                cert,
                nonce_client,
                signature,
            }) => {
                if sid != session_id {
                    return Err("session_id non confirmé".into());
                }
                if nonce_client != nonce {
                    return Err("nonce_client ne correspond pas au Hello".into());
                }
                let (pair_account_id, pair_device_id) =
                    verification::verifier_hello_reply_complet(
                        &cert,
                        session_id,
                        &nonce,
                        &pseudo,
                        &device_type,
                        &signature,
                    )
                    .map_err(|e| format!("Accueil invalide : {e}"))?;
                (pseudo, il_donne, device_type, pair_account_id, pair_device_id)
            }
            Ok(Message::Bye) => return Err("refusé par le serveur".into()),
            Ok(other) => return Err(format!("réponse inattendue : {other:?}")),
            Err(e) => return Err(format!("Accueil : {e}")),
        };
        let (pair_pseudo, il_donne, pair_device_type, pair_account_id, pair_device_id) = accueil;

        // ═══ TOFU côté client : pas de demande interactive ═══
        //
        // Le client a initié la connexion (après scan). Il a vérifié la
        // signature de l'`Accueil` : il sait que le serveur possède bien
        // la clé privée de l'appareil annoncé. Il ajoute donc la paire
        // automatiquement si elle est inconnue.
        let entry: PairEntry = match self.pairs.autoriser(&pair_account_id, pair_device_id).await {
            Some(e) => e,
            None => {
                eprintln!(
                    "[CLI] nouvelle paire ajoutée (TOFU) : {} ({})",
                    pair_pseudo,
                    pair_account_id.hex_court()
                );
                self.ajouter_paire_par_defaut(pair_account_id, &pair_pseudo)
                    .await
                    .map_err(|e| format!("ajout paire : {e}"))?
            }
        };

        self.pairs
            .enregistrer_appareil(&pair_account_id, pair_device_id, pair_device_type.clone())
            .await;

        let je_donne = Offres {
            nas: entry.je_donne_nas,
            transfert: entry.je_donne_transfert,
        };

        let info = SessionInfo {
            session_id,
            pair_account_id,
            pair_device_id,
            pair_pseudo,
            pair_device_type,
            je_donne,
            il_donne,
        };
        let handle = session::spawn(
            r,
            w,
            info,
            Role::Client,
            self.etat.clone(),
            self.config.clone(),
            self.pairs.clone(),
            self.ui_tx.clone(),
        )
        .await?;

        self.sessions
            .write()
            .await
            .insert(handle.session_id, handle.clone());
        Ok(handle)
    }

    // ════════════════════════════════════════════════════════════
    // Serveur : acceptation d'une session entrante (flux interactif)
    // ════════════════════════════════════════════════════════════

    pub async fn accepter_serveur(
        &self,
        stream: TcpStream,
        addr: std::net::SocketAddr,
        config_tls: Arc<rustls::ServerConfig>,
        compte: &Compte,
        appareil: &Appareil,
    ) -> Result<SessionHandle, String> {
        transport::preparer_tcp(&stream);
        let acceptor = tokio_rustls::TlsAcceptor::from(config_tls);
        let tls = acceptor
            .accept(stream)
            .await
            .map_err(|e| format!("TLS : {e}"))?;
        let (mut r, mut w) = tokio::io::split(tls);

        let (cert_client, session_id, pair_pseudo, il_donne, intent_client, nonce_client, signature) =
            match protocole::recevoir(&mut r).await {
                Ok(Message::Hello {
                    cert,
                    session_id,
                    pseudo,
                    je_donne,
                    intent,
                    nonce,
                    signature,
                }) => (cert, session_id, pseudo, je_donne, intent, nonce, signature),
                _ => return Err("Hello invalide".into()),
            };

        let (pair_account_id, pair_device_id) = verification::verifier_hello_complet(
            &cert_client,
            session_id,
            &pair_pseudo,
            intent_client,
            &nonce_client,
            &signature,
        )
        .map_err(|e| {
            eprintln!("[SRV] Hello invalide : {e}");
            format!("Hello : {e}")
        })?;

        // ═══ Autorisation : flux interactif (côté serveur) ═══
        let entry: PairEntry = match self.pairs.autoriser(&pair_account_id, pair_device_id).await {
            Some(e) => e,
            None => {
                let accepte = self
                    .demander_decision(
                        &pair_pseudo,
                        pair_account_id,
                        pair_device_id,
                        addr,
                        intent_client,
                    )
                    .await;
                if !accepte {
                    eprintln!(
                        "[SRV] paire refusée : {} ({})",
                        pair_pseudo,
                        pair_account_id.hex_court()
                    );
                    let _ = protocole::envoyer(&mut w, &Message::Bye).await;
                    let _ = w.flush().await;
                    let _ = w.shutdown().await;
                    return Err("paire refusée par l'utilisateur".into());
                }
                match self
                    .ajouter_paire_par_defaut(pair_account_id, &pair_pseudo)
                    .await
                {
                    Ok(e) => e,
                    Err(e) => {
                        let _ = protocole::envoyer(&mut w, &Message::Bye).await;
                        let _ = w.flush().await;
                        let _ = w.shutdown().await;
                        return Err(format!("ajout paire : {e}"));
                    }
                }
            }
        };

        self.pairs
            .enregistrer_appareil(
                &pair_account_id,
                pair_device_id,
                cert_client.device_type.label().to_string(),
            )
            .await;

        let je_donne = Offres {
            nas: entry.je_donne_nas,
            transfert: entry.je_donne_transfert,
        };

        let device_type_serveur = DeviceType::detecter().label().to_string();
        let signature_reply = compte.signer_hello_reply(
            appareil,
            session_id,
            &nonce_client,
            &compte.pseudo,
            &device_type_serveur,
        );
        protocole::envoyer(
            &mut w,
            &Message::Accueil {
                pseudo: compte.pseudo.clone(),
                session_id,
                je_donne,
                device_type: device_type_serveur,
                cert: appareil.certificat.clone(),
                nonce_client,
                signature: signature_reply,
            },
        )
        .await
        .map_err(|e| e.to_string())?;
        let _ = w.flush().await;

        let info = SessionInfo {
            session_id,
            pair_account_id,
            pair_device_id,
            pair_pseudo,
            pair_device_type: cert_client.device_type.label().to_string(),
            je_donne,
            il_donne,
        };
        let handle = session::spawn(
            r,
            w,
            info,
            Role::Serveur,
            self.etat.clone(),
            self.config.clone(),
            self.pairs.clone(),
            self.ui_tx.clone(),
        )
        .await?;

        self.sessions
            .write()
            .await
            .insert(handle.session_id, handle.clone());
        Ok(handle)
    }
}
