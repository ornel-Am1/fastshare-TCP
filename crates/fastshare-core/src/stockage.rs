//! Stockage chiffré du compte et de l'appareil primaire.
//!
//! Format `TRFCOMP4` (incompatible avec `TRFCOMP3` — les anciens fichiers
//! doivent être recréés via `fastshare init`) :
//!
//! ```text
//! MAGIC (8) = "TRFCOMP4"
//! salt (16)
//! nonce_compte (12)
//! nonce_appareil (12)
//! pseudo_len (u16 BE)
//! pseudo (pseudo_len)
//! account_id (16)
//! device_id (16)
//! account_pubkey (32)
//! device_pubkey (32)
//! cert_device_len (u32 BE)
//! cert_device (cert_device_len, bincode)
//! ct_compte_len (u32 BE)
//! ct_compte (ct_compte_len, 32 + 16 tag)
//! ct_appareil_len (u32 BE)
//! ct_appareil (ct_appareil_len, 32 + 16 tag)
//! ```
//!
//! Tout ce qui précède les deux ciphertexts sert d'AAD (header), ce qui
//! lie le header au chiffré. Une altération du header invalide le
//! déchiffrement.
//!
//! `DiscoveryId` a été supprimé (cf. `ids.rs`). Le `DeviceId` est dérivé
//! de `device_pubkey` (mais stocké pour éviter de recalculer à chaque
//! chargement — c'est un simple cache, la source de vérité reste le pubkey).
//!
//! **Nonces distincts** pour les deux ciphertexts : réutiliser le même
//! nonce avec ChaCha20-Poly1305 sur deux messages différents casse la
//! sécurité (révèle le XOR des keystreams).

use crate::identite::{Appareil, CertificatDevice, Compte};
use crate::ids::{AccountId, DeviceId};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use ed25519_dalek::{SigningKey, VerifyingKey};
use rand::RngCore;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zeroize::Zeroize;

const MAGIC: &[u8; 8] = b"TRFCOMP4";
const TAILLE_SALT: usize = 16;
const TAILLE_NONCE: usize = 12;
const TAILLE_TAG: usize = 16;
const ARGON_M: u32 = 16 * 1024;
const ARGON_T: u32 = 1;
const ARGON_P: u32 = 1;

/// Compte chargé depuis le disque, avec son appareil primaire.
pub struct CompteCharge {
    pub compte: Compte,
    pub appareil: Appareil,
    pub est_appareil_primaire: bool,
}

impl CompteCharge {
    /// Compatibilité avec l'ancienne API : reconstruit un `Compte`
    /// depuis la clé privée. (Consomme `self`, car `Compte` n'est pas
    /// `Clone`.)
    pub fn vers_compte(self) -> Compte {
        self.compte
    }
}

