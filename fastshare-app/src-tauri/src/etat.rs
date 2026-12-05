//! État partagé de l'application Tauri (mono-session pour v1.0).

use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};

use transfert_core::identite::{Appareil, Compte};
use transfert_core::serveur::{ConnectionPending, ServeurHandle, SessionHandle, TransfertConfig, UiEvent};
use transfert_core::visibilite::{Pair, VisibiliteHandle};

pub struct EtatApp {
    pub compte: RwLock<Option<Arc<Compte>>>,
    pub appareil: RwLock<Option<Arc<Appareil>>>,
    pub serveur: RwLock<Option<ServeurHandle>>,
    pub visibilite: RwLock<Option<VisibiliteHandle>>,
    pub session_active: Arc<RwLock<Option<SessionHandle>>>,
    pub sessions: Arc<RwLock<HashMap<String, SessionHandle>>>,  // NOUVEAU : indexé par discovery_id hex
    pub pairs: RwLock<Vec<Pair>>,
    pub ui_tx: mpsc::Sender<UiEvent>,
    pub config: TransfertConfig,
    pub connection_pending: Arc<RwLock<HashMap<String, ConnectionPending>>>,
}

impl EtatApp {
    pub fn nouveau(ui_tx: mpsc::Sender<UiEvent>) -> Self {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        let racine_nas = std::path::PathBuf::from(&home);
        let dossier_transferts = std::path::PathBuf::from(&home)
            .join("Téléchargements")
            .join("FastShare");

        let capacites = transfert_core::capacites::Capacites::charger_ou_benchmark(&dossier_transferts);
        let config = TransfertConfig {
            racine_nas,
            dossier_transferts,
            capacites,
        };

        Self {
            compte: RwLock::new(None),
            appareil: RwLock::new(None),
            serveur: RwLock::new(None),
            visibilite: RwLock::new(None),
            session_active: Arc::new(RwLock::new(None)),
            sessions: Arc::new(RwLock::new(HashMap::new())),
            pairs: RwLock::new(Vec::new()),
            ui_tx,
            config,
            connection_pending: Arc::new(RwLock::new(HashMap::new())),
        }
    }
}

// ═══════════════════════════════════════════════════════════
// Helpers multi-session
// (utilisés par les commandes adaptées progressivement)
// ═══════════════════════════════════════════════════════════

#[allow(dead_code)]
impl EtatApp {
    /// Récupère la session si UNE SEULE est active (mode mono-session, backward-compat).
    pub async fn session_unique(&self) -> Option<SessionHandle> {
        let g = self.sessions.read().await;
        if g.len() == 1 {
            g.values().next().cloned()
        } else {
            None
        }
    }

    /// Récupère une session par discovery_id hex.
    pub async fn session_par_id(&self, pair_id: &str) -> Option<SessionHandle> {
        self.sessions.read().await.get(pair_id).cloned()
    }

    /// Résout une session : par id si fourni, sinon unique (backward-compat).
    pub async fn resoudre_session(&self, pair_id: Option<&str>) -> Option<SessionHandle> {
        eprintln!("[debug] resoudre_session: demandé = {:?}", pair_id);
        let g = self.sessions.read().await;
        let keys: Vec<&String> = g.keys().collect();
        eprintln!("[debug] sessions actuelles en mémoire : {:?}", keys);

        match pair_id {
            Some(id) if !id.is_empty() => {
                // 1. ID exact
                if let Some(h) = g.get(id) {
                    eprintln!("[debug] ✅ trouvé par ID exact");
                    return Some(h.clone());
                }
                // 2. Préfixe
                if let Some((k, v)) = g.iter().find(|(k, _)| k.starts_with(id)) {
                    eprintln!("[debug] ✅ trouvé par préfixe : {}", k);
                    return Some(v.clone());
                }
                eprintln!("[debug] ❌ PAS TROUVÉ pour {:?}", id);
                None
            },
            _ => {
                eprintln!("[debug] pas d'id fourni, mode unique");
                if g.len() == 1 {
                    g.values().next().cloned()
                } else {
                    eprintln!("[debug] ❌ session_unique impossible car {} sessions", g.len());
                    None
                }
            },
        }
    }

    /// Ajoute/remplace une session.
    pub async fn ajouter_session(&self, handle: SessionHandle) {
        self.sessions.write().await.insert(handle.pair_discovery_id.hex(), handle);
    }

    /// Retire une session.
    pub async fn retirer_session(&self, pair_id: &str) -> Option<SessionHandle> {
        self.sessions.write().await.remove(pair_id)
    }

    /// Retourne toutes les sessions actives (discovery_id hex + pseudo).
    pub async fn lister_sessions(&self) -> Vec<(String, String)> {
        self.sessions.read().await
            .iter()
            .map(|(k, v)| (k.clone(), v.pair_pseudo.clone()))
            .collect()
    }
}

