//! Protocole wire V4 : `[u32 BE len][bincode payload]`.
//!
//! Changements par rapport à V3 :
//! - `Hello` porte `session_id` (généré par le client), `intent: Intent`
//!   (typé), `nonce: [u8;32]` et `signature: Vec<u8>` (preuve de possession
//!   de la clé d'appareil, cf. `identite::verifier_hello`).
//! - `Accueil` renvoie `session_id` (confirmé tel quel, collision = refus).
//! - Tous les messages de transfert portent `transfer_id: TransferId`
//!   (corrélation robuste, remplace l'usage du `nom`).
//! - `FichierDemande` porte `offset: u64` (0 = début, >0 = reprise),
//!   `FichierOK` porte `offset_accepte: u64` (confirmation côté récepteur).
//! - `DiscoveryId` supprimé (cf. `ids.rs`).
//! - `sens: String` → `sens: Sens` (enum typé).

use crate::fichiers::Entree;
use crate::identite::CertificatDevice;
use crate::ids::{Intent, Sens, SessionId, TransferId};
use crate::offres::Offres;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const TAILLE_MAX: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Message {
    // ===== Session =====
    Hello {
        cert: CertificatDevice,
        session_id: SessionId,
        pseudo: String,
        je_donne: Offres,
        intent: Intent,
        nonce: [u8; 32],
        signature: Vec<u8>,
    },
    Accueil {
        pseudo: String,
        session_id: SessionId,
        je_donne: Offres,
        device_type: String,
        /// Certificat de l appareil serveur (preuve d identite).
        cert: CertificatDevice,
        /// Nonce envoye par le client dans Hello (lie la reponse).
        nonce_client: [u8; 32],
        /// Signature de l appareil serveur sur
        /// (session_id || nonce_client || pseudo || device_type).
        signature: Vec<u8>,
    },
    Texte {
        contenu: String,
        id: String,
    },
    SupprimerTexte {
        id: String,
    },
    PermUpdate {
        je_donne: Offres,
    },
    Bye,

    // ===== Ping =====
    Ping {
        seq: u32,
    },
    Pong {
        seq: u32,
    },

    // ===== Listing =====
    LsDemande {
        chemin: String,
    },
    LsReponse {
        entrees: Vec<Entree>,
        erreur: Option<String>,
        chemin: String,
    },
    LsRecursifDemande {
        chemin: String,
    },
    LsRecursifReponse {
        fichiers: Vec<String>,
        erreur: Option<String>,
    },
    GetDossierDemande {
        chemin: String,
    },

    // ===== Fichiers =====
    FichierDemande {
        transfer_id: TransferId,
        sens: Sens,
        nom: String,
        chemin_distant: String,
        taille: u64,
        hash: String,
        /// Offset de reprise (0 = début).
        offset: u64,
    },
    FichierOK {
        transfer_id: TransferId,
        /// Offset accepté par le récepteur (peut être < `offset` demandé
        /// si le fichier partiel local est plus court).
        offset_accepte: u64,
    },
    FichierChunk {
        transfer_id: TransferId,
        data: Vec<u8>,
        dernier: bool,
    },
    FichierFin {
        transfer_id: TransferId,
        ok: bool,
        message: String,
    },
    AnnulerFichier {
        transfer_id: TransferId,
    },
    PauseFichier {
        transfer_id: TransferId,
    },
    ReprendreFichier {
        transfer_id: TransferId,
    },

    // ===== FS ops =====
    FsOpDemande {
        op: String,
        chemin: String,
        arg: String,
    },
    FsOpReponse {
        ok: bool,
        message: String,
        sortie: Option<String>,
    },

    // ===== Erreur =====
    Erreur {
        message: String,
    },
}

impl Message {
    pub fn type_str(&self) -> &'static str {
        match self {
            Message::Hello { .. } => "HELLO",
            Message::Accueil { .. } => "ACCUEIL",
            Message::Texte { .. } => "TEXTE",
            Message::SupprimerTexte { .. } => "SUPPR",
            Message::PermUpdate { .. } => "PERM",
            Message::Bye => "BYE",
            Message::Ping { .. } => "PING",
            Message::Pong { .. } => "PONG",
            Message::LsDemande { .. } => "LS_DEM",
            Message::LsReponse { .. } => "LS_REP",
            Message::LsRecursifDemande { .. } => "LSR_DEM",
            Message::LsRecursifReponse { .. } => "LSR_REP",
            Message::GetDossierDemande { .. } => "GETD_DEM",
            Message::FichierDemande { .. } => "FICH_DEM",
            Message::FichierOK { .. } => "FICH_OK",
            Message::FichierChunk { .. } => "CHUNK",
            Message::FichierFin { .. } => "FIN",
            Message::AnnulerFichier { .. } => "ANNUL",
            Message::PauseFichier { .. } => "PAUSE",
            Message::ReprendreFichier { .. } => "REPR",
            Message::FsOpDemande { .. } => "FSOP_D",
            Message::FsOpReponse { .. } => "FSOP_R",
            Message::Erreur { .. } => "ERR",
        }
    }
}

pub async fn envoyer<W: AsyncWrite + Unpin>(w: &mut W, msg: &Message) -> std::io::Result<()> {
    let bytes =
        bincode::serialize(msg).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    if bytes.len() > TAILLE_MAX {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("message trop grand : {} > {}", bytes.len(), TAILLE_MAX),
        ));
    }
    w.write_all(&(bytes.len() as u32).to_be_bytes()).await?;
    w.write_all(&bytes).await?;
    Ok(())
}

pub async fn recevoir<R: AsyncRead + Unpin>(r: &mut R) -> std::io::Result<Message> {
    let mut lb = [0u8; 4];
    let mut lus = 0usize;
    while lus < 4 {
        let n = r.read(&mut lb[lus..]).await?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "connexion fermée par le pair",
            ));
        }
        lus += n;
    }
    let len = u32::from_be_bytes(lb) as usize;
    if len == 0 || len > TAILLE_MAX {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("longueur invalide : {}", len),
        ));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf).await?;
    bincode::deserialize(&buf).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}
