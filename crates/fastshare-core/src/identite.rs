//! Identité cryptographique de FastShare.
//!
//! Hiérarchie (cf. `ids.rs`) :
//! - `Compte` : identité durable d'un utilisateur (clé Ed25519 maître).
//!   Son `AccountId` est dérivé de sa clé publique.
//! - `Appareil` : clé Ed25519 propre à une machine, certifiée par le compte.
//!   Son `DeviceId` est dérivé de sa clé publique.
//!
//! Le certificat d'appareil (`CertificatDevice`) est signé par la clé du
//! compte. Il ne contient **plus** de `DiscoveryId` (supprimé) ni de
//! `device_id: Uuid` (dérivé). Le message signé est :
//!
//! ```text
//! PREFIXE_CERT || device_type (u8) || account_pubkey (32) || device_pubkey (32)
//! ```
//!
//! Le `Hello` du protocole porte en plus une signature Ed25519 par la clé
//! de l'appareil sur `(session_id || pseudo || intent || nonce)`, ce qui lie
//! la session à l'appareil et empêche l'usurpation de `pseudo`/`session_id`
//! par un pair malveillant.
//!
//! L'`Accueil` du serveur est **symétriquement signé** : l'appareil serveur
//! signe `(session_id || nonce_client || pseudo_serveur || device_type)`.
//! Le client vérifie cette signature et en déduit `account_id`/`device_id`
//! du serveur (point 1 de la revue). Sans cela, l'authentification serait
//! unilatérale et un MITM pourrait se faire passer pour n'importe qui.

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};

// Réexports de compatibilité : `AccountId` et `DeviceId` vivent dans
// `ids.rs`. On les réexporte pour que `use fastshare_core::identite::AccountId`
// continue de compiler dans les binaires (CLI, Tauri) pas encore migrés.
pub use crate::ids::{AccountId, DeviceId};
// Import local (non réexporté) pour le reste du module.
use crate::ids::{Intent, SessionId};

pub const PREFIXE_CERT: &[u8] = b"FASTSHARE-CERT-V4";

/// Préfixe du message signé dans le `Hello` (preuve de possession de la
/// clé d'appareil pour une session donnée).
pub const PREFIXE_HELLO: &[u8] = b"FASTSHARE-HELLO-V1";

/// Préfixe du message signé dans l'`Accueil` (preuve de possession de la
/// clé d'appareil **serveur**, liée au nonce du client).
pub const PREFIXE_HELLO_REPLY: &[u8] = b"FASTSHARE-HELLO-REPLY-V1";

// ════════════════════════════════════════════════════════════
// Type d'appareil
// ════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[repr(u8)]
pub enum DeviceType {
    Desktop = 0,
    Laptop = 1,
    Phone = 2,
    Tablet = 3,
    Server = 4,
    RaspberryPi = 5,
    Unknown = 6,
}

impl Default for DeviceType {
    fn default() -> Self {
        DeviceType::Unknown
    }
}

impl DeviceType {
    pub fn detecter() -> Self {
        let os = std::env::consts::OS;
        let arch = std::env::consts::ARCH;
        match (os, arch) {
            ("android", _) | ("ios", _) => DeviceType::Phone,
            ("linux", "aarch64") | ("linux", "arm") => DeviceType::RaspberryPi,
            ("linux", _) => DeviceType::Desktop,
            ("macos", _) => DeviceType::Laptop,
            ("windows", _) => DeviceType::Desktop,
            _ => DeviceType::Unknown,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            DeviceType::Desktop => "Ordinateur",
            DeviceType::Laptop => "Portable",
            DeviceType::Phone => "Téléphone",
            DeviceType::Tablet => "Tablette",
            DeviceType::Server => "Serveur",
            DeviceType::RaspberryPi => "Raspberry Pi",
            DeviceType::Unknown => "Appareil",
        }
    }

    pub fn depuis_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(DeviceType::Desktop),
            1 => Some(DeviceType::Laptop),
            2 => Some(DeviceType::Phone),
            3 => Some(DeviceType::Tablet),
            4 => Some(DeviceType::Server),
            5 => Some(DeviceType::RaspberryPi),
            6 => Some(DeviceType::Unknown),
            _ => None,
        }
    }
}

// ════════════════════════════════════════════════════════════
// Compte (identité durable)
// ════════════════════════════════════════════════════════════

pub struct Compte {
    pub pseudo: String,
    pub cle_publique: VerifyingKey,
    pub account_id: AccountId,
    cle_privee: SigningKey,
}

impl Compte {
    pub fn creer(pseudo: impl Into<String>) -> Self {
        let cle_privee = SigningKey::generate(&mut OsRng);
        let cle_publique = cle_privee.verifying_key();
        let account_id = AccountId::depuis_pubkey(cle_publique.as_bytes());
        Self {
            pseudo: pseudo.into(),
            cle_publique,
            account_id,
            cle_privee,
        }
    }

