//! Gestion des fichiers : listing, hash, navigation, blacklist,
//! transferts raw (zéro-copie, pipeline hash/disque).
//!
//! Contrat V4 (cf. `protocole.rs`) :
//! - tous les messages de transfert portent `transfer_id: TransferId`
//! - `FichierDemande` porte `offset: u64` (0 = début, >0 = reprise)
//! - `FichierOK` porte `offset_accepte: u64` (confirmation récepteur)
//! - `chunk_size` est passé en paramètre (depuis `capacites`), plus de
//!   `CHUNK_SIZE` en dur sur le chemin critique.

use tokio::sync::mpsc;

use serde::{Deserialize, Serialize};
use blake3::Hasher as Blake3;
use std::path::{Path, PathBuf};

use crate::ids::{Sens, TransferId};

/// Taille de chunk par défaut si l'appelant passe 0 (fallback).
pub const CHUNK_SIZE: usize = 1 * 1024 * 1024;

/// Dossiers et fichiers jamais exposés, même si sous la racine.
/// L'utilisateur peut les retirer via --whitelist (v0.2).
const BLACKLIST: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".aws",
    ".password-store",
    ".pki",
    ".config/gh",
    ".config/Code",
    ".local/share/keyrings",
    ".mozilla",
    ".thunderbird",
    "Secret",
    "Secrets",
    "Wallet",
    ".bash_history",
    ".zsh_history",
    "id_rsa",
    "id_ed25519",
    "authorized_keys",
    "known_hosts",
    ".netrc",
    ".npmrc",
    ".pypirc",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entree {
    pub nom: String,
    pub taille: u64,
    pub dossier: bool,
}

/// État d'un transfert en cours **via le protocole Message (fallback)**.
/// Pour les gros fichiers, le mode raw (`recevoir_fichier_raw`) est utilisé
/// à la place — il ne passe pas par cette structure.
pub struct TransfertEnCours {
    pub nom: String,
    pub taille_attendue: u64,
    pub recu: u64,
    hasher: Blake3,
    fichier: tokio::fs::File,
    pub hash_attendu: String,
    pub destination: PathBuf,
    pub debut: std::time::Instant,
    dernier_prog: std::time::Instant,
}

impl TransfertEnCours {
    pub async fn nouveau(
        nom: String,
        taille: u64,
        hash: String,
        destination: PathBuf,
    ) -> Result<Self, String> {
        Self::nouveau_avec_capacity(nom, taille, hash, destination, 4 * 1024 * 1024).await
    }

    pub async fn nouveau_avec_capacity(
        nom: String,
        taille: u64,
        hash: String,
        destination: PathBuf,
        _bufwriter_capacity: usize,
    ) -> Result<Self, String> {
        if let Some(parent) = destination.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| e.to_string())?;
        }
        let fichier = tokio::fs::File::create(&destination)
            .await
            .map_err(|e| format!("create {} : {e}", destination.display()))?;
        Ok(Self {
            nom,
            taille_attendue: taille,
            recu: 0,
            hasher: Blake3::new(),
            fichier,
            hash_attendu: hash,
            destination,
            debut: std::time::Instant::now(),
            dernier_prog: std::time::Instant::now(),
        })
    }

    pub async fn ajouter(&mut self, chunk: &[u8]) -> Result<(), String> {
        use tokio::io::AsyncWriteExt;
        self.fichier
            .write_all(chunk)
            .await
            .map_err(|e| format!("write : {e}"))?;
        self.hasher.update(chunk);
        self.recu += chunk.len() as u64;
        Ok(())
    }

    /// Throttle UI : retourne true si on doit émettre un UiEvent (max 1 Hz).
    pub fn doit_emettre_prog(&mut self) -> bool {
        let now = std::time::Instant::now();
        if now.duration_since(self.dernier_prog) >= std::time::Duration::from_secs(1) {
            self.dernier_prog = now;
            true
        } else {
            false
        }
    }

    pub async fn finaliser(mut self) -> Result<(PathBuf, String), String> {
        use tokio::io::AsyncWriteExt;
        self.fichier
            .flush()
            .await
            .map_err(|e| format!("flush : {e}"))?;
        let hash: String = self.hasher.finalize().to_hex().to_string();
        let secs = self.debut.elapsed().as_secs_f64();
        let debit = if secs > 0.0 {
            (self.recu as f64 / 1_048_576.0) / secs
        } else {
            0.0
        };
        eprintln!(
            "[{}] ✅ {} : {} en {:.2}s ({:.1} Mo/s)",
            horodatage(),
            self.nom,
            format_taille(self.recu),
            secs,
            debit
        );
        if !self.hash_attendu.is_empty() && hash != self.hash_attendu {
            let _ = tokio::fs::remove_file(&self.destination).await;
            return Err(format!(
                "hash invalide (attendu {}, reçu {})",
                self.hash_attendu, hash
            ));
        }
        Ok((self.destination, hash))
    }
}

