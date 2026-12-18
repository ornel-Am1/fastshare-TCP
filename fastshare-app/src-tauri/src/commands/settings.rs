//! Commandes de settings, benchmark, historique, notifications, link.

use tauri::State;

use crate::config::{self, Config};
use crate::dto::*;
use crate::erreurs::{AppError, AppResult};
use crate::etat::EtatApp;

#[tauri::command]
pub async fn historique_lister() -> AppResult<Vec<EntreeHistDto>> {
    let list = crate::historique::lister();
    Ok(list
        .into_iter()
        .map(|h| EntreeHistDto {
            id: h.id,
            date: h.date,
            date_key: h.date_key,
            type_: h.type_,
            icon: h.icon,
            nom: h.nom,
            taille: h.taille,
            pair: h.pair,
            integrite: h.integrite,
        })
        .collect())
}

#[tauri::command]
pub async fn historique_vider() -> AppResult<()> {
    crate::historique::vider();
    Ok(())
}

#[tauri::command]
pub async fn notifications_lister() -> AppResult<Vec<NotifDto>> {
    Ok(vec![])
}

#[tauri::command]
pub async fn settings_load() -> AppResult<Config> {
    Ok(config::charger())
}

#[tauri::command]
pub async fn settings_save(config: Config) -> AppResult<()> {
    config::sauvegarder(&config).map_err(AppError::interne)
}

#[tauri::command]
pub async fn settings_reset() -> AppResult<()> {
    config::reinitialiser().map_err(AppError::interne)
}

#[tauri::command]
pub async fn lancer_benchmark(state: State<'_, EtatApp>) -> AppResult<BenchmarkDto> {
    let config = state.config_requise().await?;
    let cap = fastshare_core::capacites::Capacites::benchmark(&config.dossier_transferts);
    Ok(BenchmarkDto {
        lecture_mbs: cap.debit_lecture_mbs,
        ecriture_mbs: cap.debit_ecriture_mbs,
    })
}

#[tauri::command]
pub async fn lancer_benchmark_rafale(
    taille_mo: u64,
    state: State<'_, EtatApp>,
) -> AppResult<f64> {
    let config = state.config_requise().await?;
    let path = config.dossier_transferts.join(".fastshare_bench_rafale.tmp");
    let taille_octets = (taille_mo * 1024 * 1024) as usize;
    let buf = vec![0u8; taille_octets];
    let start = std::time::Instant::now();
    let mut f = std::fs::File::create(&path)
        .map_err(|e| AppError::interne(format!("create : {e}")))?;
    use std::io::Write;
    f.write_all(&buf)
        .map_err(|e| AppError::interne(format!("write : {e}")))?;
    f.sync_all()
        .map_err(|e| AppError::interne(format!("sync : {e}")))?;
    let elapsed = start.elapsed().as_secs_f64();
    let speed = if elapsed > 0.0 {
        (taille_mo as f64) / elapsed
    } else {
        0.0
    };
    let _ = std::fs::remove_file(&path);
    Ok(speed)
}

// ═══ Link d'appareil (non implémenté) ═══

#[tauri::command(rename_all = "snake_case")]
pub async fn link_demander(
    _account_id: String,
    _state: State<'_, EtatApp>,
) -> AppResult<()> {
    Err(AppError::non_implemente("Link d'appareil"))
}

#[tauri::command]
pub async fn link_accepter(_state: State<'_, EtatApp>) -> AppResult<()> {
    Err(AppError::non_implemente("Link d'appareil"))
}

#[tauri::command]
pub async fn link_refuser(_state: State<'_, EtatApp>) -> AppResult<()> {
    Ok(())
}