    pub fn depuis_cle_privee(pseudo: String, cle_privee: &SigningKey) -> Self {
        let cle_publique = cle_privee.verifying_key();
        let account_id = AccountId::depuis_pubkey(cle_publique.as_bytes());
        Self {
            pseudo,
            cle_publique,
            account_id,
            cle_privee: cle_privee.clone(),
        }
    }

    pub fn signer(&self, msg: &[u8]) -> [u8; 64] {
        self.cle_privee.sign(msg).to_bytes()
    }

    /// Certifie une clé publique d'appareil. Le `DeviceId` n'est **pas**
    /// stocké : il est dérivé de `device_pubkey` par `verification.rs`.
    pub fn certifier_appareil(&self, device_pub: &VerifyingKey) -> CertificatDevice {
        let device_type = DeviceType::detecter();
        let device_pubkey = device_pub.to_bytes();
        let msg =
            construire_message_cert(device_type, self.cle_publique.as_bytes(), &device_pubkey);
        let signature = self.signer(&msg);
        CertificatDevice {
            device_type,
            account_pubkey: self.cle_publique.to_bytes().to_vec(),
            device_pubkey: device_pubkey.to_vec(),
            signature_compte: signature.to_vec(),
        }
    }

    /// Signe un `Hello` : preuve de possession de la clé d'appareil pour
    /// une session donnée. Appelé par le client.
    pub fn signer_hello(
        &self,
        appareil: &Appareil,
        session_id: SessionId,
        pseudo: &str,
        intent: Intent,
        nonce: &[u8; 32],
    ) -> Vec<u8> {
        let msg = construire_message_hello(session_id, pseudo, intent, nonce);
        appareil.signer(&msg).to_vec()
    }

    /// Signe un `Accueil` : preuve de possession de la clé d'appareil
    /// **serveur**, liée au nonce du client. Appelé par le serveur.
    ///
    /// Le message signé lie `session_id`, `nonce_client`, `pseudo_serveur`
    /// et `device_type_serveur` : le client vérifie que c'est bien le
    /// serveur attendu qui répond, et pas un MITM.
    pub fn signer_hello_reply(
        &self,
        appareil: &Appareil,
        session_id: SessionId,
        nonce_client: &[u8; 32],
        pseudo_serveur: &str,
        device_type_serveur: &str,
    ) -> Vec<u8> {
        let msg = construire_message_hello_reply(
            session_id,
            nonce_client,
            pseudo_serveur,
            device_type_serveur,
        );
        appareil.signer(&msg).to_vec()
    }
}

// ════════════════════════════════════════════════════════════
// Appareil (identité machine)
// ════════════════════════════════════════════════════════════

pub struct Appareil {
    pub cle_publique: VerifyingKey,
    pub certificat: CertificatDevice,
    cle_privee: SigningKey,
}

impl Appareil {
    pub fn generer(compte: &Compte) -> Self {
        let cle_privee = SigningKey::generate(&mut OsRng);
        let cle_publique = cle_privee.verifying_key();
        let certificat = compte.certifier_appareil(&cle_publique);
        Self {
            cle_publique,
            certificat,
            cle_privee,
        }
    }

    pub fn depuis_cle_privee(cle_privee: SigningKey, certificat: CertificatDevice) -> Self {
        let cle_publique = cle_privee.verifying_key();
        Self {
            cle_publique,
            certificat,
            cle_privee,
        }
    }

    pub fn signer(&self, msg: &[u8]) -> [u8; 64] {
        self.cle_privee.sign(msg).to_bytes()
    }

    pub fn device_id(&self) -> DeviceId {
        DeviceId::depuis_pubkey(self.cle_publique.as_bytes())
    }
}

// ════════════════════════════════════════════════════════════
// Certificat d'appareil
// ════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CertificatDevice {
    #[serde(default)]
    pub device_type: DeviceType,
    pub account_pubkey: Vec<u8>,
    pub device_pubkey: Vec<u8>,
    pub signature_compte: Vec<u8>,
}

