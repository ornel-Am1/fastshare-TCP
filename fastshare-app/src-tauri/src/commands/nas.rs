use tauri::State;
use crate::erreurs::{AppError, AppResult};
use crate::etat::EtatApp;
use fastshare_core::nas::NasExposure;

#[derive(serde::Serialize)]
pub struct NasExposureDto {
    pub mode: String,
    pub expose_all: bool,
    pub exposed: Vec<String>,
}

fn to_dto(c: &NasExposure) -> NasExposureDto {
    NasExposureDto { mode: c.mode.clone(), expose_all: c.expose_all, exposed: c.exposed.iter().cloned().collect() }
}

#[tauri::command]
pub async fn nas_get_exposure(state: State<'_, EtatApp>) -> AppResult<NasExposureDto> {
    let cfg = state.config_requise().await?;
    let g = cfg.nas_exposure.read().await;
    Ok(to_dto(&g))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn nas_set_mode(mode: String, state: State<'_, EtatApp>) -> AppResult<NasExposureDto> {
    let cfg = state.config_requise().await?;
    let mut g = cfg.nas_exposure.write().await;
    g.mode = match mode.as_str() { "hidden" => "hidden".into(), "authorized" => "authorized".into(), _ => "visible".into() };
    fastshare_core::nas::sauvegarder(&g, &nas_config_path()).map_err(AppError::interne)?;
    Ok(to_dto(&g))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn nas_set_expose_all(expose_all: bool, state: State<'_, EtatApp>) -> AppResult<NasExposureDto> {
    let cfg = state.config_requise().await?;
    let mut g = cfg.nas_exposure.write().await;
    g.expose_all = expose_all;
    fastshare_core::nas::sauvegarder(&g, &nas_config_path()).map_err(AppError::interne)?;
    Ok(to_dto(&g))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn nas_set_path_exposed(chemin: String, exposed: bool, state: State<'_, EtatApp>) -> AppResult<NasExposureDto> {
    let cfg = state.config_requise().await?;
    let mut g = cfg.nas_exposure.write().await;
    let c = fastshare_core::nas::normaliser(&chemin);
    if c == "/" { return Err(AppError::interne("chemin invalide")); }
    if exposed { g.exposed.insert(c); g.expose_all = false; }
    else { g.exposed.remove(&c); }
    fastshare_core::nas::sauvegarder(&g, &nas_config_path()).map_err(AppError::interne)?;
    Ok(to_dto(&g))
}

fn nas_config_path() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    std::path::PathBuf::from(home).join(".fastshare").join("nas_exposure.json")
}

#[derive(serde::Serialize)]
pub struct EntreeLocaleDto {
    pub nom: String,
    pub chemin: String, // virtuel
    pub dossier: bool,
    pub taille: u64,
    pub exposed: bool,
}

/// Liste le NAS local (vue propriétaire). Montre tout, avec l'état d'exposition.
#[tauri::command(rename_all = "snake_case")]
pub async fn nas_ls_local(chemin: String, state: State<'_, EtatApp>) -> AppResult<Vec<EntreeLocaleDto>> {
    let cfg = state.config_requise().await?;
    let racine = cfg.racine_nas.clone();
    let exposure = cfg.nas_exposure.read().await.clone();
    let virt = fastshare_core::nas::normaliser(&chemin);
    let reel = fastshare_core::fichiers::resoudre(&racine, "/", &virt)
        .map_err(|e| AppError::interne(e))?;
    let entries = fastshare_core::fichiers::lister(&reel).map_err(AppError::interne)?;
    let base = if virt == "/" { String::new() } else { virt.clone() };
    let mut out = Vec::new();
    for e in entries {
        // cacher les entrées blacklistées déjà filtrées par resoudre/lister? lister ne filtre pas blacklist; mais navigation sera bloquée.
        // On filtre les noms blacklistés simples.
        let child = if base.is_empty() { format!("/{}", e.nom) } else { format!("{}/{}", base, e.nom) };
        let exposed = exposure.expose_all || exposure.entree_visible(&child) && (exposure.exposed.contains(&child) || {
            // marqué exposé si sous dossier exposé ou expose_all
            exposure.expose_all
        });
        // compute exposed more accurately: explicit or inherited
        let exposed_effective = if exposure.expose_all { true } else {
            let mut acc = String::new();
            let mut inh = false;
            for part in child.trim_start_matches('/').split('/') {
                if acc.is_empty() { acc = format!("/{}", part); } else { acc = format!("{}/{}", acc, part); }
                if exposure.exposed.contains(&acc) { inh = true; break; }
            }
            inh
        };
        out.push(EntreeLocaleDto {
            nom: e.nom,
            chemin: child,
            dossier: e.dossier,
            taille: e.taille,
            exposed: exposed_effective,
        });
    }
    Ok(out)
}
