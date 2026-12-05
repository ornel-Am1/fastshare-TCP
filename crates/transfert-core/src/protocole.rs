//! Protocole wire : [u32 BE len][bincode payload].
//! Format binaire compact (pas de JSON, pas de base64).

use crate::fichiers::Entree;
use crate::identite::{CertificatDevice, DiscoveryId};
use crate::offres::Offres;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const TAILLE_MAX: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Message {
    // ===== Session =====
    Hello {
        cert: CertificatDevice,
        discovery_id: DiscoveryId,
        pseudo: String,
        je_donne: Offres,
        /// "chat" | "transfert" | "periph" | None
        #[serde(default)]
        intent: Option<String>,
    },
    Accueil {
        pseudo: String,
        discovery_id: DiscoveryId,
        je_donne: Offres,
        device_type: String,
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
        sens: String,
        nom: String,
        chemin_distant: String,
        taille: u64,
        hash: String,
    },
    FichierOK,
    FichierChunk {
        data: Vec<u8>,
        dernier: bool,
    },
    FichierFin {
        ok: bool,
        message: String,
    },
    AnnulerFichier {
        nom: String,
    },
    PauseFichier {
        nom: String,
    },
    ReprendreFichier {
        nom: String,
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
            Message::FichierOK => "FICH_OK",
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
    r.read_exact(&mut lb).await?;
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
