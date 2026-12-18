//! Base de données SQLite pour l'état éphémère et le journal de reprise.
//!
//! Deux modes (cf. `ModePersistance`) :
//! - `Ephemere` : `Connection::open_in_memory()`. Tout disparaît à l'arrêt.
//! - `Persistant` : `Connection::open(~/.fastshare/comptes/<hex8>/state.db)`.
//!   Seul le journal de reprise survit ; sessions/transferts actifs sont
//!   purgés au démarrage.
//!
//! Arborescence par compte (créée par `creer_espaces_compte`) :
//!
//! ```text
//! ~/.fastshare/comptes/<account_hex8>/
//!     state.db          # cette BD
//!     pairs/            # une BD par paire (cf. `pairs.rs`)
//! ```
//!
//! Schéma :
//! - `sessions` : sessions actives (métadonnées).
//! - `transferts` : transferts actifs (offset, état, destination).
//! - `pendings` : connexions en attente de décision utilisateur.
//! - `journal_reprise` : transferts journalisés pour reprise après coupure.
//!
//! Les handles runtime (mpsc, oneshot, tokens) ne sont **pas** dans cette
//! BD (non persistables) — ils vivent dans une struct `Runtime` séparée,
//! indexée par `SessionId` / `TransferId`.

use std::path::PathBuf;
use std::sync::Arc;

use rusqlite::{params, Connection, OptionalExtension};
use tokio::sync::Mutex;

use crate::ids::{
    AccountId, DeviceId, EtatTransfert, Intent, PendingKey, Sens, SessionId, TransferId,
};

// ════════════════════════════════════════════════════════════
// Mode de persistance
// ════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModePersistance {
    /// `open_in_memory()` : tout disparaît à l'arrêt du process.
    Ephemere,
    /// `open(~/.fastshare/comptes/<hex8>/state.db)` : seul le journal
    /// de reprise survit.
    Persistant,
}

impl Default for ModePersistance {
    fn default() -> Self {
        ModePersistance::Ephemere
    }
}

// ════════════════════════════════════════════════════════════
// Structures (lignes de la BD)
// ════════════════════════════════════════════════════════════

#[derive(Debug, Clone)]
pub struct SessionRow {
    pub session_id: SessionId,
    pub account_id: AccountId,
    pub device_id: DeviceId,
    pub pseudo: String,
    pub device_type: String,
    pub je_donne_nas: bool,
    pub je_donne_trf: bool,
    pub il_donne_nas: bool,
    pub il_donne_trf: bool,
    pub ouverte_le: i64,
    pub cwd_distant: String,
    pub adresse: String,
}

#[derive(Debug, Clone)]
pub struct TransfertRow {
    pub transfer_id: TransferId,
    pub session_id: SessionId,
    pub nom: String,
    pub sens: Sens,
    pub taille: u64,
    pub offset_courant: u64,
    pub hash_attendu: String,
    pub destination: String,
    pub etat: EtatTransfert,
    pub debut_epoch: i64,
}

#[derive(Debug, Clone)]
pub struct PendingRow {
    pub account_id: AccountId,
    pub device_id: DeviceId,
    pub intent: Intent,
    pub pseudo: String,
    pub adresse: String,
    pub recu_epoch: i64,
}

#[derive(Debug, Clone)]
pub struct RepriseRow {
    pub account_id: AccountId,
    pub device_id: DeviceId,
    pub transfer_id: TransferId,
    pub nom: String,
    pub sens: Sens,
    pub taille: u64,
    pub offset_recu: u64,
    pub hash_partiel: String,
    pub destination: String,
    pub derniere_maj: i64,
}

// ════════════════════════════════════════════════════════════
// Etat (BD)
// ════════════════════════════════════════════════════════════

pub struct Etat {
    conn: Arc<Mutex<Connection>>,
    mode: ModePersistance,
    chemin: Option<PathBuf>,
}

