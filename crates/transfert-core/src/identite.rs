use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const PREFIXE_CERT: &[u8] = b"FASTSHARE-CERT-V3";  // ← V3 car le format change

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum DeviceType {
    Desktop,
    Laptop,
    Phone,
    Tablet,
    Server,
    RaspberryPi,
    Unknown,
}

impl Default for DeviceType { fn default() -> Self { DeviceType::Unknown } }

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AccountId([u8; 16]);

impl AccountId {
    pub fn hex(&self) -> String {
        self.0.iter().map(|b| format!("{:02x}", b)).collect()
    }
    pub fn hex_court(&self) -> String {
        self.hex()[..8].to_string()
    }
    pub fn octets(&self) -> [u8; 16] {
        self.0
    }
    pub fn depuis_octets(o: [u8; 16]) -> Self {
        Self(o)
    }
    pub fn depuis_hex(s: &str) -> Option<Self> {
        if s.len() != 32 {
            return None;
        }
        let mut out = [0u8; 16];
        for i in 0..16 {
            out[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
        }
        Some(Self(out))
    }
}

impl std::fmt::Display for AccountId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.hex())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DiscoveryId([u8; 16]);

impl DiscoveryId {
    pub fn random() -> Self {
        let mut b = [0u8; 16];
        OsRng.fill_bytes(&mut b);
        Self(b)
    }
    pub fn hex(&self) -> String {
        self.0.iter().map(|b| format!("{:02x}", b)).collect()
    }
    pub fn hex_court(&self) -> String {
        self.hex()[..8].to_string()
    }
    pub fn octets(&self) -> [u8; 16] {
        self.0
    }
    pub fn depuis_octets(o: [u8; 16]) -> Self {
        Self(o)
    }
    pub fn depuis_hex(s: &str) -> Option<Self> {
        if s.len() != 32 {
            return None;
        }
        let mut out = [0u8; 16];
        for i in 0..16 {
            out[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
        }
        Some(Self(out))
    }
}

impl std::fmt::Display for DiscoveryId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.hex())
    }
}

pub struct Compte {
    pub pseudo: String,
    pub cle_publique: VerifyingKey,
    pub account_id: AccountId,
    pub discovery_id: DiscoveryId,
    cle_privee: SigningKey,
}

impl Compte {
    pub fn creer(pseudo: impl Into<String>) -> Self {
        let cle_privee = SigningKey::generate(&mut OsRng);
        let cle_publique = cle_privee.verifying_key();
        let account_id = deriver_account_id(&cle_publique);
        let discovery_id = DiscoveryId::random();
        Self {
            pseudo: pseudo.into(),
            cle_publique,
            account_id,
            discovery_id,
            cle_privee,
        }
    }

    pub fn depuis_cle_privee(
        pseudo: String,
        cle_privee: &SigningKey,
        discovery_id: DiscoveryId,
    ) -> Self {
        let cle_publique = cle_privee.verifying_key();
        let account_id = deriver_account_id(&cle_publique);
        Self {
            pseudo,
            cle_publique,
            account_id,
            discovery_id,
            cle_privee: cle_privee.clone(),
        }
    }

    pub fn signer(&self, msg: &[u8]) -> [u8; 64] {
        self.cle_privee.sign(msg).to_bytes()
    }

    pub fn certifier_appareil(&self, device_pub: &VerifyingKey) -> CertificatDevice {
        let device_id = Uuid::new_v4();
        let device_pubkey = device_pub.to_bytes();
        let device_type = DeviceType::detecter();
        let msg = construire_message(device_id, device_type, &self.cle_publique.to_bytes(), &device_pubkey);
        let signature = self.signer(&msg);
        CertificatDevice {
            device_id,
            device_type,
            account_pubkey: self.cle_publique.to_bytes().to_vec(),
            device_pubkey: device_pubkey.to_vec(),
            signature_compte: signature.to_vec(),
        }
    }
}

pub fn deriver_account_id(cle: &VerifyingKey) -> AccountId {
    let mut h = Sha256::new();
    h.update(cle.as_bytes());
    let d = h.finalize();
    let mut id = [0u8; 16];
    id.copy_from_slice(&d[..16]);
    AccountId(id)
}

pub struct Appareil {
    pub cle_publique: VerifyingKey,
    pub certificat: CertificatDevice,
}

impl Appareil {
    pub fn generer(compte: &Compte) -> Self {
        let cle_privee = SigningKey::generate(&mut OsRng);
        let cle_publique = cle_privee.verifying_key();
        let certificat = compte.certifier_appareil(&cle_publique);
        Self {
            cle_publique,
            certificat,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CertificatDevice {
    pub device_id: Uuid,
    #[serde(default = "DeviceType::default")]
    pub device_type: DeviceType,
    pub account_pubkey: Vec<u8>,
    pub device_pubkey: Vec<u8>,
    pub signature_compte: Vec<u8>,
}

impl CertificatDevice {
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
        let msg = construire_message(self.device_id, self.device_type, &self.account_pubkey, &self.device_pubkey);
        let sig_arr: [u8; 64] = self
            .signature_compte
            .as_slice()
            .try_into()
            .map_err(|_| "sig".to_string())?;
        let sig = Signature::from_bytes(&sig_arr);
        account_pub
            .verify(&msg, &sig)
            .map_err(|_| "signature Ed25519 invalide".to_string())?;
        Ok(deriver_account_id(&account_pub))
    }
}

fn construire_message(device_id: Uuid, device_type: DeviceType, account_pubkey: &[u8], device_pubkey: &[u8]) -> Vec<u8> {
    let mut m = Vec::new();
    m.extend_from_slice(PREFIXE_CERT);
    m.extend_from_slice(device_id.as_bytes());
    m.push(device_type as u8);
    m.extend_from_slice(account_pubkey);
    m.extend_from_slice(device_pubkey);
    m
}
