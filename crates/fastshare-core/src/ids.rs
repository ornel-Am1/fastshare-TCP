//! Identifiants normalisés de FastShare.
//!
//! Hiérarchie à 4 niveaux, chacun avec une durée de vie distincte :
//!
//! ```text
//! AccountId (durable)
//!   └── DeviceId (durable, N par compte)
//!         └── SessionId (éphémère, 1 par connexion TLS)
//!               └── TransferId (éphémère/journalisé, N par session)
//! ```
//!
//! Règles :
//! - `AccountId` et `DeviceId` sont **dérivés** de clés publiques Ed25519
//!   (SHA-256 tronqué à 128 bits). Pas de persistance nécessaire : ils sont
//!   recalculables depuis le certificat / la clé.
//! - `SessionId` et `TransferId` sont **aléatoires** (`OsRng`). Ils ne
//!   survivent pas au process (sauf `TransferId` journalisé en mode
//!   persistant, cf. `etat.rs`).
//! - `DiscoveryId` a été **supprimé** : il identifiait une « installation »
//!   sans durée de vie claire, ce qui brouillait la reprise après coupure.
//!   La paire est identifiée par `(AccountId, DeviceId)`, la session par
//!   `SessionId`, le transfert par `TransferId`.
//!
//! Tous les IDs font 16 octets et implémentent `Display` (hex minuscule),
//! `FromStr` (hex), `Serialize`/`Deserialize` (compatibles bincode + JSON),
//! `Hash`, `Eq`, `Ord`. Ils sont stockés en `BLOB` dans SQLite.

use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::str::FromStr;

/// Taille commune à tous les IDs : 16 octets (128 bits).
pub const TAILLE_ID: usize = 16;

// ════════════════════════════════════════════════════════════
// Macro pour éviter de dupliquer 4× le même boilerplate
// ════════════════════════════════════════════════════════════

macro_rules! id_16_octets {
    ($nom:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub struct $nom([u8; TAILLE_ID]);

        impl $nom {
            /// Construit depuis des octets bruts (utilisé par la désérialisation
            /// bincode, SQLite, et les tests).
            pub const fn depuis_octets(o: [u8; TAILLE_ID]) -> Self {
                Self(o)
            }

            /// Construit depuis une slice de 16 octets (validation).
            pub fn depuis_slice(s: &[u8]) -> Result<Self, String> {
                if s.len() != TAILLE_ID {
                    return Err(format!(
                        "{} : taille attendue {}, reçue {}",
                        stringify!($nom),
                        TAILLE_ID,
                        s.len()
                    ));
                }
                let mut o = [0u8; TAILLE_ID];
                o.copy_from_slice(s);
                Ok(Self(o))
            }

            /// Génère un ID aléatoire (`OsRng`). Utilisé pour `SessionId`
            /// et `TransferId` uniquement — jamais pour `AccountId`/`DeviceId`.
            pub fn random() -> Self {
                let mut b = [0u8; TAILLE_ID];
                OsRng.fill_bytes(&mut b);
                Self(b)
            }

            /// Dérive depuis une clé publique via `SHA-256` tronqué.
            /// Utilisé pour `AccountId` et `DeviceId`.
            pub fn depuis_pubkey(pubkey: &[u8]) -> Self {
                let mut h = Sha256::new();
                h.update(pubkey);
                let d = h.finalize();
                let mut o = [0u8; TAILLE_ID];
                o.copy_from_slice(&d[..TAILLE_ID]);
                Self(o)
            }

            pub fn octets(&self) -> [u8; TAILLE_ID] {
                self.0
            }

            pub fn as_slice(&self) -> &[u8] {
                &self.0
            }

            pub fn hex(&self) -> String {
                self.0.iter().map(|b| format!("{:02x}", b)).collect()
            }

            pub fn hex_court(&self) -> String {
                self.hex()[..8].to_string()
            }

            pub fn depuis_hex(s: &str) -> Option<Self> {
                if s.len() != TAILLE_ID * 2 {
                    return None;
                }
                let mut o = [0u8; TAILLE_ID];
                for i in 0..TAILLE_ID {
                    o[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
                }
                Some(Self(o))
            }

            /// Zéro (utile pour les placeholders et les tests). Ne doit
            /// **jamais** être utilisé comme un vrai ID en production.
            pub const ZERO: Self = Self([0u8; TAILLE_ID]);

            pub fn est_zero(&self) -> bool {
                self.0 == [0u8; TAILLE_ID]
            }
        }

        impl fmt::Display for $nom {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.hex())
            }
        }

        impl fmt::Debug for $nom {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($nom), self.hex_court())
            }
        }

        impl FromStr for $nom {
            type Err = String;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::depuis_hex(s)
                    .ok_or_else(|| format!("{} : hex invalide ({})", stringify!($nom), s))
            }
        }

        impl AsRef<[u8]> for $nom {
            fn as_ref(&self) -> &[u8] {
                &self.0
            }
        }

        impl From<[u8; TAILLE_ID]> for $nom {
            fn from(o: [u8; TAILLE_ID]) -> Self {
                Self(o)
            }
        }

        impl From<$nom> for [u8; TAILLE_ID] {
            fn from(id: $nom) -> Self {
                id.0
            }
        }
    };
}