pub fn horodatage() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let h = (secs / 3600) % 24;
    let m = (secs / 60) % 60;
    let s = secs % 60;
    format!("{:02}:{:02}:{:02}", h, m, s)
}

pub fn hash_hex(data: &[u8]) -> String {
    blake3::hash(data).to_hex().to_string()
}

/// Convertit un chemin utilisateur (absolu ou relatif) en chemin réel.
pub fn resoudre(racine: &Path, cwd: &str, chemin: &str) -> Result<PathBuf, String> {
    let virtuel = if chemin.is_empty() {
        normaliser_virtuel(cwd)?
    } else if chemin.starts_with('/') {
        normaliser_virtuel(chemin)?
    } else {
        let base = if cwd.is_empty() { "/" } else { cwd };
        normaliser_virtuel(&format!("{}/{}", base.trim_end_matches('/'), chemin))?
    };

    let rel = virtuel.trim_start_matches('/');
    for black in BLACKLIST {
        if rel == *black || rel.starts_with(&format!("{black}/")) {
            return Err(format!("chemin interdit : /{rel}"));
        }
        for part in rel.split('/') {
            if part == *black {
                return Err(format!("dossier/fichier interdit : {part}"));
            }
        }
    }

    let reel = racine.join(rel);

    let canon_racine = racine
        .canonicalize()
        .unwrap_or_else(|_| racine.to_path_buf());
    let canon_reel = match reel.canonicalize() {
        Ok(p) => p,
        Err(_) => reel.clone(),
    };
    if !canon_reel.starts_with(&canon_racine) {
        return Err("chemin hors de la racine autorisée".into());
    }

    Ok(reel)
}

fn normaliser_virtuel(chemin: &str) -> Result<String, String> {
    let mut parts: Vec<String> = Vec::new();
    for p in chemin.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s.to_string()),
        }
    }
    Ok(format!("/{}", parts.join("/")))
}

pub fn lister(reel: &Path) -> Result<Vec<Entree>, String> {
    let mut out = Vec::new();
    let iter = std::fs::read_dir(reel).map_err(|e| format!("read_dir : {e}"))?;
    for e in iter {
        let e = e.map_err(|e| e.to_string())?;
        let meta = e.metadata().map_err(|e| e.to_string())?;
        out.push(Entree {
            nom: e.file_name().to_string_lossy().into_owned(),
            taille: meta.len(),
            dossier: meta.is_dir(),
        });
    }
    out.sort_by(|a, b| b.dossier.cmp(&a.dossier).then(a.nom.cmp(&b.nom)));
    Ok(out)
}

pub fn unique_dest(dir: &Path, nom: &str) -> PathBuf {
    let base = dir.join(nom);
    if !base.exists() {
        return base;
    }
    let p = Path::new(nom);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("fichier");
    let ext = p.extension().and_then(|s| s.to_str());
    for i in 1..10000 {
        let nom_new = match ext {
            Some(e) => format!("{stem}_{i}.{e}"),
            None => format!("{stem}_{i}"),
        };
        let p = dir.join(nom_new);
        if !p.exists() {
            return p;
        }
    }
    base
}

use crate::serveur::UiEvent;

/// Assainit un chemin relatif reçu d'un pair (destination d'un transfert).
pub fn assainir_relatif(chemin: &str) -> Result<PathBuf, String> {
    if chemin.is_empty() {
        return Err("chemin vide".into());
    }
    let p = Path::new(chemin);
    if p.is_absolute() {
        return Err("chemin absolu refusé".into());
    }
    for comp in p.components() {
        match comp {
            std::path::Component::Normal(_) => {}
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => return Err("traversée refusée".into()),
            _ => return Err("composant non autorisé".into()),
        }
    }
    Ok(p.to_path_buf())
}