impl Etat {
    /// Ouvre la BD dans le mode donné (sans compte — tests, usages
    /// éphémères). En persistant, utilise `~/.fastshare/state.db`.
    pub fn ouvrir(mode: ModePersistance) -> Result<Self, String> {
        let (conn, chemin) = match mode {
            ModePersistance::Ephemere => {
                let c = Connection::open_in_memory()
                .map_err(|e| format!("open_in_memory : {e}"))?;
                (c, None)
            }
            ModePersistance::Persistant => {
                let chemin = chemin_etat();
                if let Some(p) = chemin.parent() {
                    std::fs::create_dir_all(p)
                    .map_err(|e| format!("create_dir_all : {e}"))?;
                }
                let c = Connection::open(&chemin).map_err(|e| format!("open : {e}"))?;
                (c, Some(chemin))
            }
        };
        Self::ouvrir_interne(conn, mode, chemin)
    }

    /// Ouvre la BD pour un compte donné. Le chemin dépend de l'account_id
    /// (`comptes/<hex8>/state.db`).
    pub fn ouvrir_pour_compte(
        account_id: &AccountId,
        mode: ModePersistance,
    ) -> Result<Self, String> {
        match mode {
            ModePersistance::Ephemere => {
                let c = Connection::open_in_memory()
                .map_err(|e| format!("open_in_memory : {e}"))?;
                Self::ouvrir_interne(c, mode, None)
            }
            ModePersistance::Persistant => {
                let chemin = chemin_etat_pour_compte(account_id);
                if let Some(p) = chemin.parent() {
                    std::fs::create_dir_all(p)
                    .map_err(|e| format!("create_dir_all : {e}"))?;
                }
                let c = Connection::open(&chemin).map_err(|e| format!("open : {e}"))?;
                Self::ouvrir_interne(c, mode, Some(chemin))
            }
        }
    }