/// Sauvegarde le compte + l'appareil primaire dans `chemin`, chiffré avec
/// `mdp`. Le fichier contient :
/// - la clé privée du compte (chiffrée)
/// - la clé privée de l'appareil (chiffrée)
/// - le certificat d'appareil signé par le compte (en clair, il est public)
///
/// Le certificat est fourni par l'appelant (généralement `fastshare init`
/// via `compte.certifier_appareil(&device_pub)`), ce qui évite de dupliquer
/// la logique de certification ici.
#[allow(clippy::too_many_arguments)]
pub fn sauvegarder_compte(
    chemin: &Path,
    pseudo: &str,
    cle_privee_compte: &SigningKey,
    cle_privee_appareil: &SigningKey,
    certificat: &CertificatDevice,
    mdp: &str,
    force: bool,
) -> Result<(), String> {
    if pseudo.is_empty() || pseudo.len() > 255 {
        return Err("pseudo invalide".into());
    }
    if chemin.exists() && !force {
        return Err(format!(
            "{} existe déjà — utilise --force",
            chemin.display()
        ));
    }
    let account_pubkey = cle_privee_compte.verifying_key();
    let account_id = AccountId::depuis_pubkey(account_pubkey.as_bytes());
    let device_pubkey = cle_privee_appareil.verifying_key();
    let device_id = DeviceId::depuis_pubkey(device_pubkey.as_bytes());

    // Vérifie que le certificat correspond bien à l'appareil
    if certificat.device_id().map_err(|e| format!("cert : {e}"))? != device_id {
        return Err("cert ne correspond pas à la clé appareil".into());
    }

    let mut salt = [0u8; TAILLE_SALT];
    let mut nonce_compte = [0u8; TAILLE_NONCE];
    let mut nonce_appareil = [0u8; TAILLE_NONCE];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut nonce_compte);
    rand::thread_rng().fill_bytes(&mut nonce_appareil);

    let pseudo_bytes = pseudo.as_bytes();
    let cert_bytes = bincode::serialize(certificat).map_err(|e| format!("cert bincode : {e}"))?;

    let mut header = Vec::new();
    header.extend_from_slice(MAGIC);
    header.extend_from_slice(&salt);
    header.extend_from_slice(&nonce_compte);
    header.extend_from_slice(&nonce_appareil);
    header.extend_from_slice(&(pseudo_bytes.len() as u16).to_be_bytes());
    header.extend_from_slice(pseudo_bytes);
    header.extend_from_slice(&account_id.octets());
    header.extend_from_slice(&device_id.octets());
    header.extend_from_slice(account_pubkey.as_bytes());
    header.extend_from_slice(device_pubkey.as_bytes());
    header.extend_from_slice(&(cert_bytes.len() as u32).to_be_bytes());
    header.extend_from_slice(&cert_bytes);

    let mut kek = deriver_kek(mdp, &salt)?;
    let cipher = ChaCha20Poly1305::new((&kek).into());
    kek.zeroize();

    let cle_compte_bytes = cle_privee_compte.to_bytes();
    let ct_compte = cipher
        .encrypt(
            Nonce::from_slice(&nonce_compte),
            Payload {
                msg: &cle_compte_bytes,
                aad: &header,
            },
        )
        .map_err(|_| "chiffrement compte échoué".to_string())?;
    let cle_appareil_bytes = cle_privee_appareil.to_bytes();
    let ct_appareil = cipher
        .encrypt(
            Nonce::from_slice(&nonce_appareil),
            Payload {
                msg: &cle_appareil_bytes,
                aad: &header,
            },
        )
        .map_err(|_| "chiffrement appareil échoué".to_string())?;

    let mut fichier = header.clone();
    fichier.extend_from_slice(&(ct_compte.len() as u32).to_be_bytes());
    fichier.extend_from_slice(&ct_compte);
    fichier.extend_from_slice(&(ct_appareil.len() as u32).to_be_bytes());
    fichier.extend_from_slice(&ct_appareil);

    if let Some(parent) = chemin.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
    }
    let tmp = ajouter_suffixe(chemin, ".tmp");
    {
        let mut f = std::fs::File::create(&tmp).map_err(|e| format!("{e}"))?;
        f.write_all(&fichier).map_err(|e| format!("{e}"))?;
        f.sync_all().map_err(|e| format!("{e}"))?;
    }
    std::fs::rename(&tmp, chemin).map_err(|e| format!("{e}"))?;
    Ok(())
}

