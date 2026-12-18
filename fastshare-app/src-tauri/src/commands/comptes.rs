//! Commandes liées aux comptes (création, chargement, liste, logout).

use std::path::PathBuf;
use std::sync::Arc;

use tauri::State;

use fastshare_core::stockage;

use crate::dto::*;
use crate::erreurs::{AppError, AppResult};
use crate::etat::EtatApp;

/// Cherche un port TCP libre à partir de `port_depart` (essaie 100 ports).
fn trouver_port_libre(port_depart: u16) -> u16 {
    for port in port_depart..port_depart + 100 {
        if std::net::TcpListener::bind(("0.0.0.0", port)).is_ok() {
            return port;
        }
    }
    port_depart
}

#[tauri::command]
pub async fn compte_creer(
    pseudo: String,
    state: State<'_, EtatApp>,
) -> AppResult<CompteInfoDto> {
    let t_total = std::time::Instant::now();
    let chemin = fastshare_core::paths::compte_fichier(&pseudo);
    if let Some(p) = chemin.parent() {
        std::fs::create_dir_all(p)
            .map_err(|e| AppError::interne(format!("create_dir_all : {e}")))?;
    }

    let cle_compte = ed25519_dalek::SigningKey::generate(&mut rand::rngs::OsRng);
    let cle_appareil = ed25519_dalek::SigningKey::generate(&mut rand::rngs::OsRng);
    let compte =
        fastshare_core::identite::Compte::depuis_cle_privee(pseudo.clone(), &cle_compte);
    let certificat = compte.certifier_appareil(&cle_appareil.verifying_key());
    let appareil = fastshare_core::identite::Appareil::depuis_cle_privee(
        cle_appareil.clone(),
        certificat.clone(),
    );

    let t_save = std::time::Instant::now();
    stockage::sauvegarder_compte(
        &chemin, &pseudo, &cle_compte, &cle_appareil, &certificat, "", true,
    )
    .map_err(|e| AppError::interne(format!("sauvegarde : {e}")))?;
    eprintln!("PERF[compte_creer] sauvegarde: {:?}", t_save.elapsed());

    // FIX 2 : pas de rechargement — on a déjà tout en mémoire.
    let compte = Arc::new(compte);
    let appareil = Arc::new(appareil);

    let mut info = CompteInfoDto {
        pseudo: compte.pseudo.clone(),
        account_id: compte.account_id.hex(),
        device_id: appareil.device_id().hex(),
            port: 0,
    };

    *state.compte.write().await = Some(compte.clone());
    *state.appareil.write().await = Some(appareil);

    let t_init = std::time::Instant::now();
    state.initialiser_compte(compte).await?;
    eprintln!("PERF[compte_creer] initialiser_compte: {:?}", t_init.elapsed());
    let t_svc = std::time::Instant::now();
    let port = demarrer_services(&state).await?;
    eprintln!("PERF[compte_creer] demarrer_services: {:?}", t_svc.elapsed());
    eprintln!("PERF[compte_creer] TOTAL: {:?}", t_total.elapsed());
    info.port = port;
    Ok(info)
}

#[tauri::command]
pub async fn compte_charger(
    chemin: String,
    state: State<'_, EtatApp>,
) -> AppResult<CompteInfoDto> {
    let t_total = std::time::Instant::now();
    let t_load = std::time::Instant::now();
    let charge = stockage::charger_compte(std::path::Path::new(&chemin), "")
        .map_err(|_| AppError::mdp_invalide())?;
    eprintln!("PERF[compte_charger] charger_compte: {:?}", t_load.elapsed());

    let compte = Arc::new(charge.compte);
    let appareil = Arc::new(charge.appareil);

    let mut info = CompteInfoDto {
        pseudo: compte.pseudo.clone(),
        account_id: compte.account_id.hex(),
        device_id: appareil.device_id().hex(),
            port: 0,
    };

    *state.compte.write().await = Some(compte.clone());
    *state.appareil.write().await = Some(appareil);

    let t_init = std::time::Instant::now();
    state.initialiser_compte(compte).await?;
    eprintln!("PERF[compte_charger] initialiser_compte: {:?}", t_init.elapsed());
    let t_svc = std::time::Instant::now();
    let port = demarrer_services(&state).await?;
    eprintln!("PERF[compte_charger] demarrer_services: {:?}", t_svc.elapsed());
    eprintln!("PERF[compte_charger] TOTAL: {:?}", t_total.elapsed());
    info.port = port;
    Ok(info)
}

