//! Permissions par paire. **Une base SQLite indépendante par paire.**
//!
//! Arborescence (pour un compte `account_hex8`) :
//!
//! ```text
//! ~/.fastshare/comptes/<account_hex8>/
//!     state.db                      # BD du compte (cf. `etat.rs`)
//!     pairs/
//!         <pair_account_hex8>.db    # BD indépendante de cette paire
//!         ...
//! ```
//!
//! Chaque paire a son propre fichier `.db` : la corrompre ou la supprimer
//! ne touche pas les autres paires. Aucune transaction cross-fichier
//! (indépendance voulue).
//!
//! Modèle : chaque pair est identifié par `AccountId`. Une nouvelle paire
//! est inconnue par défaut → toute connexion est rejetée tant qu'elle
//! n'est pas ajoutée (politique à câbler dans `manager.rs`).
//!
//! `DiscoveryId` a été supprimé (cf. `ids.rs`). La paire est identifiée
//! par `AccountId`, et la table `appareils` liste les appareils connus de
//! ce compte (multi-device).
//!
//! Migration : si l'ancien `~/.fastshare/pairs.json` existe,
//! `migrer_depuis_json_si_present` importe chaque entrée dans sa BD puis
//! renomme le fichier en `pairs.json.bak` (idempotent).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, RwLock};

use crate::ids::{AccountId, DeviceId};

// ════════════════════════════════════════════════════════════
// Structures (identiques à l'API publique précédente)
// ════════════════════════════════════════════════════════════

/// Un appareil connu d'une paire (multi-device).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceEntry {
    pub device_id: DeviceId,
    pub device_type: String,
    pub ajoute_le: String,
    /// Dernière fois où l'appareil a été vu (epoch), pour l'affichage.
    #[serde(default)]
    pub vu_le: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairEntry {
    pub account_id: AccountId,
    pub pseudo: String,
    pub je_donne_nas: bool,
    pub je_donne_transfert: bool,
    pub ajoute_le: String,
    /// Appareils connus de ce compte (multi-device).
    #[serde(default)]
    pub devices: Vec<DeviceEntry>,
}

/// Ancien format JSON (conservé uniquement pour la migration).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FichierPairs {
    pub pairs: HashMap<String, PairEntry>, // clé = account_id hex
}

// ════════════════════════════════════════════════════════════
// PairsStore adossé à SQLite (un fichier par paire)
// ════════════════════════════════════════════════════════════

#[derive(Clone)]
pub struct PairsStore {
    /// Dossier `.../comptes/<account_hex8>/pairs/`.
    racine: PathBuf,
    /// Cache des connexions ouvertes, indexé par `AccountId` de la paire.
    /// Chaque connexion est protégée par un `Mutex` (SQLite n'aime pas
    /// les accès concurrents sur la même `Connection`).
    cache: Arc<RwLock<HashMap<AccountId, Arc<Mutex<Connection>>>>>,
}