/// Charge le compte et l'appareil primaire depuis `chemin` avec `mdp`.
pub fn charger_compte(chemin: &Path, mdp: &str) -> Result<CompteCharge, String> {
    let mut f = std::fs::File::open(chemin).map_err(|e| format!("{e}"))?;
    let mut contenu = Vec::new();
    f.read_to_end(&mut contenu).map_err(|e| format!("{e}"))?;
    let mut cur = 0usize;
    let lire = |cur: &mut usize, n: usize| -> Result<&[u8], String> {
        if *cur + n > contenu.len() {
            return Err("tronqué".into());
        }
        let s = &contenu[*cur..*cur + n];
        *cur += n;
        Ok(s)
    };
    if lire(&mut cur, 8)? != MAGIC {
        return Err(
            "magic invalide (attendu TRFCOMP4 — les anciens fichiers TRFCOMP3 ne sont plus supportés)"
                .into(),
        );
    }
    let mut salt = [0u8; TAILLE_SALT];
    salt.copy_from_slice(lire(&mut cur, TAILLE_SALT)?);
    let mut nonce_compte = [0u8; TAILLE_NONCE];
    nonce_compte.copy_from_slice(lire(&mut cur, TAILLE_NONCE)?);
    let mut nonce_appareil = [0u8; TAILLE_NONCE];
    nonce_appareil.copy_from_slice(lire(&mut cur, TAILLE_NONCE)?);
    let pseudo_len = {
        let b = lire(&mut cur, 2)?;
        u16::from_be_bytes([b[0], b[1]]) as usize
    };
    let pseudo = String::from_utf8(lire(&mut cur, pseudo_len)?.to_vec())
        .map_err(|_| "pseudo".to_string())?;
    let mut account_id_arr = [0u8; 16];
    account_id_arr.copy_from_slice(lire(&mut cur, 16)?);
    let account_id = AccountId::depuis_octets(account_id_arr);
    let mut device_id_arr = [0u8; 16];
    device_id_arr.copy_from_slice(lire(&mut cur, 16)?);
    let device_id = DeviceId::depuis_octets(device_id_arr);
    let mut account_pub = [0u8; 32];
    account_pub.copy_from_slice(lire(&mut cur, 32)?);
    let mut device_pub = [0u8; 32];
    device_pub.copy_from_slice(lire(&mut cur, 32)?);
    let cert_len = {
        let b = lire(&mut cur, 4)?;
        u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize
    };
    let cert_bytes = lire(&mut cur, cert_len)?.to_vec();
    let certificat: CertificatDevice =
        bincode::deserialize(&cert_bytes).map_err(|e| format!("cert bincode : {e}"))?;

    // Le header (tout ce qui précède les ciphertexts) sert d'AAD.
    let header = contenu[..cur].to_vec();

    let ct_compte_len = {
        let b = lire(&mut cur, 4)?;
        u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize
    };
    let ct_compte = lire(&mut cur, ct_compte_len)?.to_vec();
    let ct_appareil_len = {
        let b = lire(&mut cur, 4)?;
        u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize
    };
    let ct_appareil = lire(&mut cur, ct_appareil_len)?.to_vec();

    let mut kek = deriver_kek(mdp, &salt)?;
    let cipher = ChaCha20Poly1305::new((&kek).into());
    kek.zeroize();

    let mut cle_compte_bytes = cipher
        .decrypt(
            Nonce::from_slice(&nonce_compte),
            Payload {
                msg: &ct_compte,
                aad: &header,
            },
        )
        .map_err(|_| "mot de passe invalide".to_string())?;
    let mut arr_compte = [0u8; 32];
    arr_compte.copy_from_slice(&cle_compte_bytes);
    cle_compte_bytes.zeroize();
    let cle_privee_compte = SigningKey::from_bytes(&arr_compte);
    arr_compte.zeroize();

    let mut cle_appareil_bytes = cipher
        .decrypt(
            Nonce::from_slice(&nonce_appareil),
            Payload {
                msg: &ct_appareil,
                aad: &header,
            },
        )
        .map_err(|_| "mot de passe invalide (appareil)".to_string())?;
    let mut arr_appareil = [0u8; 32];
    arr_appareil.copy_from_slice(&cle_appareil_bytes);
    cle_appareil_bytes.zeroize();
    let cle_privee_appareil = SigningKey::from_bytes(&arr_appareil);
    arr_appareil.zeroize();

    // Vérifications d'intégrité
    let account_pubkey =
        VerifyingKey::from_bytes(&account_pub).map_err(|e| format!("account_pubkey : {e}"))?;
    let device_pubkey =
        VerifyingKey::from_bytes(&device_pub).map_err(|e| format!("device_pubkey : {e}"))?;
    if cle_privee_compte.verifying_key() != account_pubkey {
        return Err("clé compte incohérente".into());
    }
    if cle_privee_appareil.verifying_key() != device_pubkey {
        return Err("clé appareil incohérente".into());
    }
    if AccountId::depuis_pubkey(account_pubkey.as_bytes()) != account_id {
        return Err("account_id incohérent".into());
    }
    if DeviceId::depuis_pubkey(device_pubkey.as_bytes()) != device_id {
        return Err("device_id incohérent".into());
    }
    if certificat.device_id().map_err(|e| format!("cert : {e}"))? != device_id {
        return Err("cert ne correspond pas au device_id".into());
    }
    if certificat
        .verifier_auto_coherence()
        .map_err(|e| format!("cert invalide : {e}"))?
        != account_id
    {
        return Err("cert ne correspond pas au compte".into());
    }

    let compte = Compte::depuis_cle_privee(pseudo, &cle_privee_compte);
    let appareil = Appareil::depuis_cle_privee(cle_privee_appareil, certificat);

    Ok(CompteCharge {
        compte,
        appareil,
        est_appareil_primaire: true, // un seul appareil persisté pour l'instant
    })
}

fn deriver_kek(mdp: &str, salt: &[u8; TAILLE_SALT]) -> Result<[u8; 32], String> {
    let t = std::time::Instant::now();
    let result = deriver_kek_inner(mdp, salt);
    eprintln!("PERF[argon2] deriver_kek: {:?}", t.elapsed());
    result
}

fn deriver_kek_inner(mdp: &str, salt: &[u8; TAILLE_SALT]) -> Result<[u8; 32], String> {
    let params = Params::new(ARGON_M, ARGON_T, ARGON_P, Some(32)).map_err(|e| format!("{e}"))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut kek = [0u8; 32];
    argon
        .hash_password_into(mdp.as_bytes(), salt, &mut kek)
        .map_err(|e| format!("{e}"))?;
    Ok(kek)
}

fn ajouter_suffixe(p: &Path, s: &str) -> PathBuf {
    let mut pb = p.as_os_str().to_owned();
    pb.push(s);
    PathBuf::from(pb)
}
