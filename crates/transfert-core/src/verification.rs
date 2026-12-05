//! Vérification cryptographique du certificat.
//! Mode "auto-cohérence" : on vérifie que le cert est signé par la clé
//! publique qu'il contient. Compatible avec des comptes différents.

use crate::identite::CertificatDevice;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};

/// Vérifie le certificat de manière AUTO-COHÉRENTE :
///   1. Signature valide avec account_pubkey du certificat
///   2. (Optionnel) On retourne l'AccountId dérivé
///
/// Pas besoin de la clé de l'autre côté — le cert se prouve lui-même.
pub fn verifier_certificat(cert: &CertificatDevice) -> Result<(), String> {
    // 1. Tailles
    if cert.account_pubkey.len() != 32 {
        return Err("account_pubkey != 32 octets".to_string());
    }
    if cert.device_pubkey.len() != 32 {
        return Err("device_pubkey != 32 octets".to_string());
    }
    if cert.signature_compte.len() != 64 {
        return Err("signature != 64 octets".to_string());
    }

    // 2. Extraire la clé publique du COMPTE
    let account_arr: [u8; 32] = cert
        .account_pubkey
        .as_slice()
        .try_into()
        .map_err(|_| "account_pubkey taille".to_string())?;
    let account_pubkey = VerifyingKey::from_bytes(&account_arr)
        .map_err(|e| format!("account_pubkey invalide : {e}"))?;

    // 3. Reconstruire le message signé
    let msg = construire_message(cert.device_id, cert.device_type, &cert.account_pubkey, &cert.device_pubkey);

    // 4. Vérifier la signature
    let sig_arr: [u8; 64] = cert
        .signature_compte
        .as_slice()
        .try_into()
        .map_err(|_| "signature taille".to_string())?;
    let sig = Signature::from_bytes(&sig_arr);
    account_pubkey
        .verify(&msg, &sig)
        .map_err(|_| "signature Ed25519 invalide".to_string())?;

    Ok(())
}

/// Retourne l'AccountId dérivé du certificat.
pub fn account_id_du_cert(cert: &CertificatDevice) -> Result<crate::identite::AccountId, String> {
    if cert.account_pubkey.len() != 32 {
        return Err("account_pubkey invalide".to_string());
    }
    let arr: [u8; 32] = cert
        .account_pubkey
        .as_slice()
        .try_into()
        .map_err(|_| "taille".to_string())?;
    let pk = VerifyingKey::from_bytes(&arr).map_err(|e| format!("{e}"))?;
    Ok(crate::identite::deriver_account_id(&pk))
}

fn construire_message(
    device_id: uuid::Uuid,
    device_type: crate::identite::DeviceType,
    account_pubkey: &[u8],
    device_pubkey: &[u8],
) -> Vec<u8> {
    let mut m = Vec::new();
    m.extend_from_slice(crate::identite::PREFIXE_CERT);
    m.extend_from_slice(device_id.as_bytes());
    m.push(device_type as u8);
    m.extend_from_slice(account_pubkey);
    m.extend_from_slice(device_pubkey);
    m
}