id_16_octets!(
    AccountId,
    "Identifiant **durable** d'un compte utilisateur.\n\
     Dérivé de `SHA-256(pubkey_compte)[..16]`. Stable à travers les\n\
     réinstallations, les redémarrages, et les appareils d'un même compte.\n\
     C'est la clé primaire de `pairs.json` et de toute autorisation durable."
);

id_16_octets!(
    DeviceId,
    "Identifiant **durable** d'un appareil d'un compte.\n\
     Dérivé de `SHA-256(pubkey_appareil)[..16]`. Stable à travers les\n\
     réinstallations de l'appareil (la clé Ed25519 est persistée dans\n\
     `stockage.rs`). Permet de distinguer plusieurs appareils d'un même\n\
     compte (multi-device) et de rattacher le journal de reprise à un\n\
     appareil précis."
);

id_16_octets!(
    SessionId,
    "Identifiant **éphémère** d'une session (une connexion TLS établie).\n\
     Généré par `OsRng` côté client au `Hello`, renvoyé par le serveur\n\
     dans l'`Accueil`. Ne survit pas à la fermeture de la session.\n\
     Utilisé pour référencer une session dans l'UI et les logs, et\n\
     comme clé de la table `sessions` (cf. `etat.rs`)."
);

id_16_octets!(
    TransferId,
    "Identifiant **éphémère mais journalisable** d'un transfert de fichier.\n\
     Généré par l'émetteur au `FichierDemande` (`OsRng`), renvoyé par le\n\
     récepteur dans `FichierOK`. Sert de clé de corrélation robuste pour\n\
     `FichierChunk`, `AnnulerFichier`, `PauseFichier`, `ReprendreFichier`\n\
     (remplace l'usage du `nom` de fichier comme identifiant).\n\
     En mode persistant, il est stocké dans `journal_reprise` pour\n\
     permettre la reprise après coupure (cf. `etat.rs`)."
);

// ════════════════════════════════════════════════════════════
// Enums typés (remplacent les `String` ad hoc du protocole)
// ════════════════════════════════════════════════════════════

/// Intention d'une connexion entrante. Remplace `intent: Option<String>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Intent {
    /// Session de chat seule (pas de transfert, pas de NAS).
    Chat = 0,
    /// Session de transfert de fichiers (pas de NAS).
    Transfert = 1,
    /// Session « périphérique » : accès NAS complet (ls, get, fs ops).
    Periph = 2,
}

impl Intent {
    pub fn depuis_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Intent::Chat),
            1 => Some(Intent::Transfert),
            2 => Some(Intent::Periph),
            _ => None,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Intent::Chat => "chat",
            Intent::Transfert => "transfert",
            Intent::Periph => "periph",
        }
    }
}

impl Default for Intent {
    fn default() -> Self {
        Intent::Transfert
    }
}

impl fmt::Display for Intent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl FromStr for Intent {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "chat" => Ok(Intent::Chat),
            "transfert" => Ok(Intent::Transfert),
            "periph" => Ok(Intent::Periph),
            other => Err(format!("intent inconnu : {other}")),
        }
    }
}

