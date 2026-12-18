//! État partagé de l'application Tauri.
//!
//! `EtatApp` est managé par Tauri (`app.manage(etat)`). Il contient :
//! - le compte et l'appareil chargés,
//! - le `SessionManager` (source de vérité des sessions),
//! - la `TransfertConfig` (racine NAS, dossier transferts, capacités, BD),
//! - les handles du serveur et de la visibilité,
//! - les paires détectées par le dernier scan,
//! - le canal `ui_tx` vers le pont d'événements.
//!
//! **Source de vérité unique** : `config.pairs` est la BD par paire du
//! compte. Il n'y a **pas** de `pairs_store` séparé dans `EtatApp` :
//! les commandes qui ont besoin du `PairsStore` passent par
//! `config.pairs` (déjà un `Arc<PairsStore>`).

use std::sync::Arc;

use tokio::sync::{mpsc, RwLock};

use fastshare_core::identite::{Appareil, Compte};
use fastshare_core::manager::SessionManager;
use fastshare_core::serveur::{ServeurHandle, TransfertConfig, UiEvent};
use fastshare_core::visibilite::{Pair, VisibiliteHandle};
use fastshare_core::nas::NasExposure;

use crate::erreurs::{AppError, AppResult};

pub struct EtatApp {
    pub compte: RwLock<Option<Arc<Compte>>>,
    pub appareil: RwLock<Option<Arc<Appareil>>>,
    pub serveur: RwLock<Option<ServeurHandle>>,
    pub visibilite: RwLock<Option<VisibiliteHandle>>,
    pub manager: RwLock<Option<Arc<SessionManager>>>,
    pub config: RwLock<Option<TransfertConfig>>,
    pub pairs: RwLock<Vec<Pair>>,
    pub ui_tx: mpsc::Sender<UiEvent>,
}

impl EtatApp {
    pub fn nouveau(ui_tx: mpsc::Sender<UiEvent>) -> Self {
        Self {
            compte: RwLock::new(None),
            appareil: RwLock::new(None),
            serveur: RwLock::new(None),
            visibilite: RwLock::new(None),
            manager: RwLock::new(None),
            config: RwLock::new(None),
            pairs: RwLock::new(Vec::new()),
            ui_tx,
        }
    }

    /// Initialise manager et config pour un compte chargé.
    /// Crée `comptes/<hex8>/{state.db, pairs/}` si besoin, migre
    /// l'éventuel `pairs.json`, puis construit `TransfertConfig` et
    /// `SessionManager`.
    pub async fn initialiser_compte(&self, compte: Arc<Compte>) -> AppResult<()> {
        let racine_nas = fastshare_core::paths::racine_nas();
        let dossier_transferts = fastshare_core::paths::dossier_transferts();
        let _ = std::fs::create_dir_all(&dossier_transferts);

        // Crée comptes/<hex8>/{state.db, pairs/}
        fastshare_core::etat::creer_espaces_compte(&compte.account_id)
            .map_err(|e| AppError::interne(format!("espaces compte : {e}")))?;

        let capacites =
            fastshare_core::capacites::Capacites::charger_ou_benchmark(&dossier_transferts);

        let etat = Arc::new(fastshare_core::etat::Etat::ouvrir_pour_compte(
            &compte.account_id,
            fastshare_core::etat::ModePersistance::Persistant,
        ).map_err(|e| AppError::interne(format!("etat : {e}")))?);
        etat.purger_au_demarrage()
            .await
            .map_err(|e| AppError::interne(format!("purge : {e}")))?;

        let pairs_store = Arc::new(
            fastshare_core::pairs::PairsStore::ouvrir_pour_compte(&compte.account_id)
                .map_err(|e| AppError::interne(format!("pairs : {e}")))?,
        );
        if let Err(e) = pairs_store.migrer_depuis_json_si_present().await {
            eprintln!("[etat] migration pairs.json ignorée : {e}");
        }

        let nas_cfg_path = {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
            std::path::PathBuf::from(home).join(".fastshare").join("nas_exposure.json")
        };
        let nas_exposure = fastshare_core::nas::charger_depuis(&nas_cfg_path);

        let config = TransfertConfig {
            racine_nas,
            dossier_transferts,
            capacites,
            etat: etat.clone(),
            pairs: pairs_store.clone(),
            nas_exposure: Arc::new(tokio::sync::RwLock::new(nas_exposure)),
        };
        let manager = Arc::new(SessionManager::nouveau(
            etat,
            config.clone(),
            self.ui_tx.clone(),
            pairs_store,
        ));
        *self.manager.write().await = Some(manager);
        *self.config.write().await = Some(config);
        Ok(())
    }

    // ════════════════════════════════════════════════════════
    // Helpers typés (utilisés par les commandes)
    // ════════════════════════════════════════════════════════

    /// Récupère le compte ou renvoie `AUCUN_COMPTE`.
    pub async fn compte_requis(&self) -> AppResult<Arc<Compte>> {
        self.compte
            .read()
            .await
            .clone()
            .ok_or_else(AppError::aucun_compte)
    }

    /// Récupère l'appareil ou renvoie `AUCUN_COMPTE`.
    pub async fn appareil_requis(&self) -> AppResult<Arc<Appareil>> {
        self.appareil
            .read()
            .await
            .clone()
            .ok_or_else(AppError::aucun_compte)
    }

    /// Récupère le manager ou renvoie `AUCUN_COMPTE`.
    pub async fn manager_requis(&self) -> AppResult<Arc<SessionManager>> {
        self.manager
            .read()
            .await
            .clone()
            .ok_or_else(AppError::aucun_compte)
    }

    /// Récupère la config ou renvoie `AUCUN_COMPTE`.
    pub async fn config_requise(&self) -> AppResult<TransfertConfig> {
        self.config
            .read()
            .await
            .clone()
            .ok_or_else(AppError::aucun_compte)
    }

    /// Vrai si un compte est chargé (pour `statut`).
    pub async fn a_compte(&self) -> bool {
        self.compte.read().await.is_some()
    }

    /// Vrai si le serveur tourne.
    pub async fn a_serveur(&self) -> bool {
        self.serveur.read().await.is_some()
    }

    /// Vrai si la visibilité (annonce UDP) tourne.
    pub async fn a_visibilite(&self) -> bool {
        self.visibilite.read().await.is_some()
    }
}
