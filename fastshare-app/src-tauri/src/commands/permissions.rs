//! Commandes de permissions.
//!
//! **Toutes les permissions sont accordées dès la connexion.** Les
//! commandes `share_nas` / `share_transfert` restent pour compatibilité
//! (révocation possible), mais `session_demander_perm` est un no-op.

use tauri::State;

use fastshare_core::offres::Offres;

use crate::erreurs::AppResult;
use crate::etat::EtatApp;

#[tauri::command(rename_all = "snake_case")]
pub async fn share_nas(
    pair_id: Option<String>,
    actif: bool,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    modifier_perms(&state, pair_id, Some(actif), None).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn share_transfert(
    pair_id: Option<String>,
    actif: bool,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    modifier_perms(&state, pair_id, None, Some(actif)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn session_demander_perm(
    _pair_id: Option<String>,
    _intent: String,
    _state: State<'_, EtatApp>,
) -> AppResult<()> {
    // Toutes les permissions sont accordées dès la connexion.
    // Conservé pour compatibilité frontend, no-op.
    Ok(())
}

async fn modifier_perms(
    state: &State<'_, EtatApp>,
    pair_id: Option<String>,
    nas: Option<bool>,
    transfert: Option<bool>,
) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    let config = state.config_requise().await?;
    let s = manager
        .resoudre(pair_id.as_deref().unwrap_or(""))
        .await
        .ok_or_else(crate::erreurs::AppError::session_absente)?;
    let sid = s.session_id;
    let row = config
        .etat
        .session(&sid)
        .await
        .ok()
        .flatten()
        .ok_or_else(crate::erreurs::AppError::session_introuvable)?;
    let new_nas = nas.unwrap_or(row.je_donne_nas);
    let new_trf = transfert.unwrap_or(row.je_donne_trf);
    config
        .etat
        .maj_session_offres(&sid, new_nas, new_trf, row.il_donne_nas, row.il_donne_trf)
        .await
        .map_err(crate::erreurs::AppError::interne)?;
    let offres = Offres {
        nas: new_nas,
        transfert: new_trf,
    };
    s.envoyer_perm_update(offres)
        .await
        .map_err(crate::erreurs::AppError::interne)
}