#[tauri::command]
pub async fn compte_info(state: State<'_, EtatApp>) -> AppResult<Option<CompteInfoDto>> {
    let compte = match state.compte.read().await.as_ref() {
        Some(c) => c.clone(),
        None => return Ok(None),
    };
    let appareil = match state.appareil.read().await.as_ref() {
        Some(a) => a.clone(),
        None => return Ok(None),
    };
    Ok(Some(CompteInfoDto {
        pseudo: compte.pseudo.clone(),
        account_id: compte.account_id.hex(),
        device_id: appareil.device_id().hex(),
        port: 8443,
    }))
}

#[tauri::command]
pub async fn comptes_lister() -> AppResult<Vec<CompteListeDto>> {
    let home = std::env::var("HOME")
        .map_err(|e| AppError::interne(format!("HOME : {e}")))?;
    let dir = fastshare_core::paths::data_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };

    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("trfcompte") {
            continue;
        }
        match lire_header_compte(&path) {
            Ok((pseudo, account_id, device_id)) => out.push(CompteListeDto {
                pseudo,
                account_id,
                device_id,
                chemin: path.to_string_lossy().to_string(),
                est_valide: true,
            }),
            Err(_) => out.push(CompteListeDto {
                pseudo: "?".into(),
                account_id: "?".into(),
                device_id: "?".into(),
                chemin: path.to_string_lossy().to_string(),
                est_valide: false,
            }),
        }
    }
    out.sort_by(|a, b| a.pseudo.cmp(&b.pseudo));
    Ok(out)
}

#[tauri::command]
pub async fn logout(state: State<'_, EtatApp>) -> AppResult<()> {
    if let Ok(manager) = state.manager_requis().await {
        for s in manager.sessions().await {
            let _ = manager.fermer(&s.pair_device_id).await;
        }
    }
    if let Some(h) = state.serveur.write().await.take() {
        h.arreter();
    }
    if let Some(h) = state.visibilite.write().await.take() {
        h.arreter();
    }
    *state.compte.write().await = None;
    *state.appareil.write().await = None;
    *state.manager.write().await = None;
    *state.config.write().await = None;
    state.pairs.write().await.clear();
    Ok(())
}

// ─── helpers ───

fn lire_header_compte(path: &std::path::Path) -> Result<(String, String, String), String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut buf = [0u8; 8 + 16 + 12 + 12 + 2];
    f.read_exact(&mut buf).map_err(|e| e.to_string())?;
    if &buf[0..8] != b"TRFCOMP4" {
        return Err("magic invalide".into());
    }
    let pseudo_len = u16::from_be_bytes([buf[48], buf[49]]) as usize;
    let mut pseudo_buf = vec![0u8; pseudo_len + 32];
    f.read_exact(&mut pseudo_buf).map_err(|e| e.to_string())?;
    let pseudo = String::from_utf8_lossy(&pseudo_buf[..pseudo_len]).to_string();
    let account_id: [u8; 16] = pseudo_buf[pseudo_len..pseudo_len + 16]
        .try_into()
        .map_err(|_| "account_id".to_string())?;
    let device_id: [u8; 16] = pseudo_buf[pseudo_len + 16..pseudo_len + 32]
        .try_into()
        .map_err(|_| "device_id".to_string())?;
    let hex = |b: &[u8; 16]| b.iter().map(|x| format!("{:02x}", x)).collect::<String>();
    Ok((pseudo, hex(&account_id), hex(&device_id)))
}

async fn demarrer_services(state: &State<'_, EtatApp>) -> AppResult<u16> {
    let compte = state.compte_requis().await?;
    let appareil = state.appareil_requis().await?;
    let manager = state.manager_requis().await?;
    let config = state.config_requise().await?;

    let pseudo = compte.pseudo.clone();
    let account_id = compte.account_id;
    let device_id = appareil.device_id();

    // ⚡ Port de départ configurable via FASTSHARE_PORT
    let port_depart = fastshare_core::paths::port_depart();
    let port = trouver_port_libre(port_depart);
    if port != port_depart {
        eprintln!("[comptes] port {} occupé, utilisation du port {} libre", port_depart, port);
    }
    if port != 8443 {
        eprintln!("[comptes] port 8443 occupé, utilisation du port {port}");
    }

    // Visibilité
    {
        let mut v = state.visibilite.write().await;
        if v.is_none() {
            match fastshare_core::visibilite::demarrer_annonce(
                pseudo.clone(), account_id, device_id, port,
            ) {
                Ok((h, _rx)) => *v = Some(h),
                Err(e) => eprintln!("[visibilite] {e}"),
            }
        }
    }

    // Serveur
    {
        let mut s = state.serveur.write().await;
        if s.is_none() {
            match fastshare_core::serveur::demarrer(port, compte, appareil, manager, config) {
                Ok(h) => *s = Some(h),
                Err(e) => return Err(AppError::interne(format!("serveur : {e}"))),
            }
        }
    }

    Ok(port)
}