impl CertificatDevice {
    /// Vérifie l'auto-cohérence du certificat (signature Ed25519 par la
    /// clé du compte sur le message `PREFIXE_CERT || device_type ||
    /// account_pubkey || device_pubkey`).
    pub fn verifier_auto_coherence(&self) -> Result<AccountId, String> {
        if self.account_pubkey.len() != 32
            || self.device_pubkey.len() != 32
            || self.signature_compte.len() != 64
        {
            return Err("tailles invalides".into());
        }
        let account_arr: [u8; 32] = self
            .account_pubkey
            .as_slice()
            .try_into()
            .map_err(|_| "account pubkey".to_string())?;
        let account_pub =
            VerifyingKey::from_bytes(&account_arr).map_err(|e| format!("account_pubkey : {e}"))?;
        let msg = construire_message_cert(
            self.device_type,
            &self.account_pubkey,
            &self.device_pubkey,
        );
        let sig_arr: [u8; 64] = self
            .signature_compte
            .as_slice()
            .try_into()
            .map_err(|_| "sig".to_string())?;
        let sig = Signature::from_bytes(&sig_arr);
        account_pub
            .verify(&msg, &sig)
            .map_err(|_| "signature Ed25519 invalide".to_string())?;
        Ok(AccountId::depuis_pubkey(&self.account_pubkey))
    }

    pub fn device_id(&self) -> Result<DeviceId, String> {
        if self.device_pubkey.len() != 32 {
            return Err("device_pubkey taille".into());
        }
        Ok(DeviceId::depuis_pubkey(&self.device_pubkey))
    }
}

// ════════════════════════════════════════════════════════════
// Vérification du Hello (côté serveur)
// ════════════════════════════════════════════════════════════

pub fn verifier_hello(
    cert: &CertificatDevice,
    session_id: SessionId,
    pseudo: &str,
    intent: Intent,
    nonce: &[u8; 32],
    signature: &[u8],
) -> Result<DeviceId, String> {
    if cert.device_pubkey.len() != 32 {
        return Err("device_pubkey taille".into());
    }
    if signature.len() != 64 {
        return Err("signature Hello taille".into());
    }
    let device_arr: [u8; 32] = cert
        .device_pubkey
        .as_slice()
        .try_into()
        .map_err(|_| "device_pubkey".to_string())?;
    let device_pub =
        VerifyingKey::from_bytes(&device_arr).map_err(|e| format!("device_pubkey : {e}"))?;
    let msg = construire_message_hello(session_id, pseudo, intent, nonce);
    let sig_arr: [u8; 64] = signature
        .try_into()
        .map_err(|_| "signature taille".to_string())?;
    let sig = Signature::from_bytes(&sig_arr);
    device_pub
        .verify(&msg, &sig)
        .map_err(|_| "signature Hello invalide".to_string())?;
    Ok(DeviceId::depuis_pubkey(&device_arr))
}

// ════════════════════════════════════════════════════════════
// Vérification de l'Accueil (côté client) — symétrique
// ════════════════════════════════════════════════════════════

/// Vérifie la signature de l'`Accueil` : l'appareil serveur prouve qu'il
/// possède la clé privée correspondant à `cert.device_pubkey`, et lie la
/// réponse à `session_id || nonce_client || pseudo_serveur ||
/// device_type_serveur`.
///
/// À appeler côté client après `cert.verifier_auto_coherence()`.
pub fn verifier_hello_reply(
    cert: &CertificatDevice,
    session_id: SessionId,
    nonce_client: &[u8; 32],
    pseudo_serveur: &str,
    device_type_serveur: &str,
    signature: &[u8],
) -> Result<DeviceId, String> {
    if cert.device_pubkey.len() != 32 {
        return Err("device_pubkey taille".into());
    }
    if signature.len() != 64 {
        return Err("signature HelloReply taille".into());
    }
    let device_arr: [u8; 32] = cert
        .device_pubkey
        .as_slice()
        .try_into()
        .map_err(|_| "device_pubkey".to_string())?;
    let device_pub =
        VerifyingKey::from_bytes(&device_arr).map_err(|e| format!("device_pubkey : {e}"))?;
    let msg = construire_message_hello_reply(
        session_id,
        nonce_client,
        pseudo_serveur,
        device_type_serveur,
    );
    let sig_arr: [u8; 64] = signature
        .try_into()
        .map_err(|_| "signature taille".to_string())?;
    let sig = Signature::from_bytes(&sig_arr);
    device_pub
        .verify(&msg, &sig)
        .map_err(|_| "signature HelloReply invalide".to_string())?;
    Ok(DeviceId::depuis_pubkey(&device_arr))
}

// ════════════════════════════════════════════════════════════
// Reconstruction des messages signés
// ════════════════════════════════════════════════════════════

pub fn construire_message_cert(
    device_type: DeviceType,
    account_pubkey: &[u8],
    device_pubkey: &[u8],
) -> Vec<u8> {
    let mut m =
        Vec::with_capacity(PREFIXE_CERT.len() + 1 + account_pubkey.len() + device_pubkey.len());
    m.extend_from_slice(PREFIXE_CERT);
    m.push(device_type as u8);
    m.extend_from_slice(account_pubkey);
    m.extend_from_slice(device_pubkey);
    m
}