pub fn format_taille(octets: u64) -> String {
    const K: u64 = 1024;
    const M: u64 = 1024 * 1024;
    const G: u64 = 1024 * 1024 * 1024;
    if octets >= G {
        format!("{:.1} Go", octets as f64 / G as f64)
    } else if octets >= M {
        format!("{:.1} Mo", octets as f64 / M as f64)
    } else if octets >= K {
        format!("{:.1} Ko", octets as f64 / K as f64)
    } else {
        format!("{} o", octets)
    }
}

pub fn parcourir_dossier(dir: &Path) -> Result<Vec<(PathBuf, String)>, String> {
    let mut out = Vec::new();
    fn walk(dir: &Path, base: &Path, out: &mut Vec<(PathBuf, String)>) -> Result<(), String> {
        for e in std::fs::read_dir(dir).map_err(|e| format!("read_dir {} : {e}", dir.display()))? {
            let e = e.map_err(|e| e.to_string())?;
            let p = e.path();
            if p.is_dir() {
                walk(&p, base, out)?;
            } else if p.is_file() {
                let rel = p.strip_prefix(base).map_err(|e| e.to_string())?;
                out.push((p.clone(), rel.to_string_lossy().replace('\\', "/")));
            }
        }
        Ok(())
    }
    walk(dir, dir, &mut out)?;
    Ok(out)
}