impl PairsStore {
    /// Ouvre le store pour un compte donné. Crée le dossier `pairs/` si
    /// besoin. Ne crée aucun fichier `.db` tant qu'aucune paire n'est
    /// ajoutée (création à la demande).
    pub fn ouvrir_pour_compte(account_id: &AccountId) -> Result<Self, String> {
        let racine = chemin_pairs_pour_compte(account_id);
        std::fs::create_dir_all(&racine).map_err(|e| format!("create_dir_all : {e}"))?;
        Ok(Self {
            racine,
            cache: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    /// Construit un store à partir d'un dossier explicite (tests).
    pub fn depuis_racine(racine: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&racine).map_err(|e| format!("create_dir_all : {e}"))?;
        Ok(Self {
            racine,
            cache: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    pub fn racine(&self) -> &PathBuf {
        &self.racine
    }

    /// Ouvre (ou crée) la BD d'une paire, avec cache en mémoire.
    async fn conn_paire(&self, pair_id: &AccountId) -> Result<Arc<Mutex<Connection>>, String> {
        if let Some(c) = self.cache.read().await.get(pair_id) {
            return Ok(c.clone());
        }
        let chemin = self.racine.join(format!("{}.db", pair_id.hex_court()));
        let c = Connection::open(&chemin)
            .map_err(|e| format!("open {} : {e}", chemin.display()))?;
        c.execute_batch(PRAGMAS)
            .map_err(|e| format!("pragmas : {e}"))?;
        c.execute_batch(SCHEMA_PAIRE)
            .map_err(|e| format!("schéma : {e}"))?;
        let c = Arc::new(Mutex::new(c));
        self.cache.write().await.insert(*pair_id, c.clone());
        Ok(c)
    }

    // ════════════════════════════════════════════════════════
    // CRUD paire
    // ════════════════════════════════════════════════════════

    pub async fn obtenir(&self, account_id: &AccountId) -> Option<PairEntry> {
        let c = self.conn_paire(account_id).await.ok()?;
        let g = c.lock().await;
        let entry = g
            .query_row(
                "SELECT account_id, pseudo, je_donne_nas, je_donne_trf, ajoute_le, maj_le
                 FROM paire WHERE account_id = ?1",
                params![account_id.as_slice()],
                row_to_paire,
            )
            .optional()
            .ok()??;
        let devices = charger_appareils(&g).ok()?;
        Some(PairEntry {
            account_id: entry.account_id,
            pseudo: entry.pseudo,
            je_donne_nas: entry.je_donne_nas,
            je_donne_transfert: entry.je_donne_transfert,
            ajoute_le: entry.ajoute_le,
            devices,
        })
    }

    /// Ajoute ou remplace une paire. Crée le fichier `.db` si absent.
    pub async fn ajouter(&self, entry: PairEntry) -> Result<(), String> {
        let c = self.conn_paire(&entry.account_id).await?;
        let g = c.lock().await;
        let maintenant = maintenant_epoch_str();
        g.execute(
            "INSERT INTO paire
                (account_id, pseudo, je_donne_nas, je_donne_trf, ajoute_le, maj_le)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(account_id) DO UPDATE SET
                pseudo = excluded.pseudo,
                je_donne_nas = excluded.je_donne_nas,
                je_donne_trf = excluded.je_donne_trf,
                maj_le = excluded.maj_le",
            params![
                entry.account_id.as_slice(),
                entry.pseudo,
                entry.je_donne_nas as i64,
                entry.je_donne_transfert as i64,
                entry.ajoute_le,
                maintenant,
            ],
        )
        .map_err(|e| format!("ajouter : {e}"))?;
        for d in &entry.devices {
            g.execute(
                "INSERT INTO appareils (device_id, device_type, ajoute_le, vu_le)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(device_id) DO UPDATE SET
                    device_type = excluded.device_type,
                    vu_le = excluded.vu_le",
                params![
                    d.device_id.as_slice(),
                    d.device_type,
                    d.ajoute_le,
                    d.vu_le,
                ],
            )
            .map_err(|e| format!("ajouter appareil : {e}"))?;
        }
        Ok(())
    }

    /// Retire une paire. Ferme la connexion, puis supprime le fichier `.db`.
    /// Retourne `true` si la paire existait.
    pub async fn retirer(&self, account_id: &AccountId) -> bool {
        let existait = self.obtenir(account_id).await.is_some();
        let conn = self.cache.write().await.remove(account_id);
        if let Some(c) = conn {
            let _ = c.lock().await;
        }
        let chemin = self.racine.join(format!("{}.db", account_id.hex_court()));
        if chemin.exists() {
            let _ = std::fs::remove_file(&chemin);
        }
        for ext in ["-wal", "-shm"] {
            let p = self
                .racine
                .join(format!("{}.db{}", account_id.hex_court(), ext));
            let _ = std::fs::remove_file(p);
        }
        existait
    }

    /// Liste toutes les paires connues en scannant le dossier `pairs/`.
    pub async fn lister(&self) -> Vec<PairEntry> {
        let mut out = Vec::new();
        let Ok(iter) = std::fs::read_dir(&self.racine) else {
            return out;
        };
        for e in iter.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("db") {
                continue;
            }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Some(id) = AccountId::depuis_hex(stem) else {
                continue;
            };
            if let Some(entry) = self.obtenir(&id).await {
                out.push(entry);
            }
        }
        out.sort_by(|a, b| a.pseudo.cmp(&b.pseudo));
        out
    }

    pub async fn modifier_perms(
        &self,
        account_id: &AccountId,
        nas: Option<bool>,
        transfert: Option<bool>,
    ) -> bool {
        let Ok(c) = self.conn_paire(account_id).await else {
            return false;
        };
        let g = c.lock().await;
        let existe: bool = g
            .query_row(
                "SELECT 1 FROM paire WHERE account_id = ?1",
                params![account_id.as_slice()],
                |_| Ok(true),
            )
            .optional()
            .unwrap_or(None)
            .unwrap_or(false);
        if !existe {
            return false;
        }
        let maintenant = maintenant_epoch_str();
        let r = g.execute(
            "UPDATE paire SET
                je_donne_nas = COALESCE(?1, je_donne_nas),
                je_donne_trf = COALESCE(?2, je_donne_trf),
                maj_le = ?3
             WHERE account_id = ?4",
            params![
                nas.map(|v| v as i64),
                transfert.map(|v| v as i64),
                maintenant,
                account_id.as_slice(),
            ],
        );
        r.is_ok()
    }

    /// Enregistre (ou met à jour) un appareil connu pour une paire.
    /// Ne fait rien si la paire n'existe pas.
    pub async fn enregistrer_appareil(
        &self,
        account_id: &AccountId,
        device_id: DeviceId,
        device_type: String,
    ) {
        let Ok(c) = self.conn_paire(account_id).await else {
            return;
        };
        let g = c.lock().await;
        let existe: bool = g
            .query_row(
                "SELECT 1 FROM paire WHERE account_id = ?1",
                params![account_id.as_slice()],
                |_| Ok(true),
            )
            .optional()
            .unwrap_or(None)
            .unwrap_or(false);
        if !existe {
            return;
        }
        let maintenant = maintenant_epoch_str();
        let _ = g.execute(
            "INSERT INTO appareils (device_id, device_type, ajoute_le, vu_le)
             VALUES (?1, ?2, ?3, ?3)
             ON CONFLICT(device_id) DO UPDATE SET
                device_type = excluded.device_type,
                vu_le = excluded.vu_le",
            params![device_id.as_slice(), device_type, maintenant],
        );
    }

    /// Vérifie qu'une paire est autorisée : le compte doit exister dans
    /// la BD de la paire. Retourne `None` si refusé.
    pub async fn autoriser(
        &self,
        account_id: &AccountId,
        _device_id: DeviceId,
    ) -> Option<PairEntry> {
        self.obtenir(account_id).await
    }

    // ════════════════════════════════════════════════════════
    // Historique des transferts (par paire)
    // ════════════════════════════════════════════════════════

    /// Enregistre un transfert terminé (ou annulé) dans l'historique de
    /// la paire. Idempotent (INSERT OR REPLACE sur `transfer_id`).
    pub async fn enregistrer_transfert(
        &self,
        account_id: &AccountId,
        transfer_id: crate::ids::TransferId,
        nom: &str,
        sens: crate::ids::Sens,
        taille: u64,
        hash: &str,
        etat: crate::ids::EtatTransfert,
    ) -> Result<(), String> {
        let c = self.conn_paire(account_id).await?;
        let g = c.lock().await;
        g.execute(
            "INSERT OR REPLACE INTO transferts_historique
                (transfer_id, nom, sens, taille, hash, etat, debut_epoch, fin_epoch)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6,
                     COALESCE((SELECT debut_epoch FROM transferts_historique WHERE transfer_id = ?1), ?7),
                     ?7)",
            params![
                transfer_id.as_slice(),
                nom,
                sens as i64,
                taille as i64,
                hash,
                etat as i64,
                maintenant_epoch(),
            ],
        )
        .map_err(|e| format!("historique : {e}"))?;
        Ok(())
    }

    pub async fn historique(&self, account_id: &AccountId) -> Vec<TransfertHistorique> {
        let Ok(c) = self.conn_paire(account_id).await else {
            return Vec::new();
        };
        let g = c.lock().await;
        let mut stmt = match g.prepare(
            "SELECT transfer_id, nom, sens, taille, hash, etat, debut_epoch, fin_epoch
             FROM transferts_historique ORDER BY debut_epoch DESC",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = match stmt.query_map([], |row| {
            let t: Vec<u8> = row.get(0)?;
            Ok(TransfertHistorique {
                transfer_id: crate::ids::TransferId::depuis_slice(&t)
                    .map_err(|_| rusqlite::Error::InvalidQuery)?,
                nom: row.get(1)?,
                sens: crate::ids::Sens::depuis_u8(row.get::<_, i64>(2)? as u8)
                    .unwrap_or(crate::ids::Sens::Envoi),
                taille: row.get::<_, i64>(3)? as u64,
                hash: row.get(4)?,
                etat: crate::ids::EtatTransfert::depuis_u8(row.get::<_, i64>(5)? as u8)
                    .unwrap_or(crate::ids::EtatTransfert::Termine),
                debut_epoch: row.get(6)?,
                fin_epoch: row.get(7)?,
            })
        }) {
            Ok(rows) => rows,
            Err(_) => return Vec::new(),
        };
        rows.filter_map(|r| r.ok()).collect()
    }

    // ════════════════════════════════════════════════════════
    // Migration depuis l'ancien `pairs.json`
    // ════════════════════════════════════════════════════════

    /// Importe `~/.fastshare/pairs.json` dans les BD par paire, puis
    /// renomme le fichier en `.bak`. Idempotent : si `pairs.json` est
    /// absent, no-op.
    pub async fn migrer_depuis_json_si_present(&self) -> Result<(), String> {
        let ancien = chemin_pairs_json_ancien();
        if !ancien.exists() {
            return Ok(());
        }
        let data = std::fs::read(&ancien).map_err(|e| format!("lecture pairs.json : {e}"))?;
        let fichier: FichierPairs =
            serde_json::from_slice(&data).map_err(|e| format!("parse pairs.json : {e}"))?;
        for (_, entry) in fichier.pairs {
            self.ajouter(entry).await?;
        }
        let bak = ancien.with_extension("json.bak");
        std::fs::rename(&ancien, &bak).map_err(|e| format!("rename pairs.json : {e}"))?;
        Ok(())
    }
}

/// Ligne d'historique de transfert (par paire).
#[derive(Debug, Clone)]
pub struct TransfertHistorique {
    pub transfer_id: crate::ids::TransferId,
    pub nom: String,
    pub sens: crate::ids::Sens,
    pub taille: u64,
    pub hash: String,
    pub etat: crate::ids::EtatTransfert,
    pub debut_epoch: i64,
    pub fin_epoch: Option<i64>,
}

// ════════════════════════════════════════════════════════════
// Helpers internes
// ════════════════════════════════════════════════════════════

struct PaireRow {
    account_id: AccountId,
    pseudo: String,
    je_donne_nas: bool,
    je_donne_transfert: bool,
    ajoute_le: String,
}

fn row_to_paire(row: &rusqlite::Row) -> rusqlite::Result<PaireRow> {
    let a: Vec<u8> = row.get(0)?;
    Ok(PaireRow {
        account_id: AccountId::depuis_slice(&a).map_err(|_| rusqlite::Error::InvalidQuery)?,
        pseudo: row.get(1)?,
        je_donne_nas: row.get::<_, i64>(2)? != 0,
        je_donne_transfert: row.get::<_, i64>(3)? != 0,
        ajoute_le: row.get(4)?,
    })
}

fn charger_appareils(g: &Connection) -> Result<Vec<DeviceEntry>, rusqlite::Error> {
    let mut stmt = g.prepare(
        "SELECT device_id, device_type, ajoute_le, vu_le
         FROM appareils ORDER BY ajoute_le ASC",
    )?;
    let rows = stmt
        .query_map([], |row| {
            let d: Vec<u8> = row.get(0)?;
            Ok(DeviceEntry {
                device_id: DeviceId::depuis_slice(&d)
                    .map_err(|_| rusqlite::Error::InvalidQuery)?,
                device_type: row.get(1)?,
                ajoute_le: row.get(2)?,
                vu_le: row.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn maintenant_epoch() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Remplace l'ancien `maintenant_iso` (qui renvoyait `"epoch:..."`).
pub fn maintenant_epoch_str() -> String {
    format!("epoch:{}", maintenant_epoch())
}

/// Dossier `pairs/` pour un compte :
/// `~/.fastshare/comptes/<account_hex8>/pairs/`.
pub fn chemin_pairs_pour_compte(account_id: &AccountId) -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(".fastshare")
        .join("comptes")
        .join(account_id.hex_court())
        .join("pairs")
}

/// Ancien emplacement `~/.fastshare/pairs.json` (migration uniquement).
pub fn chemin_pairs_json_ancien() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(".fastshare")
        .join("pairs.json")
}

// ════════════════════════════════════════════════════════════
// Schéma SQL
// ════════════════════════════════════════════════════════════

const PRAGMAS: &str = "PRAGMA journal_mode = WAL;
                       PRAGMA foreign_keys = ON;
                       PRAGMA synchronous = NORMAL;";

const SCHEMA_PAIRE: &str = r#"
CREATE TABLE IF NOT EXISTS paire (
    account_id   BLOB PRIMARY KEY,
    pseudo       TEXT NOT NULL,
    je_donne_nas INTEGER NOT NULL DEFAULT 1,
    je_donne_trf INTEGER NOT NULL DEFAULT 1,
    ajoute_le    TEXT NOT NULL,
    maj_le       TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS appareils (
    device_id    BLOB PRIMARY KEY,
    device_type  TEXT NOT NULL,
    ajoute_le    TEXT NOT NULL,
    vu_le        TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS transferts_historique (
    transfer_id  BLOB PRIMARY KEY,
    nom          TEXT NOT NULL,
    sens         INTEGER NOT NULL,
    taille       INTEGER NOT NULL,
    hash         TEXT NOT NULL DEFAULT '',
    etat         INTEGER NOT NULL,
    debut_epoch  INTEGER NOT NULL,
    fin_epoch    INTEGER
);
CREATE INDEX IF NOT EXISTS idx_hist_debut ON transferts_historique(debut_epoch DESC);
"#;

// ════════════════════════════════════════════════════════════
// Tests
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    fn racine_temp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("pairs-test-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn entry(a: AccountId, pseudo: &str) -> PairEntry {
        PairEntry {
            account_id: a,
            pseudo: pseudo.into(),
            je_donne_nas: true,
            je_donne_transfert: true,
            ajoute_le: maintenant_epoch_str(),
            devices: vec![],
        }
    }

    async fn store_test() -> (PairsStore, PathBuf) {
        let racine = racine_temp();
        let store = PairsStore::depuis_racine(racine.clone()).unwrap();
        (store, racine)
    }

    #[tokio::test]
    async fn ajouter_obtenir_retirer() {
        let (store, racine) = store_test().await;
        let a = AccountId::random();
        store.ajouter(entry(a, "alice")).await.unwrap();
        let e = store.obtenir(&a).await.unwrap();
        assert_eq!(e.pseudo, "alice");
        let fichier = racine.join(format!("{}.db", a.hex_court()));
        assert!(fichier.exists());
        assert!(store.retirer(&a).await);
        assert!(store.obtenir(&a).await.is_none());
        assert!(!fichier.exists());
        let _ = std::fs::remove_dir_all(&racine);
    }

    #[tokio::test]
    async fn independance_entre_paires() {
        let (store, racine) = store_test().await;
        let a = AccountId::random();
        let b = AccountId::random();
        store.ajouter(entry(a, "alice")).await.unwrap();
        store.ajouter(entry(b, "bob")).await.unwrap();
        assert!(store.retirer(&a).await);
        let e = store.obtenir(&b).await.unwrap();
        assert_eq!(e.pseudo, "bob");
        assert!(racine.join(format!("{}.db", b.hex_court())).exists());
        let _ = std::fs::remove_dir_all(&racine);
    }

    #[tokio::test]
    async fn persistance_apres_reouverture() {
        let racine = racine_temp();
        let a = AccountId::random();
        {
            let store = PairsStore::depuis_racine(racine.clone()).unwrap();
            store.ajouter(entry(a, "alice")).await.unwrap();
        }
        {
            let store = PairsStore::depuis_racine(racine.clone()).unwrap();
            let e = store.obtenir(&a).await.unwrap();
            assert_eq!(e.pseudo, "alice");
        }
        let _ = std::fs::remove_dir_all(&racine);
    }

    #[tokio::test]
    async fn appareil_upsert() {
        let (store, racine) = store_test().await;
        let a = AccountId::random();
        let d = DeviceId::random();
        store.ajouter(entry(a, "alice")).await.unwrap();
        store.enregistrer_appareil(&a, d, "Desktop".into()).await;
        let e = store.obtenir(&a).await.unwrap();
        assert_eq!(e.devices.len(), 1);
        assert_eq!(e.devices[0].device_id, d);
        store.enregistrer_appareil(&a, d, "Laptop".into()).await;
        let e = store.obtenir(&a).await.unwrap();
        assert_eq!(e.devices.len(), 1);
        assert_eq!(e.devices[0].device_type, "Laptop");
        let _ = std::fs::remove_dir_all(&racine);
    }

    #[tokio::test]
    async fn appareil_paire_inconnue_noop() {
        let (store, racine) = store_test().await;
        let a = AccountId::random();
        store
            .enregistrer_appareil(&a, DeviceId::random(), "Desktop".into())
            .await;
        assert!(store.obtenir(&a).await.is_none());
        let _ = std::fs::remove_dir_all(&racine);
    }

    #[tokio::test]
    async fn modifier_perms() {
        let (store, racine) = store_test().await;
        let a = AccountId::random();
        store.ajouter(entry(a, "alice")).await.unwrap();
        assert!(store.modifier_perms(&a, Some(false), Some(false)).await);
        let e = store.obtenir(&a).await.unwrap();
        assert!(!e.je_donne_nas);
        assert!(!e.je_donne_transfert);
        assert!(store.modifier_perms(&a, Some(true), None).await);
        let e = store.obtenir(&a).await.unwrap();
        assert!(e.je_donne_nas);
        assert!(!e.je_donne_transfert);
        let _ = std::fs::remove_dir_all(&racine);
    }

    #[tokio::test]
    async fn modifier_perms_paire_inconnue() {
        let (store, racine) = store_test().await;
        assert!(!store
            .modifier_perms(&AccountId::random(), Some(false), None)
            .await);
        let _ = std::fs::remove_dir_all(&racine);
    }

    #[tokio::test]
    async fn autoriser_refuse_inconnu() {
        let (store, racine) = store_test().await;
        assert!(store
            .autoriser(&AccountId::random(), DeviceId::random())
            .await
            .is_none());
        let _ = std::fs::remove_dir_all(&racine);
    }

    #[tokio::test]
    async fn lister_scan_dossier() {
        let (store, racine) = store_test().await;
        let a = AccountId::random();
        let b = AccountId::random();
        store.ajouter(entry(a, "alice")).await.unwrap();
        store.ajouter(entry(b, "bob")).await.unwrap();
        let l = store.lister().await;
        assert_eq!(l.len(), 2);
        let _ = std::fs::remove_dir_all(&racine);
    }

    #[tokio::test]
    async fn historique_transferts() {
        let (store, racine) = store_test().await;
        let a = AccountId::random();
        store.ajouter(entry(a, "alice")).await.unwrap();
        let t = crate::ids::TransferId::random();
        store
            .enregistrer_transfert(
                &a,
                t,
                "fichier.bin",
                crate::ids::Sens::Envoi,
                1234,
                "abc",
                crate::ids::EtatTransfert::Termine,
            )
            .await
            .unwrap();
        let h = store.historique(&a).await;
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].nom, "fichier.bin");
        assert_eq!(h[0].taille, 1234);
        let _ = std::fs::remove_dir_all(&racine);
    }
}
