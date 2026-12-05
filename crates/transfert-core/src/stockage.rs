use crate::identite::{deriver_account_id, AccountId, Compte, DiscoveryId};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use ed25519_dalek::{SigningKey, VerifyingKey};
use rand::RngCore;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zeroize::Zeroize;

const MAGIC: &[u8; 8] = b"TRFCOMP3";
const TAILLE_SALT: usize = 16;
const TAILLE_NONCE: usize = 12;
const TAILLE_TAG: usize = 16;
const ARGON_M: u32 = 64 * 1024;
const ARGON_T: u32 = 3;
const ARGON_P: u32 = 1;

pub struct CompteCharge {
    pub pseudo: String,
    pub account_id: AccountId,
    pub discovery_id: DiscoveryId,
    pub cle_publique: VerifyingKey,
    pub primary_device_pubkey: VerifyingKey,
    pub est_appareil_primaire: bool,
    cle_privee: SigningKey,
}

impl CompteCharge {
    pub fn vers_compte(&self) -> Compte {
        Compte::depuis_cle_privee(self.pseudo.clone(), &self.cle_privee, self.discovery_id)
    }
}

pub fn sauvegarder_compte(
    chemin: &Path,
    pseudo: &str,
    cle_privee: &SigningKey,
    discovery_id: DiscoveryId,
    primary_device_pubkey: &VerifyingKey,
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
    let cle_publique = cle_privee.verifying_key();
    let account_id = deriver_account_id(&cle_publique);
    let mut salt = [0u8; TAILLE_SALT];
    let mut nonce_bytes = [0u8; TAILLE_NONCE];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let pseudo_bytes = pseudo.as_bytes();
    let mut header = Vec::new();
    header.extend_from_slice(MAGIC);
    header.extend_from_slice(&salt);
    header.extend_from_slice(&nonce_bytes);
    header.extend_from_slice(&(pseudo_bytes.len() as u16).to_be_bytes());
    header.extend_from_slice(pseudo_bytes);
    header.extend_from_slice(&account_id.octets());
    header.extend_from_slice(&discovery_id.octets());
    header.extend_from_slice(cle_publique.as_bytes());
    header.extend_from_slice(primary_device_pubkey.as_bytes());
    let mut kek = deriver_kek(mdp, &salt)?;
    let cipher = ChaCha20Poly1305::new((&kek).into());
    kek.zeroize();
    let cle_privee_bytes = cle_privee.to_bytes();
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(
            nonce,
            Payload {
                msg: &cle_privee_bytes,
                aad: &header,
            },
        )
        .map_err(|_| "chiffrement échoué".to_string())?;
    let mut fichier = header.clone();
    fichier.extend_from_slice(&ciphertext);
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

pub fn charger_compte(
    chemin: &Path,
    mdp: &str,
    device_courant: &VerifyingKey,
) -> Result<CompteCharge, String> {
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
        return Err("magic invalide".into());
    }
    let mut salt = [0u8; TAILLE_SALT];
    salt.copy_from_slice(lire(&mut cur, TAILLE_SALT)?);
    let mut nonce_bytes = [0u8; TAILLE_NONCE];
    nonce_bytes.copy_from_slice(lire(&mut cur, TAILLE_NONCE)?);
    let pseudo_len = {
        let b = lire(&mut cur, 2)?;
        u16::from_be_bytes([b[0], b[1]]) as usize
    };
    let pseudo = String::from_utf8(lire(&mut cur, pseudo_len)?.to_vec())
        .map_err(|_| "pseudo".to_string())?;
    let mut account_id = [0u8; 16];
    account_id.copy_from_slice(lire(&mut cur, 16)?);
    let mut discovery_id = [0u8; 16];
    discovery_id.copy_from_slice(lire(&mut cur, 16)?);
    let mut cle_pub = [0u8; 32];
    cle_pub.copy_from_slice(lire(&mut cur, 32)?);
    let mut primary = [0u8; 32];
    primary.copy_from_slice(lire(&mut cur, 32)?);
    let ciphertext = lire(&mut cur, 32 + TAILLE_TAG)?.to_vec();
    let header = contenu[..cur - ciphertext.len()].to_vec();
    let mut kek = deriver_kek(mdp, &salt)?;
    let cipher = ChaCha20Poly1305::new((&kek).into());
    kek.zeroize();
    let nonce = Nonce::from_slice(&nonce_bytes);
    let cle_privee_bytes = cipher
        .decrypt(
            nonce,
            Payload {
                msg: &ciphertext,
                aad: &header,
            },
        )
        .map_err(|_| "mot de passe invalide".to_string())?;
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&cle_privee_bytes);
    let cle_privee = SigningKey::from_bytes(&arr);
    arr.zeroize();
    let cle_publique = VerifyingKey::from_bytes(&cle_pub).map_err(|e| format!("{e}"))?;
    let primary_device = VerifyingKey::from_bytes(&primary).map_err(|e| format!("{e}"))?;
    if cle_privee.verifying_key() != cle_publique {
        return Err("cle incohérente".into());
    }
    if deriver_account_id(&cle_publique) != AccountId::depuis_octets(account_id) {
        return Err("account incohérent".into());
    }
    Ok(CompteCharge {
        pseudo,
        account_id: AccountId::depuis_octets(account_id),
        discovery_id: DiscoveryId::depuis_octets(discovery_id),
        cle_publique,
        primary_device_pubkey: primary_device,
        est_appareil_primaire: primary_device == *device_courant,
        cle_privee,
    })
}

fn deriver_kek(mdp: &str, salt: &[u8; TAILLE_SALT]) -> Result<[u8; 32], String> {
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