pub fn parcourir_recursif(base: &Path) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) -> Result<(), String> {
        for e in std::fs::read_dir(dir).map_err(|e| format!("read_dir {} : {e}", dir.display()))? {
            let e = e.map_err(|e| e.to_string())?;
            let p = e.path();
            if p.is_dir() {
                walk(&p, base, out)?;
            } else if p.is_file() {
                if let Ok(rel) = p.strip_prefix(base) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        Ok(())
    }
    walk(base, base, &mut out)?;
    Ok(out)
}

// ════════════════════════════════════════════════════════════
// ÉMETTEUR RAW — envoi par flux binaire, zéro-copie
// ════════════════════════════════════════════════════════════

/// Envoie un fichier en BINAIRE BRUT (pas de base64, pas de JSON par chunk).
/// Protocole : header `FichierDemande` → attente `FichierOK` → raw stream →
/// attente `FichierFin`.
///
/// `offset` : 0 pour un envoi complet, >0 pour reprendre à cet offset
/// (le récepteur peut réduire via `offset_accepte`).
/// `chunk_size` : taille de bloc (depuis `capacites`). 0 = défaut.
#[allow(clippy::too_many_arguments)]
pub async fn envoyer_fichier_raw<W, R>(
    path: &Path,
    nom_distant: &str,
    transfer_id: TransferId,
    offset: u64,
    chunk_size: usize,
    writer: &mut W,
    reader: &mut R,
    ui: &mpsc::Sender<UiEvent>,
    pair_pseudo: &str,
    token: tokio_util::sync::CancellationToken,
    pause: std::sync::Arc<crate::serveur::PauseState>,
) -> Result<(), String>
where
    W: tokio::io::AsyncWrite + Unpin,
    R: tokio::io::AsyncRead + Unpin,
{
    use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
    let debut = std::time::Instant::now();
    let chunk_size = if chunk_size == 0 {
        CHUNK_SIZE
    } else {
        chunk_size
    };
    let meta = tokio::fs::metadata(path)
        .await
        .map_err(|e| format!("stat : {e}"))?;
    let taille = meta.len();

    // 1. Header
    eprintln!(
        "[FICHIERS] 📤 envoi FichierDemande : {} ({} octets, offset={}, hash=vide)",
        nom_distant, taille, offset
    );
    crate::protocole::envoyer(
        writer,
        &crate::protocole::Message::FichierDemande {
            transfer_id,
            sens: Sens::Envoi,
            nom: nom_distant.into(),
            chemin_distant: "".into(),
            taille,
            hash: "".into(),
            offset,
        },
    )
    .await
    .map_err(|e| e.to_string())?;

    // 2. Attendre FichierOK (le récepteur peut réduire l'offset)
    let offset_accepte = match crate::protocole::recevoir(reader).await {
        Ok(crate::protocole::Message::FichierOK {
            transfer_id: tid,
            offset_accepte,
        }) if tid == transfer_id => offset_accepte,
        Ok(other) => return Err(format!("attendu FichierOK, reçu {:?}", other)),
        Err(e) => return Err(format!("attente OK : {e}")),
    };
    if offset_accepte > taille {
        return Err(format!(
            "offset_accepte ({offset_accepte}) > taille ({taille})"
        ));
    }

    // 3. Stream raw
    let mut fichier = tokio::fs::File::open(path)
        .await
        .map_err(|e| format!("open : {e}"))?;
    if offset_accepte > 0 {
        fichier
            .seek(std::io::SeekFrom::Start(offset_accepte))
            .await
            .map_err(|e| format!("seek : {e}"))?;
    }
    let mut buf = vec![0u8; chunk_size];
    let mut envoye = offset_accepte;
    let mut dernier_prog = std::time::Instant::now();

    loop {
        if token.is_cancelled() {
            return Err("annulé".into());
        }
        pause.wait_if_paused().await;

        let n = fichier
            .read(&mut buf)
            .await
            .map_err(|e| format!("read : {e}"))?;
        if n == 0 {
            break;
        }
        writer
            .write_all(&buf[..n])
            .await
            .map_err(|e| format!("write : {e}"))?;
        envoye += n as u64;

        if dernier_prog.elapsed().as_millis() >= 2000 || envoye >= taille {
            let _ = ui.try_send(UiEvent::ProgressionEnvoi {
                pair_pseudo: pair_pseudo.into(),
                nom: nom_distant.into(),
                envoye,
                total: taille,
            });
            dernier_prog = std::time::Instant::now();
        }
    }
    writer.flush().await.map_err(|e| format!("flush : {e}"))?;

    // 4. Attendre FichierFin
    match crate::protocole::recevoir(reader).await {
        Ok(crate::protocole::Message::FichierFin {
            transfer_id: tid,
            ok: true,
            ..
        }) if tid == transfer_id => {}
        Ok(crate::protocole::Message::FichierFin {
            ok: false, message, ..
        }) => {
            return Err(format!("rejet : {message}"))
        }
        Ok(other) => return Err(format!("attendu FichierFin, reçu {:?}", other)),
        Err(e) => return Err(format!("attente fin : {e}")),
    }

    let secs = debut.elapsed().as_secs_f64();
    let debit = if secs > 0.0 {
        (taille as f64 / 1_048_576.0) / secs
    } else {
        0.0
    };
    eprintln!(
        "[{}] ✅ envoi RAW terminé : {} en {:.2}s ({:.1} Mo/s)",
        horodatage(),
        nom_distant,
        secs,
        debit
    );

    let _ = ui.try_send(UiEvent::FichierEnvoye {
        pair_pseudo: pair_pseudo.into(),
        nom: nom_distant.into(),
    });
    Ok(())
}

/// Variante sans token/pause, utilisable depuis la boucle principale.
#[allow(clippy::too_many_arguments)]
pub async fn envoyer_fichier_raw_v2<W, R>(
    path: &Path,
    nom_distant: &str,
    transfer_id: TransferId,
    offset: u64,
    chunk_size: usize,
    writer: &mut W,
    reader: &mut R,
    ui: &mpsc::Sender<UiEvent>,
    pair_pseudo: &str,
) -> Result<(), String>
where
    W: tokio::io::AsyncWrite + Unpin,
    R: tokio::io::AsyncRead + Unpin,
{
    use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
    let debut = std::time::Instant::now();
    let chunk_size = if chunk_size == 0 {
        CHUNK_SIZE
    } else {
        chunk_size
    };
    let meta = tokio::fs::metadata(path)
        .await
        .map_err(|e| format!("stat : {e}"))?;
    let taille = meta.len();

    crate::protocole::envoyer(
        writer,
        &crate::protocole::Message::FichierDemande {
            transfer_id,
            sens: Sens::Envoi,
            nom: nom_distant.into(),
            chemin_distant: "".into(),
            taille,
            hash: "".into(),
            offset,
        },
    )
    .await
    .map_err(|e| e.to_string())?;

    let offset_accepte = match crate::protocole::recevoir(reader).await {
        Ok(crate::protocole::Message::FichierOK {
            transfer_id: tid,
            offset_accepte,
        }) if tid == transfer_id => offset_accepte,
        Ok(other) => return Err(format!("attendu FichierOK, reçu {:?}", other)),
        Err(e) => return Err(format!("attente OK : {e}")),
    };
    if offset_accepte > taille {
        return Err(format!(
            "offset_accepte ({offset_accepte}) > taille ({taille})"
        ));
    }

    let mut fichier = tokio::fs::File::open(path)
        .await
        .map_err(|e| format!("open : {e}"))?;
    if offset_accepte > 0 {
        fichier
            .seek(std::io::SeekFrom::Start(offset_accepte))
            .await
            .map_err(|e| format!("seek : {e}"))?;
    }
    let mut buf = vec![0u8; chunk_size];
    let mut envoye = offset_accepte;
    let mut dernier_prog = std::time::Instant::now();

    loop {
        let n = fichier
            .read(&mut buf)
            .await
            .map_err(|e| format!("read : {e}"))?;
        if n == 0 {
            break;
        }
        writer
            .write_all(&buf[..n])
            .await
            .map_err(|e| format!("write : {e}"))?;
        envoye += n as u64;
        if dernier_prog.elapsed().as_millis() >= 1000 || envoye >= taille {
            let _ = ui.try_send(UiEvent::ProgressionEnvoi {
                pair_pseudo: pair_pseudo.into(),
                nom: nom_distant.into(),
                envoye,
                total: taille,
            });
            dernier_prog = std::time::Instant::now();
        }
    }
    writer.flush().await.map_err(|e| format!("flush : {e}"))?;

    match crate::protocole::recevoir(reader).await {
        Ok(crate::protocole::Message::FichierFin {
            transfer_id: tid,
            ok: true,
            ..
        }) if tid == transfer_id => {}
        Ok(crate::protocole::Message::FichierFin {
            ok: false, message, ..
        }) => {
            return Err(format!("rejet : {message}"))
        }
        Ok(other) => return Err(format!("attendu FichierFin, reçu {:?}", other)),
        Err(e) => return Err(format!("attente fin : {e}")),
    }

    let secs = debut.elapsed().as_secs_f64();
    let debit = if secs > 0.0 {
        (taille as f64 / 1_048_576.0) / secs
    } else {
        0.0
    };
    eprintln!(
        "[{}] ✅ envoi RAW v2 : {} en {:.2}s ({:.1} Mo/s)",
        horodatage(),
        nom_distant,
        secs,
        debit
    );
    let _ = ui.try_send(UiEvent::FichierEnvoye {
        pair_pseudo: pair_pseudo.into(),
        nom: nom_distant.into(),
    });
    Ok(())
}

// ════════════════════════════════════════════════════════════
// RÉCEPTEUR RAW — pipeline hash/disque en deux tâches
// ════════════════════════════════════════════════════════════

/// Réception raw : lit les octets bruts à partir de `offset_accepte`,
/// hash en parallèle, écrit sur disque (append si reprise), vérifie le
/// hash, envoie `FichierFin`.
///
/// Pipeline : réseau → canal hash (spawn_blocking) + écriture disque async.
#[allow(clippy::too_many_arguments)]
pub async fn recevoir_fichier_raw<R, W>(
    reader: &mut R,
    writer: &mut W,
    nom: &str,
    transfer_id: TransferId,
    taille: u64,
    hash_attendu: &str,
    offset_demande: u64,
    chunk_size: usize,
    destination: &Path,
    ui: &mpsc::Sender<UiEvent>,
    pair_pseudo: &str,
    token: tokio_util::sync::CancellationToken,
    pause: std::sync::Arc<crate::serveur::PauseState>,
) -> Result<(PathBuf, String), String>
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let debut = std::time::Instant::now();
    let chunk_size = if chunk_size == 0 {
        CHUNK_SIZE
    } else {
        chunk_size
    };

    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| e.to_string())?;
    }

    // 1. Déterminer l'offset accepté (reprise si fichier partiel existant)
    let offset_accepte = if offset_demande > 0 && destination.exists() {
        match tokio::fs::metadata(destination).await {
            Ok(m) => offset_demande.min(m.len()),
            Err(_) => 0,
        }
    } else {
        0
    };

    // 2. Envoyer FichierOK
    crate::protocole::envoyer(
        writer,
        &crate::protocole::Message::FichierOK {
            transfer_id,
            offset_accepte,
        },
    )
    .await
    .map_err(|e| e.to_string())?;

    // 3. Ouvrir le fichier (append si reprise, truncate sinon)
    let mut fichier = tokio::fs::OpenOptions::new()
        .create(true)
        .append(offset_accepte > 0)
        .write(offset_accepte == 0)
        .truncate(offset_accepte == 0)
        .open(destination)
        .await
        .map_err(|e| format!("open : {e}"))?;

    // 4. Hash déporté
    let (hash_tx, hash_rx) = std::sync::mpsc::sync_channel::<bytes::Bytes>(32);
    let hash_handle = crate::runtime_session::spawn_blocking(move || {
        let mut h = Blake3::new();
        while let Ok(c) = hash_rx.recv() {
            h.update(&c);
        }
        h.finalize().to_hex().to_string()
    });

    // 5. Boucle réseau
    let mut buffer = bytes::BytesMut::with_capacity(chunk_size);
    let mut restant = taille - offset_accepte;
    let mut dernier_prog = std::time::Instant::now();

    while restant > 0 {
        if token.is_cancelled() {
            let _ = tokio::fs::remove_file(destination).await;
            return Err("annulé".into());
        }
        pause.wait_if_paused().await;

        let a_lire = std::cmp::min(restant as usize, chunk_size);
        buffer.reserve(a_lire);
        while buffer.len() < a_lire {
            let n = reader
                .read_buf(&mut buffer)
                .await
                .map_err(|e| format!("read : {e}"))?;
            if n == 0 {
                return Err(format!(
                    "connexion fermée à {}/{} octets",
                    taille - restant,
                    taille
                ));
            }
        }
        let chunk = buffer.split_to(a_lire).freeze();
        restant -= a_lire as u64;

        // Écriture disque (async)
        fichier
            .write_all(&chunk)
            .await
            .map_err(|e| format!("write : {e}"))?;

        // Hash (non-bloquant)
        match hash_tx.try_send(chunk.clone()) {
            Ok(()) => {}
            Err(std::sync::mpsc::TrySendError::Full(_)) => {
                tokio::task::block_in_place(|| {
                    let _ = hash_tx.send(chunk);
                });
            }
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => {
                return Err("thread hash terminé".into());
            }
        }

        if dernier_prog.elapsed().as_millis() >= 500 || restant == 0 {
            let _ = ui.try_send(UiEvent::ProgressionReception {
                pair_pseudo: pair_pseudo.into(),
                nom: nom.into(),
                recu: taille - restant,
                total: taille,
            });
            dernier_prog = std::time::Instant::now();
        }
    }

    fichier.flush().await.map_err(|e| format!("flush : {e}"))?;
    drop(fichier);
    drop(hash_tx);

    let hash_hex = hash_handle
        .await
        .map_err(|e| format!("hash join : {e}"))?;

    // 6. Vérification hash (uniquement si envoi complet, pas reprise)
    let hash_ok = if offset_accepte == 0 {
        hash_attendu.is_empty() || hash_attendu == hash_hex
    } else {
        // En reprise, on ne peut pas vérifier le hash complet ici ;
        // on fait confiance au pair (le journal de reprise gèrera
        // la vérification incrémentale dans une étape ultérieure).
        true
    };

    // 7. FichierFin
    let message = if hash_ok {
        hash_hex.clone()
    } else {
        format!("hash invalide (attendu {hash_attendu}, reçu {hash_hex})")
    };
    crate::protocole::envoyer(
        writer,
        &crate::protocole::Message::FichierFin {
            transfer_id,
            ok: hash_ok,
            message,
        },
    )
    .await
    .map_err(|e| e.to_string())?;

    if !hash_ok {
        eprintln!(
            "[FICHIERS] ❌ hash invalide : {} (attendu={}, recu={}, offset={})",
            nom, hash_attendu, hash_hex, offset_accepte
        );
        let _ = tokio::fs::remove_file(destination).await;
        return Err(format!(
            "hash invalide (attendu: {}, reçu: {})",
            if hash_attendu.is_empty() { "vide".to_string() } else { hash_attendu.to_string() },
            hash_hex
        ));
    }
    eprintln!(
        "[FICHIERS] ✅ réception OK : {} ({} octets, hash={})",
        nom, taille, hash_hex
    );

    let secs = debut.elapsed().as_secs_f64();
    let debit = if secs > 0.0 {
        (taille as f64 / 1_048_576.0) / secs
    } else {
        0.0
    };
    let notif = format!(
        "📎 fichier reçu : {} ({}) en {:.2}s ({:.1} Mo/s) ✓",
        nom,
        format_taille(taille),
        secs,
        debit
    );
    eprintln!(
        "[{}] ✅ réception RAW terminée : {} ({}) en {:.2}s ({:.1} Mo/s)",
        horodatage(),
        nom,
        format_taille(taille),
        secs,
        debit
    );
    let _ = crate::protocole::envoyer(
        writer,
        &crate::protocole::Message::Texte {
            contenu: notif,
            id: uuid::Uuid::new_v4().to_string(),
        },
    )
    .await;

    Ok((destination.to_path_buf(), hash_hex))
}

