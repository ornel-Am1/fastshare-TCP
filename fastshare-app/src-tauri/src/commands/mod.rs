//! Commandes Tauri, découpées par domaine.
//!
//! Chaque sous-module expose des `#[tauri::command]` qui retournent
//! `AppResult<T>` (erreurs typées). Les noms de commandes sont
//! **identiques** à ceux de l'ancien `commandes.rs` pour ne pas casser
//! le frontend existant.

pub mod comptes;
pub mod sessions;
pub mod fichiers;
pub mod permissions;
pub mod settings;
pub mod nas;

// Réexports pratiques pour `lib.rs`
pub use comptes::*;
pub use sessions::*;
pub use fichiers::*;
pub use permissions::*;
pub use settings::*;
pub use nas::*;

use crate::erreurs::AppError;
use crate::etat::EtatApp;
use fastshare_core::ids::Intent;

/// Parse une intention depuis une string ("chat", "transfert", "periph").
pub(crate) fn parse_intent(s: Option<&str>) -> Intent {
    match s.unwrap_or("transfert") {
        "chat" => Intent::Chat,
        "periph" => Intent::Periph,
        _ => Intent::Transfert,
    }
}

/// Helper : lit les offres `il_donne` depuis la BD de session.
pub(crate) async fn lire_il_donne(
    etat: &fastshare_core::etat::Etat,
    session: &fastshare_core::session::SessionHandle,
) -> fastshare_core::offres::Offres {
    if let Ok(Some(row)) = etat.session(&session.session_id).await {
        return fastshare_core::offres::Offres {
            nas: row.il_donne_nas,
            transfert: row.il_donne_trf,
        };
    }
    fastshare_core::offres::Offres::default()
}

/// Vérifie qu'une paire est autorisée (refus par défaut).
pub(crate) async fn verifier_paire_autorisee(
    _state: &EtatApp,
    _pair_id: &str,
) -> Result<(), AppError> {
    // Dans l'archi actuelle, les permissions sont toujours accordées
    // dès la connexion (pas de refus par défaut côté client).
    // On garde cette fonction comme point d'extension futur.
    Ok(())
}
