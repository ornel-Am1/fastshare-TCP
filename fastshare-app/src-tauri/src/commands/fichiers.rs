//! Commandes liées aux fichiers (ls, get, envoi, fs ops).

use std::path::PathBuf;

use tauri::State;

use fastshare_core::ids::TransferId;

use crate::commands::lire_il_donne;
use crate::erreurs::{AppError, AppResult};
use crate::etat::EtatApp;

#[tauri::command(rename_all = "snake_case")]
pub async fn ls_distant(
    pair_id: Option<String>,
    chemin: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    let config = state.config_requise().await?;
    let s = manager
        .resoudre(pair_id.as_deref().unwrap_or(""))
        .await
        .ok_or_else(AppError::session_absente)?;
    let il = lire_il_donne(&config.etat, &s).await;
    if !il.nas {
        return Err(AppError::nas_non_accorde());
    }
    s.ls_distant(chemin).await.map_err(AppError::interne)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_fichier(
    pair_id: Option<String>,
    chemin: String,
    _dest: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    let config = state.config_requise().await?;
    let s = manager
        .resoudre(pair_id.as_deref().unwrap_or(""))
        .await
        .ok_or_else(AppError::session_absente)?;
    let il = lire_il_donne(&config.etat, &s).await;
    if !il.nas {
        return Err(AppError::nas_non_accorde());
    }
    let nom = std::path::Path::new(&chemin)
        .file_name()
        .and_then(|x| x.to_str())
        .unwrap_or("fichier")
        .to_string();
    let transfer_id = TransferId::random();
    s.get_fichier(transfer_id, nom, chemin)
        .await
        .map_err(AppError::interne)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_dossier(
    pair_id: Option<String>,
    chemin: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    let config = state.config_requise().await?;
    let s = manager
        .resoudre(pair_id.as_deref().unwrap_or(""))
        .await
        .ok_or_else(AppError::session_absente)?;
    let il = lire_il_donne(&config.etat, &s).await;
    if !il.nas {
        return Err(AppError::nas_non_accorde());
    }
    s.get_dossier(chemin).await.map_err(AppError::interne)
}

#[tauri::command]
pub async fn path_is_dir(chemin: String) -> AppResult<bool> {
    Ok(PathBuf::from(chemin).is_dir())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn envoyer_path(
    pair_id: Option<String>,
    chemin: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let path = PathBuf::from(&chemin);
    if path.is_dir() {
        envoyer_dossier(pair_id, chemin, state).await
    } else {
        envoyer_fichier(pair_id, chemin, state).await
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn envoyer_fichier(
    pair_id: Option<String>,
    chemin: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    let config = state.config_requise().await?;
    let s = manager
        .resoudre(pair_id.as_deref().unwrap_or(""))
        .await
        .ok_or_else(AppError::session_absente)?;
    let il = lire_il_donne(&config.etat, &s).await;
    if !il.transfert {
        return Err(AppError::transfert_non_accorde());
    }
    let path = PathBuf::from(&chemin);
    let nom = path
        .file_name()
        .and_then(|x| x.to_str())
        .unwrap_or("fichier")
        .to_string();
    let transfer_id = TransferId::random();
    s.envoyer_fichier(path, nom, transfer_id, 0)
        .await
        .map_err(AppError::interne)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn envoyer_dossier(
    pair_id: Option<String>,
    chemin: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    let config = state.config_requise().await?;
    let s = manager
        .resoudre(pair_id.as_deref().unwrap_or(""))
        .await
        .ok_or_else(AppError::session_absente)?;
    let il = lire_il_donne(&config.etat, &s).await;
    if !il.transfert {
        return Err(AppError::transfert_non_accorde());
    }
    let dir = PathBuf::from(&chemin);
    if !dir.is_dir() {
        return Err(AppError::chemin_invalide(format!(
            "{} n'est pas un dossier",
            chemin
        )));
    }
    let base_name = dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("dossier")
        .to_string();
    let fichiers = fastshare_core::fichiers::parcourir_dossier(&dir)
        .map_err(|e| AppError::interne(format!("parcours : {e}")))?;
    for (local, rel) in fichiers {
        let nom_distant = format!("{}/{}", base_name, rel);
        let transfer_id = TransferId::random();
        let _ = s.envoyer_fichier(local, nom_distant, transfer_id, 0).await;
    }
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn dossier_reception(state: State<'_, EtatApp>) -> AppResult<String> {
    let config = state.config_requise().await?;
    Ok(config.dossier_transferts.to_string_lossy().to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn fs_op(
    pair_id: Option<String>,
    op: String,
    chemin: String,
    arg: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    let config = state.config_requise().await?;
    let s = manager
        .resoudre(pair_id.as_deref().unwrap_or(""))
        .await
        .ok_or_else(AppError::session_absente)?;
    let il = lire_il_donne(&config.etat, &s).await;
    if !il.nas {
        return Err(AppError::nas_non_accorde());
    }
    s.fs_op(op, chemin, arg).await.map_err(AppError::interne)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn envoyer_fichier_vers(
    pair_id: Option<String>,
    chemin: String,
    chemin_distant: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    let config = state.config_requise().await?;
    let s = manager
        .resoudre(pair_id.as_deref().unwrap_or(""))
        .await
        .ok_or_else(AppError::session_absente)?;
    let il = lire_il_donne(&config.etat, &s).await;
    if !il.transfert {
        return Err(AppError::transfert_non_accorde());
    }
    let path = PathBuf::from(&chemin);
    if !path.is_file() {
        return Err(AppError::fichier_introuvable(&chemin));
    }
    let nom_local = path
        .file_name()
        .and_then(|x| x.to_str())
        .unwrap_or("fichier")
        .to_string();
    let nom_distant = if chemin_distant == "/" || chemin_distant.is_empty() {
        nom_local
    } else {
        format!("{}/{}", chemin_distant.trim_end_matches('/'), nom_local)
    };
    let transfer_id = TransferId::random();
    s.envoyer_fichier(path, nom_distant, transfer_id, 0)
        .await
        .map_err(AppError::interne)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn envoyer_dossier_vers(
    pair_id: Option<String>,
    chemin: String,
    chemin_distant: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    let config = state.config_requise().await?;
    let s = manager
        .resoudre(pair_id.as_deref().unwrap_or(""))
        .await
        .ok_or_else(AppError::session_absente)?;
    let il = lire_il_donne(&config.etat, &s).await;
    if !il.transfert {
        return Err(AppError::transfert_non_accorde());
    }
    let dir = PathBuf::from(&chemin);
    if !dir.is_dir() {
        return Err(AppError::chemin_invalide(format!(
            "{} n'est pas un dossier",
            chemin
        )));
    }
    let base_name = dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("dossier")
        .to_string();
    let prefixe = if chemin_distant == "/" || chemin_distant.is_empty() {
        base_name
    } else {
        format!("{}/{}", chemin_distant.trim_end_matches('/'), base_name)
    };
    let fichiers = fastshare_core::fichiers::parcourir_dossier(&dir)
        .map_err(|e| AppError::interne(format!("parcours : {e}")))?;
    for (local, rel) in fichiers {
        let nom_distant = format!("{}/{}", prefixe, rel);
        let transfer_id = TransferId::random();
        let _ = s.envoyer_fichier(local, nom_distant, transfer_id, 0).await;
    }
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn pause_transfert(
    pair_id: Option<String>,
    nom: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    let config = state.config_requise().await?;
    let s = manager
        .resoudre(pair_id.as_deref().unwrap_or(""))
        .await
        .ok_or_else(AppError::session_absente)?;
    let tid = config
        .etat
        .transferts_par_nom(&nom)
        .await
        .ok()
        .flatten()
        .map(|t| t.transfer_id)
        .ok_or_else(|| AppError::transfert_introuvable(&nom))?;
    s.pause(tid).await.map_err(AppError::interne)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reprendre_transfert(
    pair_id: Option<String>,
    nom: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    let config = state.config_requise().await?;
    let s = manager
        .resoudre(pair_id.as_deref().unwrap_or(""))
        .await
        .ok_or_else(AppError::session_absente)?;
    let tid = config
        .etat
        .transferts_par_nom(&nom)
        .await
        .ok()
        .flatten()
        .map(|t| t.transfer_id)
        .ok_or_else(|| AppError::transfert_introuvable(&nom))?;
    s.reprendre(tid).await.map_err(AppError::interne)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn annuler_transfert(
    pair_id: Option<String>,
    nom: String,
    state: State<'_, EtatApp>,
) -> AppResult<()> {
    let manager = state.manager_requis().await?;
    let config = state.config_requise().await?;
    let s = manager
        .resoudre(pair_id.as_deref().unwrap_or(""))
        .await
        .ok_or_else(AppError::session_absente)?;
    let tid = config
        .etat
        .transferts_par_nom(&nom)
        .await
        .ok()
        .flatten()
        .map(|t| t.transfer_id)
        .ok_or_else(|| AppError::transfert_introuvable(&nom))?;
    s.annuler(tid).await.map_err(AppError::interne)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ouvrir_dossier(chemin: String) -> AppResult<()> {
    let path = PathBuf::from(&chemin);
    let dir = if path.is_file() {
        path.parent()
            .map(|p| p.to_path_buf())
            .ok_or_else(|| AppError::chemin_invalide(format!("Pas de parent : {chemin}")))?
    } else {
        path
    };
    if !dir.exists() {
        return Err(AppError::chemin_invalide(format!(
            "Dossier introuvable : {}",
            dir.display()
        )));
    }
    std::process::Command::new("xdg-open")
        .arg(&dir)
        .spawn()
        .map_err(|e| AppError::interne(format!("xdg-open : {e}")))?;
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ouvrir_fichier(chemin: String) -> AppResult<()> {
    let path = PathBuf::from(&chemin);
    if !path.exists() {
        return Err(AppError::fichier_introuvable(&chemin));
    }
    std::process::Command::new("xdg-open")
        .arg(&path)
        .spawn()
        .map_err(|e| AppError::interne(format!("xdg-open : {e}")))?;
    Ok(())
}
