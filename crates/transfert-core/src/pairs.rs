//! Permissions par paire. Fichier `pairs.json` local.
//!
//! Modèle : chaque pair (identifié par account_id) a sa propre config.
//! Pas de toggle global. Une nouvelle paire est inconnue par défaut
//! → toute connexion est rejetée tant qu'elle n'est pas ajoutée.
//!
//! Diagrammes : docs/diagrams/sequence-pairs.mmd

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;

use crate::identite::{AccountId, DiscoveryId};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairEntry {
    pub account_id: AccountId,
    pub discovery_id: DiscoveryId,
    pub pseudo: String,
    pub je_donne_nas: bool,
    pub je_donne_transfert: bool,
    pub ajoute_le: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FichierPairs {
    pub pairs: HashMap<String, PairEntry>,  // clé = account_id hex
}

#[derive(Clone)]
pub struct PairsStore {
    interne: Arc<RwLock<FichierPairs>>,
    chemin: PathBuf,
}

impl PairsStore {
    pub fn charger(chemin: PathBuf) -> Self {
        let fichier = if chemin.exists() {
            std::fs::read(&chemin)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default()
        } else {
            FichierPairs::default()
        };
        Self { interne: Arc::new(RwLock::new(fichier)), chemin }
    }

    pub async fn sauvegarder(&self) {
        let g = self.interne.read().await;
        if let Ok(json) = serde_json::to_vec_pretty(&*g) {
            if let Some(p) = self.chemin.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            let _ = std::fs::write(&self.chemin, json);
        }
    }

    pub async fn obtenir(&self, account_id: &AccountId) -> Option<PairEntry> {
        self.interne.read().await.pairs.get(&account_id.hex()).cloned()
    }

    pub async fn ajouter(&self, entry: PairEntry) {
        self.interne.write().await.pairs.insert(entry.account_id.hex(), entry);
        self.sauvegarder().await;
    }

    pub async fn retirer(&self, account_id: &AccountId) -> bool {
        let r = self.interne.write().await.pairs.remove(&account_id.hex()).is_some();
        self.sauvegarder().await;
        r
    }

    pub async fn lister(&self) -> Vec<PairEntry> {
        self.interne.read().await.pairs.values().cloned().collect()
    }

    pub async fn modifier_perms(&self, account_id: &AccountId,
                                 nas: Option<bool>, transfert: Option<bool>) -> bool {
        let mut g = self.interne.write().await;
        let Some(e) = g.pairs.get_mut(&account_id.hex()) else { return false };
        if let Some(v) = nas { e.je_donne_nas = v; }
        if let Some(v) = transfert { e.je_donne_transfert = v; }
        drop(g);
        self.sauvegarder().await;
        true
    }
}

pub fn maintenant_iso() -> String {
    // Approximation ISO sans dépendance chrono.
    use std::time::{SystemTime, UNIX_EPOCH};
    let s = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    format!("epoch:{s}")
}
