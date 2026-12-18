//! Commandes liées aux sessions (ouverture, fermeture, chat, infos).

use tauri::State;

use fastshare_core::ids::Intent;

use crate::commands::parse_intent;
use crate::dto::*;
use crate::erreurs::{AppError, AppResult};
use crate::etat::EtatApp;

#[tauri::command(rename_all = "snake_case")]
pub async fn scanner(
    duree_s: u64,
    state: State<'_, EtatApp>,
) -> AppResult<Vec<PairDto>> {
    let compte = state.compte_requis().await?;
    let appareil = state.appareil_requis().await?;

    let pairs = fastshare_core::visibilite::scanner(
        std::time::Duration::from_secs(duree_s),
        Some(compte.account_id),
        Some(appareil.device_id()),
    )
    .await
    .map_err(|e| AppError::interne(format!("scan : {e}")))?;

    *state.pairs.write().await = pairs.clone();

    Ok(pairs
        .into_iter()
        .map(|p| PairDto {
            pseudo: p.pseudo,
            account_id: p.account_id.hex(),
            device_id: p.device_id.hex(),
            adresse: p.adresse.to_string(),
        })
        .collect())
}

#[tauri::command]
pub async fn visibilite_statut(state: State<'_, EtatApp>) -> AppResult<bool> {
    Ok(state.a_visibilite().await)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn session_ouvrir(
    account_id: Option<String>,
    device_id: Option<String>,
    intent: Option<String>,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    eprintln!("[SRV-OUVRIR] appelé account_id={:?} device_id={:?} intent={:?}", account_id, device_id, intent);
    let (addr, resolved_account, resolved_device) = {
        let pairs = state.pairs.read().await;
        let p = if let Some(acc) = account_id.as_deref() {
            pairs
                .iter()
                .find(|p| {
                    p.account_id.hex().starts_with(acc)
                        && device_id
                            .as_deref()
                            .map(|d| p.device_id.hex().starts_with(d))
                            .unwrap_or(true)
                })
                .ok_or_else(|| AppError::pair_introuvable(acc))?
        } else {
            pairs
                .first()
                .ok_or_else(|| AppError::pair_introuvable("(aucun)"))?
        };
        (p.adresse, p.account_id, p.device_id)
    };

    let config = state.config_requise().await?;
    if config
        .etat
        .session_de_compte(&resolved_account)
        .await
        .ok()
        .flatten()
        .is_some()
    {
        return Err(AppError::deja_connecte());
    }

    let compte = state.compte_requis().await?;
    let appareil = state.appareil_requis().await?;
    let manager = state.manager_requis().await?;
    let ui_tx = state.ui_tx.clone();
    let intent = parse_intent(intent.as_deref());

    let _ = resolved_device;
    let _ = ui_tx;  // plus utilisé dans ce chemin

    // ⚡ Attendre l'ouverture complète (timeout 10s)
    // Évite la race : le frontend reçoit Ok() AVANT que la session existe.
    tokio::time::timeout(
        std::time::Duration::from_secs(10),
        manager.ouvrir_client(addr, &compte, &appareil, intent),
    )
    .await
    .map_err(|_| AppError::timeout("ouverture de session"))?
    .map_err(|e| AppError::interne(format!("session : {e}")))?;

    eprintln!("[SRV-OUVRIR] session ouverte avec succès");
    Ok(())
}

#[tauri::command]
pub async fn session_fermer(
    pair_id: Option<String>,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    if let Some(s) = manager.resoudre(pair_id.as_deref().unwrap_or("")).await {
        let _ = manager.fermer(&s.pair_device_id).await;
    }
    Ok(())
}

#[tauri::command]
pub async fn sessions_actives(state: State<'_, EtatApp>) -> AppResult<Vec<SessionActiveDto>> {
    let manager = state.manager_requis().await?;
    let sessions = manager.sessions().await;
    Ok(sessions
        .into_iter()
        .map(|s| SessionActiveDto {
            account_id: s.pair_account_id.hex(),
            device_id: s.pair_device_id.hex(),
            pseudo: s.pair_pseudo.clone(),
        })
        .collect())
}

#[tauri::command]
pub async fn session_info(
    pair_id: Option<String>,
    state: State<'_, EtatApp>,
) -> AppResult<Option<SessionInfoDto>> {
    let manager = match state.manager_requis().await {
        Ok(m) => m,
        Err(_) => return Ok(None),
    };
    let Some(s) = manager.resoudre(pair_id.as_deref().unwrap_or("")).await else {
        return Ok(None);
    };
    let config = state.config_requise().await?;
    let Some(row) = config.etat.session(&s.session_id).await.ok().flatten() else {
        return Ok(None);
    };
    Ok(Some(SessionInfoDto {
        pair_pseudo: row.pseudo,
        pair_account_id: row.account_id.hex(),
        pair_device_id: row.device_id.hex(),
        je_donne: OffresDto {
            nas: row.je_donne_nas,
            transfert: row.je_donne_trf,
        },
        il_donne: OffresDto {
            nas: row.il_donne_nas,
            transfert: row.il_donne_trf,
        },
    }))
}

#[tauri::command]
pub async fn session_actuelle(
    pair_id: Option<String>,
    state: State<'_, EtatApp>,
) -> AppResult<Option<SessionInfoDto>> {
    session_info(pair_id, state).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn envoyer_texte(
    pair_id: Option<String>,
    id: String,
    contenu: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    let s = manager
        .resoudre(pair_id.as_deref().unwrap_or(""))
        .await
        .ok_or_else(AppError::session_absente)?;
    s.envoyer_texte(contenu, id)
        .await
        .map_err(AppError::interne)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn supprimer_texte(
    pair_id: Option<String>,
    id: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    let s = manager
        .resoudre(pair_id.as_deref().unwrap_or(""))
        .await
        .ok_or_else(AppError::session_absente)?;
    s.supprimer_texte(id).await.map_err(AppError::interne)
}

#[tauri::command]
pub async fn statut(state: State<'_, EtatApp>) -> AppResult<StatutDto> {
    let session_active = if let Ok(m) = state.manager_requis().await {
        !m.sessions().await.is_empty()
    } else {
        false
    };
    Ok(StatutDto {
        compte_charge: state.a_compte().await,
        serveur_actif: state.a_serveur().await,
        visibilite_active: state.a_visibilite().await,
        session_active,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub async fn connection_accepter(
    conn_id: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let parts: Vec<&str> = conn_id.split(':').collect();
    if parts.len() != 3 {
        return Err(AppError::interne("conn_id invalide"));
    }
    let account_id =
        fastshare_core::ids::AccountId::depuis_hex(parts[0]).ok_or_else(|| {
            AppError::interne("account_id invalide")
        })?;
    let device_id =
        fastshare_core::ids::DeviceId::depuis_hex(parts[1]).ok_or_else(|| {
            AppError::interne("device_id invalide")
        })?;
    let intent: Intent = parse_intent(Some(parts[2]));
    let key = fastshare_core::ids::PendingKey::nouveau(account_id, device_id, intent);
    let manager = state.manager_requis().await?;
    if manager.repondre_pending(&key, true).await {
        Ok(())
    } else {
        Err(AppError::interne("demande expirée ou déjà traitée"))
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn connection_refuser(
    conn_id: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let parts: Vec<&str> = conn_id.split(':').collect();
    if parts.len() != 3 {
        return Err(AppError::interne("conn_id invalide"));
    }
    let account_id =
        fastshare_core::ids::AccountId::depuis_hex(parts[0]).ok_or_else(|| {
            AppError::interne("account_id invalide")
        })?;
    let device_id =
        fastshare_core::ids::DeviceId::depuis_hex(parts[1]).ok_or_else(|| {
            AppError::interne("device_id invalide")
        })?;
    let intent: Intent = parse_intent(Some(parts[2]));
    let key = fastshare_core::ids::PendingKey::nouveau(account_id, device_id, intent);
    let manager = state.manager_requis().await?;
    let _ = manager.repondre_pending(&key, false).await;
    Ok(())
}


#[tauri::command]
pub async fn sessions_fermer_toutes(state: State<'_, EtatApp>) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    let sessions = manager.sessions().await;
    for s in sessions {
        let _ = manager.fermer(&s.pair_device_id).await;
    }
    Ok(())
}