/// Sens d'un transfert. Remplace `sens: String` (`"envoi"` / `"get"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Sens {
    /// J'envoie le fichier à l'autre (je suis l'émetteur).
    Envoi = 0,
    /// Je reçois le fichier de l'autre (je suis le récepteur).
    Reception = 1,
}

impl Sens {
    pub fn depuis_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Sens::Envoi),
            1 => Some(Sens::Reception),
            _ => None,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Sens::Envoi => "envoi",
            Sens::Reception => "reception",
        }
    }
}

impl fmt::Display for Sens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl FromStr for Sens {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "envoi" => Ok(Sens::Envoi),
            "reception" | "get" => Ok(Sens::Reception),
            other => Err(format!("sens inconnu : {other}")),
        }
    }
}

/// État d'un transfert dans la table `transferts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum EtatTransfert {
    EnCours = 0,
    EnPause = 1,
    Annule = 2,
    Termine = 3,
}

impl EtatTransfert {
    pub fn depuis_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(EtatTransfert::EnCours),
            1 => Some(EtatTransfert::EnPause),
            2 => Some(EtatTransfert::Annule),
            3 => Some(EtatTransfert::Termine),
            _ => None,
        }
    }
}

// ════════════════════════════════════════════════════════════
// Clés composites
// ════════════════════════════════════════════════════════════

/// Clé d'une connexion en attente de décision utilisateur.
/// Remplace `pair_key: String` (`"{discovery}:{intent}"`) par un type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PendingKey {
    pub account_id: AccountId,
    pub device_id: DeviceId,
    pub intent: Intent,
}

impl PendingKey {
    pub fn nouveau(account_id: AccountId, device_id: DeviceId, intent: Intent) -> Self {
        Self {
            account_id,
            device_id,
            intent,
        }
    }
}

/// Clé du journal de reprise : identifie un transfert de manière stable
/// à travers les sessions (une nouvelle session peut reprendre un transfert
/// journalisé).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CleReprise {
    pub account_id: AccountId,
    pub device_id: DeviceId,
    pub transfer_id: TransferId,
}

impl CleReprise {
    pub fn nouveau(account_id: AccountId, device_id: DeviceId, transfer_id: TransferId) -> Self {
        Self {
            account_id,
            device_id,
            transfer_id,
        }
    }
}