pub fn construire_message_hello(
    session_id: SessionId,
    pseudo: &str,
    intent: Intent,
    nonce: &[u8; 32],
) -> Vec<u8> {
    let pseudo_bytes = pseudo.as_bytes();
    let mut m =
        Vec::with_capacity(PREFIXE_HELLO.len() + 16 + 2 + pseudo_bytes.len() + 1 + 32);
    m.extend_from_slice(PREFIXE_HELLO);
    m.extend_from_slice(&session_id.octets());
    m.extend_from_slice(&(pseudo_bytes.len() as u16).to_be_bytes());
    m.extend_from_slice(pseudo_bytes);
    m.push(intent as u8);
    m.extend_from_slice(nonce);
    m
}

/// Message signé dans un `Accueil`.
/// Format : `PREFIXE_HELLO_REPLY || session_id (16) || nonce_client (32) ||
/// pseudo_len (u16 BE) || pseudo || device_type_len (u16 BE) || device_type`.
pub fn construire_message_hello_reply(
    session_id: SessionId,
    nonce_client: &[u8; 32],
    pseudo_serveur: &str,
    device_type_serveur: &str,
) -> Vec<u8> {
    let pseudo_bytes = pseudo_serveur.as_bytes();
    let dt_bytes = device_type_serveur.as_bytes();
    let mut m = Vec::with_capacity(
        PREFIXE_HELLO_REPLY.len()
            + 16
            + 32
            + 2
            + pseudo_bytes.len()
            + 2
            + dt_bytes.len(),
    );
    m.extend_from_slice(PREFIXE_HELLO_REPLY);
    m.extend_from_slice(&session_id.octets());
    m.extend_from_slice(nonce_client);
    m.extend_from_slice(&(pseudo_bytes.len() as u16).to_be_bytes());
    m.extend_from_slice(pseudo_bytes);
    m.extend_from_slice(&(dt_bytes.len() as u16).to_be_bytes());
    m.extend_from_slice(dt_bytes);
    m
}

// ════════════════════════════════════════════════════════════
// Tests
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compte_cree_a_un_account_id_stable() {
        let c = Compte::creer("alice");
        assert_eq!(
            c.account_id,
            AccountId::depuis_pubkey(c.cle_publique.as_bytes())
        );
    }

    #[test]
    fn appareil_certifie_est_auto_coherent() {
        let compte = Compte::creer("alice");
        let appareil = Appareil::generer(&compte);
        let account_id = appareil.certificat.verifier_auto_coherence().unwrap();
        assert_eq!(account_id, compte.account_id);
    }

    #[test]
    fn hello_signature_valide() {
        let compte = Compte::creer("alice");
        let appareil = Appareil::generer(&compte);
        let session_id = SessionId::random();
        let nonce = [42u8; 32];
        let sig = compte.signer_hello(&appareil, session_id, "alice", Intent::Transfert, &nonce);
        let device_id = verifier_hello(
            &appareil.certificat,
            session_id,
            "alice",
            Intent::Transfert,
            &nonce,
            &sig,
        )
        .unwrap();
        assert_eq!(device_id, appareil.device_id());
    }

    #[test]
    fn hello_reply_signature_valide() {
        let compte = Compte::creer("bob");
        let appareil = Appareil::generer(&compte);
        let session_id = SessionId::random();
        let nonce_client = [7u8; 32];
        let sig = compte.signer_hello_reply(
            &appareil,
            session_id,
            &nonce_client,
            "bob",
            "Ordinateur",
        );
        let device_id = verifier_hello_reply(
            &appareil.certificat,
            session_id,
            &nonce_client,
            "bob",
            "Ordinateur",
            &sig,
        )
        .unwrap();
        assert_eq!(device_id, appareil.device_id());
    }

    #[test]
    fn hello_reply_nonce_different_rejete() {
        let compte = Compte::creer("bob");
        let appareil = Appareil::generer(&compte);
        let session_id = SessionId::random();
        let nonce_client = [7u8; 32];
        let sig = compte.signer_hello_reply(
            &appareil,
            session_id,
            &nonce_client,
            "bob",
            "Ordinateur",
        );
        let autre_nonce = [8u8; 32];
        assert!(verifier_hello_reply(
            &appareil.certificat,
            session_id,
            &autre_nonce,
            "bob",
            "Ordinateur",
            &sig,
        )
        .is_err());
    }

    #[test]
    fn hello_reply_pseudo_different_rejete() {
        let compte = Compte::creer("bob");
        let appareil = Appareil::generer(&compte);
        let session_id = SessionId::random();
        let nonce_client = [7u8; 32];
        let sig = compte.signer_hello_reply(
            &appareil,
            session_id,
            &nonce_client,
            "bob",
            "Ordinateur",
        );
        assert!(verifier_hello_reply(
            &appareil.certificat,
            session_id,
            &nonce_client,
            "eve",
            "Ordinateur",
            &sig,
        )
        .is_err());
    }
}