// ════════════════════════════════════════════════════════════
// OPÉRATIONS FILESYSTEM DISTANTES
// ════════════════════════════════════════════════════════════

pub async fn executer_op(
    racine: &Path,
    cwd: &str,
    op: &str,
    chemin: &str,
    arg: &str,
) -> (bool, String, Option<String>) {
    let path = match resoudre(racine, cwd, chemin) {
        Ok(p) => p,
        Err(e) => return (false, e, None),
    };

    match op {
        "cat" => match tokio::fs::read(&path).await {
            Ok(data) => {
                let contenu = String::from_utf8_lossy(&data).to_string();
                let tronque = if contenu.len() > 100_000 {
                    format!("{}...\n(tronqué à 100 Ko)", &contenu[..100_000])
                } else {
                    contenu
                };
                (true, String::new(), Some(tronque))
            }
            Err(e) => (false, format!("lecture : {e}"), None),
        },
        "head" => {
            let n: usize = arg.parse().unwrap_or(10);
            match tokio::fs::read(&path).await {
                Ok(data) => {
                    let texte = String::from_utf8_lossy(&data);
                    let contenu: String = texte.lines().take(n).collect::<Vec<_>>().join("\n");
                    (true, String::new(), Some(contenu))
                }
                Err(e) => (false, format!("lecture : {e}"), None),
            }
        }
        "stat" => match tokio::fs::metadata(&path).await {
            Ok(m) => {
                let type_str = if m.is_dir() { "dossier" } else { "fichier" };
                let mtime = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let sortie = format!(
                    "Chemin  : {}\nType    : {}\nTaille  : {} ({} octets)\nMtime   : {}",
                    path.display(),
                    type_str,
                    format_taille(m.len()),
                    m.len(),
                    mtime,
                );
                (true, String::new(), Some(sortie))
            }
            Err(e) => (false, format!("stat : {e}"), None),
        },
        "mkdir" => match tokio::fs::create_dir_all(&path).await {
            Ok(()) => (true, format!("dossier créé : {}", path.display()), None),
            Err(e) => (false, format!("mkdir : {e}"), None),
        },
        "rm" => match tokio::fs::remove_file(&path).await {
            Ok(()) => (true, format!("fichier supprimé : {}", path.display()), None),
            Err(e) => (false, format!("rm : {e}"), None),
        },
        "rmdir" => match tokio::fs::remove_dir_all(&path).await {
            Ok(()) => (true, format!("dossier supprimé : {}", path.display()), None),
            Err(e) => (false, format!("rmdir : {e}"), None),
        },
        "touch" => match tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .open(&path)
            .await
        {
            Ok(_) => (true, format!("touché : {}", path.display()), None),
            Err(e) => (false, format!("touch : {e}"), None),
        },
        "mv" | "cp" => {
            if arg.is_empty() {
                return (false, "usage: op <src> <dst>".into(), None);
            }
            let dst = match resoudre(racine, cwd, arg) {
                Ok(p) => p,
                Err(e) => return (false, e, None),
            };
            if op == "mv" {
                match tokio::fs::rename(&path, &dst).await {
                    Ok(()) => (
                        true,
                        format!("déplacé : {} → {}", path.display(), dst.display()),
                        None,
                    ),
                    Err(e) => (false, format!("mv : {e}"), None),
                }
            } else {
                match tokio::fs::copy(&path, &dst).await {
                    Ok(n) => (
                        true,
                        format!(
                            "copié : {} → {} ({} octets)",
                            path.display(),
                            dst.display(),
                            n
                        ),
                        None,
                    ),
                    Err(e) => (false, format!("cp : {e}"), None),
                }
            }
        }
        _ => (false, format!("op inconnue : {op}"), None),
    }
}
// FIN_FICHIERS_RS