// ════════════════════════════════════════════════════════════
// Tests
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_id_derive_est_stable() {
        let pubkey = [42u8; 32];
        let a = AccountId::depuis_pubkey(&pubkey);
        let b = AccountId::depuis_pubkey(&pubkey);
        assert_eq!(a, b);
    }

    #[test]
    fn account_id_derive_est_different_pour_pubkeys_differentes() {
        let a = AccountId::depuis_pubkey(&[1u8; 32]);
        let b = AccountId::depuis_pubkey(&[2u8; 32]);
        assert_ne!(a, b);
    }

    #[test]
    fn device_id_derive_est_stable() {
        let pubkey = [7u8; 32];
        assert_eq!(
            DeviceId::depuis_pubkey(&pubkey),
            DeviceId::depuis_pubkey(&pubkey)
        );
    }

    #[test]
    fn session_id_random_est_non_deterministe() {
        let a = SessionId::random();
        let b = SessionId::random();
        assert_ne!(a, b);
    }

    #[test]
    fn transfer_id_random_est_non_deterministe() {
        assert_ne!(TransferId::random(), TransferId::random());
    }

    #[test]
    fn hex_roundtrip() {
        let id = AccountId::random();
        let hex = id.hex();
        assert_eq!(hex.len(), 32);
        assert_eq!(AccountId::depuis_hex(&hex), Some(id));
    }

    #[test]
    fn hex_roundtrip_tous_les_types() {
        let a = AccountId::random();
        assert_eq!(AccountId::depuis_hex(&a.hex()), Some(a));
        let d = DeviceId::random();
        assert_eq!(DeviceId::depuis_hex(&d.hex()), Some(d));
        let s = SessionId::random();
        assert_eq!(SessionId::depuis_hex(&s.hex()), Some(s));
        let t = TransferId::random();
        assert_eq!(TransferId::depuis_hex(&t.hex()), Some(t));
    }

    #[test]
    fn depuis_hex_rejette_taille_invalide() {
        assert!(AccountId::depuis_hex("abcd").is_none());
        assert!(AccountId::depuis_hex("zz".repeat(16).as_str()).is_none());
    }

    #[test]
    fn depuis_slice_valide_la_taille() {
        assert!(AccountId::depuis_slice(&[0u8; 15]).is_err());
        assert!(AccountId::depuis_slice(&[0u8; 17]).is_err());
        assert!(AccountId::depuis_slice(&[0u8; 16]).is_ok());
    }

    #[test]
    fn from_str_roundtrip() {
        let id = DeviceId::random();
        let parsed: DeviceId = id.hex().parse().unwrap();
        assert_eq!(parsed, id);
    }

    #[test]
    fn zero_est_detecte() {
        assert!(AccountId::ZERO.est_zero());
        assert!(!AccountId::random().est_zero());
    }

    #[test]
    fn display_est_hex_court_pour_debug() {
        let id = SessionId::depuis_octets([0xab; 16]);
        assert_eq!(id.hex_court(), "abababab");
        assert_eq!(format!("{:?}", id), "SessionId(abababab)");
        assert_eq!(format!("{}", id), "abababababababababababababababab");
    }

    #[test]
    fn bincode_roundtrip() {
        let id = TransferId::random();
        let bytes = bincode::serialize(&id).unwrap();
        let back: TransferId = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back, id);
    }

    #[test]
    fn json_roundtrip() {
        let id = AccountId::random();
        let json = serde_json::to_string(&id).unwrap();
        let back: AccountId = serde_json::from_str(&json).unwrap();
        assert_eq!(back, id);
    }

    #[test]
    fn intent_roundtrip() {
        for i in [Intent::Chat, Intent::Transfert, Intent::Periph] {
            let s = i.label();
            let back: Intent = s.parse().unwrap();
            assert_eq!(back, i);
        }
    }

    #[test]
    fn intent_u8_roundtrip() {
        for i in [Intent::Chat, Intent::Transfert, Intent::Periph] {
            assert_eq!(Intent::depuis_u8(i as u8), Some(i));
        }
        assert_eq!(Intent::depuis_u8(99), None);
    }

    #[test]
    fn sens_roundtrip() {
        for s in [Sens::Envoi, Sens::Reception] {
            let label = s.label();
            let back: Sens = label.parse().unwrap();
            assert_eq!(back, s);
        }
    }

    #[test]
    fn sens_accepte_get_pour_compat() {
        assert_eq!("get".parse::<Sens>().unwrap(), Sens::Reception);
    }

    #[test]
    fn etat_transfert_u8_roundtrip() {
        for e in [
            EtatTransfert::EnCours,
            EtatTransfert::EnPause,
            EtatTransfert::Annule,
            EtatTransfert::Termine,
        ] {
            assert_eq!(EtatTransfert::depuis_u8(e as u8), Some(e));
        }
    }

    #[test]
    fn pending_key_egalite() {
        let k1 = PendingKey::nouveau(AccountId::random(), DeviceId::random(), Intent::Transfert);
        let k2 = PendingKey::nouveau(k1.account_id, k1.device_id, Intent::Transfert);
        let k3 = PendingKey::nouveau(k1.account_id, k1.device_id, Intent::Periph);
        assert_eq!(k1, k2);
        assert_ne!(k1, k3);
    }

    #[test]
    fn cle_reprise_egalite() {
        let c1 = CleReprise::nouveau(
            AccountId::random(),
            DeviceId::random(),
            TransferId::random(),
        );
        let c2 = CleReprise::nouveau(c1.account_id, c1.device_id, c1.transfer_id);
        assert_eq!(c1, c2);
    }

    #[test]
    fn ordre_est_deterministe() {
        let a = AccountId::depuis_octets([0u8; 16]);
        let b = AccountId::depuis_octets([1u8; 16]);
        assert!(a < b);
    }
}
