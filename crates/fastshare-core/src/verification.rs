//! Vérification cryptographique du certificat, du Hello et de l'Accueil.
//!
//! Toute la logique de construction/vérification des messages signés est
//! dans `identite.rs`. Ce module ne fait que réexporter des helpers
//! pratiques pour les appelants (`serveur.rs`, `client.rs`, `stockage.rs`).

use crate::identite::CertificatDevice;
use crate::ids::{AccountId, DeviceId, Intent, SessionId};

/// Vérifie le certificat de manière AUTO-COHÉRENTE.
pub fn verifier_certificat(cert: &CertificatDevice) -> Result<AccountId, String> {
    cert.verifier_auto_coherence()
}

/// Vérifie un `Hello` complet : certificat auto-cohérent + signature
/// de l'appareil sur `(session_id || pseudo || intent || nonce)`.
pub fn verifier_hello_complet(
    cert: &CertificatDevice,
    session_id: SessionId,
    pseudo: &str,
    intent: Intent,
    nonce: &[u8; 32],
    signature: &[u8],
) -> Result<(AccountId, DeviceId), String> {
    let account_id = verifier_certificat(cert)?;
    let device_id =
        crate::identite::verifier_hello(cert, session_id, pseudo, intent, nonce, signature)?;
    Ok((account_id, device_id))
}

/// Vérifie un `Accueil` complet (côté client, symétrique du Hello).
///
/// Retourne `(account_id, device_id)` du **serveur** si tout est valide.
/// Le client peut ensuite corréler avec `PairsStore` : si la paire est
/// inconnue, il doit refuser la session (politique par défaut).
pub fn verifier_hello_reply_complet(
    cert: &CertificatDevice,
    session_id: SessionId,
    nonce_client: &[u8; 32],
    pseudo_serveur: &str,
    device_type_serveur: &str,
    signature: &[u8],
) -> Result<(AccountId, DeviceId), String> {
    let account_id = verifier_certificat(cert)?;
    let device_id = crate::identite::verifier_hello_reply(
        cert,
        session_id,
        nonce_client,
        pseudo_serveur,
        device_type_serveur,
        signature,
    )?;
    Ok((account_id, device_id))
}

/// Retourne l'`AccountId` dérivé du certificat (raccourci).
pub fn account_id_du_cert(cert: &CertificatDevice) -> Result<AccountId, String> {
    if cert.account_pubkey.len() != 32 {
        return Err("account_pubkey invalide".to_string());
    }
    Ok(AccountId::depuis_pubkey(&cert.account_pubkey))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identite::{Appareil, Compte};

    #[test]
    fn verifier_certificat_ok() {
        let compte = Compte::creer("alice");
        let appareil = Appareil::generer(&compte);
        let account_id = verifier_certificat(&appareil.certificat).unwrap();
        assert_eq!(account_id, compte.account_id);
    }

    #[test]
    fn verifier_hello_complet_ok() {
        let compte = Compte::creer("alice");
        let appareil = Appareil::generer(&compte);
        let session_id = SessionId::random();
        let nonce = [1u8; 32];
        let sig = compte.signer_hello(&appareil, session_id, "alice", Intent::Transfert, &nonce);
        let (account_id, device_id) = verifier_hello_complet(
            &appareil.certificat,
            session_id,
            "alice",
            Intent::Transfert,
            &nonce,
            &sig,
        )
        .unwrap();
        assert_eq!(account_id, compte.account_id);
        assert_eq!(device_id, appareil.device_id());
    }

    #[test]
    fn verifier_hello_reply_complet_ok() {
        let compte = Compte::creer("bob");
        let appareil = Appareil::generer(&compte);
        let session_id = SessionId::random();
        let nonce_client = [2u8; 32];
        let sig = compte.signer_hello_reply(
            &appareil,
            session_id,
            &nonce_client,
            "bob",
            "Ordinateur",
        );
        let (account_id, device_id) = verifier_hello_reply_complet(
            &appareil.certificat,
            session_id,
            &nonce_client,
            "bob",
            "Ordinateur",
            &sig,
        )
        .unwrap();
        assert_eq!(account_id, compte.account_id);
        assert_eq!(device_id, appareil.device_id());
    }

    #[test]
    fn verifier_hello_reply_complet_rejette_nonce_invalide() {
        let compte = Compte::creer("bob");
        let appareil = Appareil::generer(&compte);
        let session_id = SessionId::random();
        let nonce_client = [2u8; 32];
        let sig = compte.signer_hello_reply(
            &appareil,
            session_id,
            &nonce_client,
            "bob",
            "Ordinateur",
        );
        let autre_nonce = [3u8; 32];
        assert!(verifier_hello_reply_complet(
            &appareil.certificat,
            session_id,
            &autre_nonce,
            "bob",
            "Ordinateur",
            &sig,
        )
        .is_err());
    }
}