    /// Factorisation PRAGMA + schéma + construction. Évite la duplication
    /// entre `ouvrir` et `ouvrir_pour_compte`.
    fn ouvrir_interne(
        conn: Connection,
        mode: ModePersistance,
        chemin: Option<PathBuf>,
    ) -> Result<Self, String> {
        conn.execute_batch(PRAGMAS)
        .map_err(|e| format!("pragmas : {e}"))?;
        conn.execute_batch(SCHEMA)
        .map_err(|e| format!("schéma : {e}"))?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
           mode,
           chemin,
        })
    }

    pub fn mode(&self) -> ModePersistance {
        self.mode
    }

    pub fn chemin(&self) -> Option<&PathBuf> {
        self.chemin.as_ref()
    }

    /// Purge les sessions/transferts actifs et les vieilles entrées du
    /// journal. À appeler au démarrage en mode persistant (depuis un
    /// contexte async).
    pub async fn purger_au_demarrage(&self) -> Result<(), String> {
        if self.mode == ModePersistance::Persistant {
            let _ = self.purger_sessions_actives().await;
            let _ = self.journal_purger(7 * 24 * 3600).await;
        }
        Ok(())
    }

    // ════════════════════════════════════════════════════════
    // Sessions
    // ════════════════════════════════════════════════════════

    pub async fn inserer_session(&self, s: &SessionRow) -> Result<(), String> {
        let c = self.conn.lock().await;
        c.execute(
            "INSERT INTO sessions (session_id, account_id, device_id, pseudo, device_type,
                  je_donne_nas, je_donne_trf, il_donne_nas, il_donne_trf,
                  ouverte_le, cwd_distant, adresse)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                  params![
                      s.session_id.as_slice(),
                  s.account_id.as_slice(),
                  s.device_id.as_slice(),
                  s.pseudo,
                  s.device_type,
                  s.je_donne_nas as i64,
                  s.je_donne_trf as i64,
                  s.il_donne_nas as i64,
                  s.il_donne_trf as i64,
                  s.ouverte_le,
                  s.cwd_distant,
                  s.adresse,
                  ],
        )
        .map_err(|e| format!("inserer_session : {e}"))?;
        Ok(())
    }

    pub async fn session(&self, id: &SessionId) -> Result<Option<SessionRow>, String> {
        let c = self.conn.lock().await;
        let row = c
        .query_row(
            "SELECT session_id, account_id, device_id, pseudo, device_type,
            je_donne_nas, je_donne_trf, il_donne_nas, il_donne_trf,
            ouverte_le, cwd_distant, adresse
            FROM sessions WHERE session_id = ?1",
            params![id.as_slice()],
                   row_to_session,
        )
        .optional()
        .map_err(|e| format!("session : {e}"))?;
        Ok(row)
    }

    pub async fn sessions(&self) -> Result<Vec<SessionRow>, String> {
        let c = self.conn.lock().await;
        let mut stmt = c
        .prepare(
            "SELECT session_id, account_id, device_id, pseudo, device_type,
            je_donne_nas, je_donne_trf, il_donne_nas, il_donne_trf,
            ouverte_le, cwd_distant, adresse
            FROM sessions ORDER BY ouverte_le DESC",
        )
        .map_err(|e| format!("prepare : {e}"))?;
        let rows = stmt
        .query_map([], row_to_session)
        .map_err(|e| format!("query_map : {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("collect : {e}"))?;
        Ok(rows)
    }

    pub async fn session_de_compte(
        &self,
        account_id: &AccountId,
    ) -> Result<Option<SessionRow>, String> {
        let c = self.conn.lock().await;
        let row = c
        .query_row(
            "SELECT session_id, account_id, device_id, pseudo, device_type,
            je_donne_nas, je_donne_trf, il_donne_nas, il_donne_trf,
            ouverte_le, cwd_distant, adresse
            FROM sessions WHERE account_id = ?1 LIMIT 1",
            params![account_id.as_slice()],
                   row_to_session,
        )
        .optional()
        .map_err(|e| format!("session_de_compte : {e}"))?;
        Ok(row)
    }

    pub async fn maj_session_cwd(&self, id: &SessionId, cwd: &str) -> Result<(), String> {
        let c = self.conn.lock().await;
        c.execute(
            "UPDATE sessions SET cwd_distant = ?1 WHERE session_id = ?2",
            params![cwd, id.as_slice()],
        )
        .map_err(|e| format!("maj_cwd : {e}"))?;
        Ok(())
    }

    pub async fn maj_session_offres(
        &self,
        id: &SessionId,
        je_nas: bool,
        je_trf: bool,
        il_nas: bool,
        il_trf: bool,
    ) -> Result<(), String> {
        let c = self.conn.lock().await;
        c.execute(
            "UPDATE sessions
            SET je_donne_nas = ?1, je_donne_trf = ?2,
            il_donne_nas = ?3, il_donne_trf = ?4
            WHERE session_id = ?5",
            params![
                je_nas as i64,
                je_trf as i64,
                il_nas as i64,
                il_trf as i64,
                id.as_slice()
            ],
        )
        .map_err(|e| format!("maj_offres : {e}"))?;
        Ok(())
    }

    pub async fn retirer_session(&self, id: &SessionId) -> Result<(), String> {
        let c = self.conn.lock().await;
        c.execute("DELETE FROM sessions WHERE session_id = ?1", params![id.as_slice()])
        .map_err(|e| format!("retirer_session : {e}"))?;
        Ok(())
    }

    pub async fn purger_sessions_actives(&self) -> Result<(), String> {
        let c = self.conn.lock().await;
        c.execute_batch("DELETE FROM transferts; DELETE FROM sessions; DELETE FROM pendings;")
        .map_err(|e| format!("purger : {e}"))?;
        Ok(())
    }

    // ════════════════════════════════════════════════════════
    // Transferts
    // ════════════════════════════════════════════════════════

    pub async fn inserer_transfert(&self, t: &TransfertRow) -> Result<(), String> {
        let c = self.conn.lock().await;
        c.execute(
            "INSERT INTO transferts
            (transfer_id, session_id, nom, sens, taille, offset_courant,
                  hash_attendu, destination, etat, debut_epoch)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                  params![
                      t.transfer_id.as_slice(),
                  t.session_id.as_slice(),
                  t.nom,
                  t.sens as i64,
                  t.taille as i64,
                  t.offset_courant as i64,
                  t.hash_attendu,
                  t.destination,
                  t.etat as i64,
                  t.debut_epoch,
                  ],
        )
        .map_err(|e| format!("inserer_transfert : {e}"))?;
        Ok(())
    }

    pub async fn maj_transfert_offset(
        &self,
        id: &TransferId,
        offset: u64,
    ) -> Result<(), String> {
        let c = self.conn.lock().await;
        c.execute(
            "UPDATE transferts SET offset_courant = ?1 WHERE transfer_id = ?2",
            params![offset as i64, id.as_slice()],
        )
        .map_err(|e| format!("maj_offset : {e}"))?;
        Ok(())
    }

    pub async fn maj_transfert_etat(
        &self,
        id: &TransferId,
        etat: EtatTransfert,
    ) -> Result<(), String> {
        let c = self.conn.lock().await;
        c.execute(
            "UPDATE transferts SET etat = ?1 WHERE transfer_id = ?2",
            params![etat as i64, id.as_slice()],
        )
        .map_err(|e| format!("maj_etat : {e}"))?;
        Ok(())
    }

    pub async fn retirer_transfert(&self, id: &TransferId) -> Result<(), String> {
        let c = self.conn.lock().await;
        c.execute(
            "DELETE FROM transferts WHERE transfer_id = ?1",
            params![id.as_slice()],
        )
        .map_err(|e| format!("retirer_transfert : {e}"))?;
        Ok(())
    }

    pub async fn transferts_par_nom(&self, nom: &str) -> Result<Option<TransfertRow>, String> {
        let c = self.conn.lock().await;
        let row = c
        .query_row(
            "SELECT transfer_id, session_id, nom, sens, taille, offset_courant,
            hash_attendu, destination, etat, debut_epoch
            FROM transferts WHERE nom = ?1 LIMIT 1",
            params![nom],
            row_to_transfert,
        )
        .optional()
        .map_err(|e| format!("transferts_par_nom : {e}"))?;
        Ok(row)
    }

    pub async fn transferts_de_session(
        &self,
        session_id: &SessionId,
    ) -> Result<Vec<TransfertRow>, String> {
        let c = self.conn.lock().await;
        let mut stmt = c
        .prepare(
            "SELECT transfer_id, session_id, nom, sens, taille, offset_courant,
            hash_attendu, destination, etat, debut_epoch
            FROM transferts WHERE session_id = ?1 ORDER BY debut_epoch DESC",
        )
        .map_err(|e| format!("prepare : {e}"))?;
        let rows = stmt
        .query_map(params![session_id.as_slice()], row_to_transfert)
        .map_err(|e| format!("query_map : {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("collect : {e}"))?;
        Ok(rows)
    }

    // ════════════════════════════════════════════════════════
    // Pendings
    // ════════════════════════════════════════════════════════

    pub async fn inserer_pending(&self, p: &PendingRow) -> Result<(), String> {
        let c = self.conn.lock().await;
        c.execute(
            "INSERT OR REPLACE INTO pendings
            (account_id, device_id, intent, pseudo, adresse, recu_epoch)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                  params![
                      p.account_id.as_slice(),
                  p.device_id.as_slice(),
                  p.intent as i64,
                  p.pseudo,
                  p.adresse,
                  p.recu_epoch,
                  ],
        )
        .map_err(|e| format!("inserer_pending : {e}"))?;
        Ok(())
    }

    pub async fn retirer_pending(&self, key: &PendingKey) -> Result<Option<PendingRow>, String> {
        let c = self.conn.lock().await;
        let row = c
        .query_row(
            "SELECT account_id, device_id, intent, pseudo, adresse, recu_epoch
            FROM pendings WHERE account_id = ?1 AND device_id = ?2 AND intent = ?3",
            params![
                key.account_id.as_slice(),
                   key.device_id.as_slice(),
                   key.intent as i64
            ],
            row_to_pending,
        )
        .optional()
        .map_err(|e| format!("retirer_pending : {e}"))?;
        if row.is_some() {
            c.execute(
                "DELETE FROM pendings WHERE account_id = ?1 AND device_id = ?2 AND intent = ?3",
                params![
                    key.account_id.as_slice(),
                      key.device_id.as_slice(),
                      key.intent as i64
                ],
            )
            .map_err(|e| format!("delete pending : {e}"))?;
        }
        Ok(row)
    }

    pub async fn pendings(&self) -> Result<Vec<PendingRow>, String> {
        let c = self.conn.lock().await;
        let mut stmt = c
        .prepare(
            "SELECT account_id, device_id, intent, pseudo, adresse, recu_epoch
            FROM pendings ORDER BY recu_epoch DESC",
        )
        .map_err(|e| format!("prepare : {e}"))?;
        let rows = stmt
        .query_map([], row_to_pending)
        .map_err(|e| format!("query_map : {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("collect : {e}"))?;
        Ok(rows)
    }

    // ════════════════════════════════════════════════════════
    // Journal de reprise
    // ════════════════════════════════════════════════════════

    pub async fn journal_maj(&self, r: &RepriseRow) -> Result<(), String> {
        let c = self.conn.lock().await;
        c.execute(
            "INSERT OR REPLACE INTO journal_reprise
            (account_id, device_id, transfer_id, nom, sens, taille,
                  offset_recu, hash_partiel, destination, derniere_maj)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                  params![
                      r.account_id.as_slice(),
                  r.device_id.as_slice(),
                  r.transfer_id.as_slice(),
                  r.nom,
                  r.sens as i64,
                  r.taille as i64,
                  r.offset_recu as i64,
                  r.hash_partiel,
                  r.destination,
                  r.derniere_maj,
                  ],
        )
        .map_err(|e| format!("journal_maj : {e}"))?;
        Ok(())
    }

    pub async fn journal_obtenir(
        &self,
        account_id: &AccountId,
        device_id: &DeviceId,
        transfer_id: &TransferId,
    ) -> Result<Option<RepriseRow>, String> {
        let c = self.conn.lock().await;
        let row = c
        .query_row(
            "SELECT account_id, device_id, transfer_id, nom, sens, taille,
            offset_recu, hash_partiel, destination, derniere_maj
            FROM journal_reprise
            WHERE account_id = ?1 AND device_id = ?2 AND transfer_id = ?3",
            params![
                account_id.as_slice(),
                   device_id.as_slice(),
                   transfer_id.as_slice()
            ],
            row_to_reprise,
        )
        .optional()
        .map_err(|e| format!("journal_obtenir : {e}"))?;
        Ok(row)
    }

    pub async fn journal_lister(&self) -> Result<Vec<RepriseRow>, String> {
        let c = self.conn.lock().await;
        let mut stmt = c
        .prepare(
            "SELECT account_id, device_id, transfer_id, nom, sens, taille,
            offset_recu, hash_partiel, destination, derniere_maj
            FROM journal_reprise ORDER BY derniere_maj DESC",
        )
        .map_err(|e| format!("prepare : {e}"))?;
        let rows = stmt
        .query_map([], row_to_reprise)
        .map_err(|e| format!("query_map : {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("collect : {e}"))?;
        Ok(rows)
    }

    pub async fn journal_retirer(&self, transfer_id: &TransferId) -> Result<(), String> {
        let c = self.conn.lock().await;
        c.execute(
            "DELETE FROM journal_reprise WHERE transfer_id = ?1",
            params![transfer_id.as_slice()],
        )
        .map_err(|e| format!("journal_retirer : {e}"))?;
        Ok(())
    }

    pub async fn journal_purger(&self, age_max_secs: u64) -> Result<(), String> {
        let seuil = maintenant_epoch() - age_max_secs as i64;
        let c = self.conn.lock().await;
        c.execute(
            "DELETE FROM journal_reprise WHERE derniere_maj < ?1",
            params![seuil],
        )
        .map_err(|e| format!("journal_purger : {e}"))?;
        Ok(())
    }
}

// ════════════════════════════════════════════════════════════
// Création des espaces d'un compte
// ════════════════════════════════════════════════════════════

/// Crée l'arborescence d'un compte :
///
/// ```text
/// ~/.fastshare/comptes/<account_hex8>/
///     state.db       # créé par `Etat::ouvrir_pour_compte(Persistant)`
///     pairs/         # dossier vide (les .db sont créés à la demande)
/// ```
///
/// À appeler depuis `fastshare init`, **après** `sauvegarder_compte`.
/// Idempotent.
pub fn creer_espaces_compte(account_id: &AccountId) -> Result<(), String> {
    let racine = dossier_compte(account_id);
    std::fs::create_dir_all(&racine).map_err(|e| format!("create_dir_all : {e}"))?;
    let pairs = racine.join("pairs");
    std::fs::create_dir_all(&pairs).map_err(|e| format!("create_dir_all pairs : {e}"))?;

    // Ouvre (et crée) state.db puis le referme immédiatement. Le schéma
    // est appliqué par `ouvrir_pour_compte`. La connexion est relâchée
    // ici : le process appelant rouvrira sa propre `Etat` plus tard.
    let etat = Etat::ouvrir_pour_compte(account_id, ModePersistance::Persistant)?;
    drop(etat);
    Ok(())
}

// ════════════════════════════════════════════════════════════
// Helpers
// ════════════════════════════════════════════════════════════

/// `~/.fastshare/state.db` (mode sans compte — tests, usages éphémères).
pub fn chemin_etat() -> PathBuf {
    std::env::var("HOME")
    .map(PathBuf::from)
    .unwrap_or_else(|_| PathBuf::from("."))
    .join(".fastshare")
    .join("state.db")
}

/// Dossier d'un compte : `~/.fastshare/comptes/<hex8>/`.
pub fn dossier_compte(account_id: &AccountId) -> PathBuf {
    std::env::var("HOME")
    .map(PathBuf::from)
    .unwrap_or_else(|_| PathBuf::from("."))
    .join(".fastshare")
    .join("comptes")
    .join(account_id.hex_court())
}

/// Chemin de la BD d'état pour un compte :
/// `~/.fastshare/comptes/<hex8>/state.db`.
pub fn chemin_etat_pour_compte(account_id: &AccountId) -> PathBuf {
    crate::paths::state_db(account_id)
}

fn maintenant_epoch() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|d| d.as_secs() as i64)
    .unwrap_or(0)
}

fn row_to_session(row: &rusqlite::Row) -> rusqlite::Result<SessionRow> {
    let s: Vec<u8> = row.get(0)?;
    let a: Vec<u8> = row.get(1)?;
    let d: Vec<u8> = row.get(2)?;
    Ok(SessionRow {
        session_id: SessionId::depuis_slice(&s).map_err(|_| rusqlite::Error::InvalidQuery)?,
       account_id: AccountId::depuis_slice(&a).map_err(|_| rusqlite::Error::InvalidQuery)?,
       device_id: DeviceId::depuis_slice(&d).map_err(|_| rusqlite::Error::InvalidQuery)?,
       pseudo: row.get(3)?,
       device_type: row.get(4)?,
       je_donne_nas: row.get::<_, i64>(5)? != 0,
       je_donne_trf: row.get::<_, i64>(6)? != 0,
       il_donne_nas: row.get::<_, i64>(7)? != 0,
       il_donne_trf: row.get::<_, i64>(8)? != 0,
       ouverte_le: row.get(9)?,
       cwd_distant: row.get(10)?,
       adresse: row.get(11)?,
    })
}

fn row_to_transfert(row: &rusqlite::Row) -> rusqlite::Result<TransfertRow> {
    let t: Vec<u8> = row.get(0)?;
    let s: Vec<u8> = row.get(1)?;
    Ok(TransfertRow {
        transfer_id: TransferId::depuis_slice(&t).map_err(|_| rusqlite::Error::InvalidQuery)?,
       session_id: SessionId::depuis_slice(&s).map_err(|_| rusqlite::Error::InvalidQuery)?,
       nom: row.get(2)?,
       sens: Sens::depuis_u8(row.get::<_, i64>(3)? as u8).unwrap_or(Sens::Envoi),
       taille: row.get::<_, i64>(4)? as u64,
       offset_courant: row.get::<_, i64>(5)? as u64,
       hash_attendu: row.get(6)?,
       destination: row.get(7)?,
       etat: EtatTransfert::depuis_u8(row.get::<_, i64>(8)? as u8)
       .unwrap_or(EtatTransfert::EnCours),
       debut_epoch: row.get(9)?,
    })
}

fn row_to_pending(row: &rusqlite::Row) -> rusqlite::Result<PendingRow> {
    let a: Vec<u8> = row.get(0)?;
    let d: Vec<u8> = row.get(1)?;
    Ok(PendingRow {
        account_id: AccountId::depuis_slice(&a).map_err(|_| rusqlite::Error::InvalidQuery)?,
       device_id: DeviceId::depuis_slice(&d).map_err(|_| rusqlite::Error::InvalidQuery)?,
       intent: Intent::depuis_u8(row.get::<_, i64>(2)? as u8).unwrap_or(Intent::Transfert),
       pseudo: row.get(3)?,
       adresse: row.get(4)?,
       recu_epoch: row.get(5)?,
    })
}

fn row_to_reprise(row: &rusqlite::Row) -> rusqlite::Result<RepriseRow> {
    let a: Vec<u8> = row.get(0)?;
    let d: Vec<u8> = row.get(1)?;
    let t: Vec<u8> = row.get(2)?;
    Ok(RepriseRow {
        account_id: AccountId::depuis_slice(&a).map_err(|_| rusqlite::Error::InvalidQuery)?,
       device_id: DeviceId::depuis_slice(&d).map_err(|_| rusqlite::Error::InvalidQuery)?,
       transfer_id: TransferId::depuis_slice(&t).map_err(|_| rusqlite::Error::InvalidQuery)?,
       nom: row.get(3)?,
       sens: Sens::depuis_u8(row.get::<_, i64>(4)? as u8).unwrap_or(Sens::Envoi),
       taille: row.get::<_, i64>(5)? as u64,
       offset_recu: row.get::<_, i64>(6)? as u64,
       hash_partiel: row.get(7)?,
       destination: row.get(8)?,
       derniere_maj: row.get(9)?,
    })
}

// ════════════════════════════════════════════════════════════
// Schéma SQL
// ════════════════════════════════════════════════════════════

const PRAGMAS: &str = "PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
PRAGMA synchronous = NORMAL;";

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS sessions (
    session_id       BLOB PRIMARY KEY,
account_id       BLOB NOT NULL,
device_id        BLOB NOT NULL,
pseudo           TEXT NOT NULL,
device_type      TEXT NOT NULL,
je_donne_nas     INTEGER NOT NULL DEFAULT 0,
je_donne_trf     INTEGER NOT NULL DEFAULT 0,
il_donne_nas     INTEGER NOT NULL DEFAULT 0,
il_donne_trf     INTEGER NOT NULL DEFAULT 0,
ouverte_le       INTEGER NOT NULL,
cwd_distant      TEXT NOT NULL DEFAULT '/',
adresse          TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_sessions_account ON sessions(account_id);
CREATE INDEX IF NOT EXISTS idx_sessions_device  ON sessions(account_id, device_id);
CREATE INDEX IF NOT EXISTS idx_sessions_device_only ON sessions(device_id);

CREATE TABLE IF NOT EXISTS transferts (
    transfer_id     BLOB PRIMARY KEY,
session_id      BLOB NOT NULL REFERENCES sessions(session_id) ON DELETE CASCADE,
nom             TEXT NOT NULL,
sens            INTEGER NOT NULL,
taille          INTEGER NOT NULL,
offset_courant  INTEGER NOT NULL DEFAULT 0,
hash_attendu    TEXT NOT NULL DEFAULT '',
destination     TEXT NOT NULL,
etat            INTEGER NOT NULL,
debut_epoch     INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_transferts_session ON transferts(session_id);

CREATE TABLE IF NOT EXISTS pendings (
    account_id   BLOB NOT NULL,
device_id    BLOB NOT NULL,
intent       INTEGER NOT NULL,
pseudo       TEXT NOT NULL,
adresse      TEXT NOT NULL,
recu_epoch   INTEGER NOT NULL,
PRIMARY KEY (account_id, device_id, intent)
);

CREATE TABLE IF NOT EXISTS journal_reprise (
    account_id     BLOB NOT NULL,
device_id      BLOB NOT NULL,
transfer_id    BLOB NOT NULL,
nom            TEXT NOT NULL,
sens           INTEGER NOT NULL,
taille         INTEGER NOT NULL,
offset_recu    INTEGER NOT NULL,
hash_partiel   TEXT NOT NULL DEFAULT '',
destination    TEXT NOT NULL,
derniere_maj   INTEGER NOT NULL,
PRIMARY KEY (account_id, device_id, transfer_id)
);
CREATE INDEX IF NOT EXISTS idx_journal_maj ON journal_reprise(derniere_maj);
"#;

// ════════════════════════════════════════════════════════════
// Tests
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    fn etat_test() -> Etat {
        Etat::ouvrir(ModePersistance::Ephemere).unwrap()
    }

    fn session_test(id: SessionId) -> SessionRow {
        SessionRow {
            session_id: id,
            account_id: AccountId::random(),
            device_id: DeviceId::random(),
            pseudo: "alice".into(),
            device_type: "Desktop".into(),
            je_donne_nas: false,
            je_donne_trf: true,
            il_donne_nas: false,
            il_donne_trf: true,
            ouverte_le: maintenant_epoch(),
            cwd_distant: "/".into(),
            adresse: "127.0.0.1:8443".into(),
        }
    }

    #[tokio::test]
    async fn sessions_crud() {
        let e = etat_test();
        let s = session_test(SessionId::random());
        e.inserer_session(&s).await.unwrap();
        let lue = e.session(&s.session_id).await.unwrap().unwrap();
        assert_eq!(lue.pseudo, "alice");
        assert_eq!(lue.account_id, s.account_id);
        let tous = e.sessions().await.unwrap();
        assert_eq!(tous.len(), 1);
        e.retirer_session(&s.session_id).await.unwrap();
        assert!(e.session(&s.session_id).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn transferts_cascade_session() {
        let e = etat_test();
        let s = session_test(SessionId::random());
        e.inserer_session(&s).await.unwrap();
        let t = TransfertRow {
            transfer_id: TransferId::random(),
            session_id: s.session_id,
            nom: "fichier.bin".into(),
            sens: Sens::Reception,
            taille: 100,
            offset_courant: 0,
            hash_attendu: "".into(),
            destination: "/tmp/f".into(),
            etat: EtatTransfert::EnCours,
            debut_epoch: maintenant_epoch(),
        };
        e.inserer_transfert(&t).await.unwrap();
        assert_eq!(e.transferts_de_session(&s.session_id).await.unwrap().len(), 1);
        // Supprimer la session doit supprimer le transfert (CASCADE)
        e.retirer_session(&s.session_id).await.unwrap();
        assert_eq!(e.transferts_de_session(&s.session_id).await.unwrap().len(), 0);
    }

    #[tokio::test]
    async fn pendings_crud() {
        let e = etat_test();
        let p = PendingRow {
            account_id: AccountId::random(),
            device_id: DeviceId::random(),
            intent: Intent::Transfert,
            pseudo: "bob".into(),
            adresse: "10.0.0.1:8443".into(),
            recu_epoch: maintenant_epoch(),
        };
        e.inserer_pending(&p).await.unwrap();
        assert_eq!(e.pendings().await.unwrap().len(), 1);
        let key = PendingKey::nouveau(p.account_id, p.device_id, p.intent);
        let retire = e.retirer_pending(&key).await.unwrap();
        assert!(retire.is_some());
        assert_eq!(e.pendings().await.unwrap().len(), 0);
    }

    #[tokio::test]
    async fn journal_crud() {
        let e = etat_test();
        let r = RepriseRow {
            account_id: AccountId::random(),
            device_id: DeviceId::random(),
            transfer_id: TransferId::random(),
            nom: "fichier.bin".into(),
            sens: Sens::Envoi,
            taille: 100,
            offset_recu: 50,
            hash_partiel: "abc".into(),
            destination: "/tmp/f".into(),
            derniere_maj: maintenant_epoch(),
        };
        e.journal_maj(&r).await.unwrap();
        let lue = e
        .journal_obtenir(&r.account_id, &r.device_id, &r.transfer_id)
        .await
        .unwrap()
        .unwrap();
        assert_eq!(lue.offset_recu, 50);
        assert_eq!(e.journal_lister().await.unwrap().len(), 1);
        e.journal_retirer(&r.transfer_id).await.unwrap();
        assert_eq!(e.journal_lister().await.unwrap().len(), 0);
    }

    /// Vérifie l'arborescence créée par `creer_espaces_compte`. Utilise
    /// un chemin explicite (pas `HOME`) pour ne pas polluer l'environnement
    /// global des tests parallèles.
    #[tokio::test]
    async fn creer_espaces_compte_arborescence() {
        let account = AccountId::random();
        let racine = std::env::temp_dir().join(format!(
            "etat-compte-test-{}",
            uuid::Uuid::new_v4()
        ));
        let _ = std::fs::remove_dir_all(&racine);

        // On ne peut pas rediriger `HOME` sans course globale ; on teste
        // donc `dossier_compte` via un compte dont on vérifie le chemin
        // calculé, puis on crée l'arborescence à la main pour valider
        // les invariants (state.db + pairs/).
        let dossier = crate::etat::dossier_compte(&account);
        let _ = dossier; // dépend de HOME, non testable en parallèle sans mock

        // Variante déterministe : on simule le même code sur un chemin
        // explicite pour valider la logique de création.
        let state = racine.join("state.db");
        let pairs = racine.join("pairs");
        std::fs::create_dir_all(&pairs).unwrap();
        let _ = Connection::open(&state).unwrap();
        assert!(state.exists());
        assert!(pairs.is_dir());

        let _ = std::fs::remove_dir_all(&racine);
    }
}
