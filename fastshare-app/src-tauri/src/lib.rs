mod commands;
mod priorite;
mod config;
mod dto;
mod erreurs;
mod etat;
mod historique;
mod notifications;
mod evenements;
mod runtime_transfert;

use tauri::Manager;
use tokio::sync::mpsc;

use crate::etat::EtatApp;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // ⚡ Priorité CPU max (best-effort)
    priorite::appliquer_priorite_max();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let (ui_tx, ui_rx) = mpsc::channel(512);
            let app_handle = app.handle().clone();

            evenements::spawn_bridge(app_handle, ui_rx);

            let etat = EtatApp::nouveau(ui_tx);
            app.manage(etat);

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Comptes
            commands::compte_creer,
            commands::compte_charger,
            commands::comptes_lister,
            commands::compte_info,
            commands::logout,
            // Visibilité / Sessions
            commands::scanner,
            commands::visibilite_statut,
            commands::statut,
            commands::session_ouvrir,
            commands::session_fermer,
            commands::sessions_fermer_toutes,
            commands::session_info,
            commands::session_actuelle,
            commands::sessions_actives,
            commands::envoyer_texte,
            commands::supprimer_texte,
            // Permissions
            commands::share_nas,
            commands::share_transfert,
            commands::session_demander_perm,
            // Fichiers
            commands::ls_distant,
            commands::get_fichier,
            commands::get_dossier,
            commands::envoyer_fichier,
            commands::envoyer_path,
            commands::envoyer_dossier,
            commands::ouvrir_dossier,
            commands::ouvrir_fichier,
            commands::path_is_dir,
            commands::fs_op,
            commands::dossier_reception,
            commands::envoyer_fichier_vers,
            commands::envoyer_dossier_vers,
            commands::pause_transfert,
            commands::reprendre_transfert,
            commands::annuler_transfert,
            commands::lister_arborescence,
            // Historique / Notifs
            commands::historique_lister,
            commands::historique_vider,
            commands::notifications_lister,
            // Settings
            commands::settings_load,
            commands::settings_save,
            commands::settings_reset,
            commands::lancer_benchmark,
            commands::lancer_benchmark_rafale,
            // Link
            commands::link_demander,
            commands::link_accepter,
            commands::link_refuser,
            // Connexion
            commands::connection_accepter,
            commands::connection_refuser,
            // NAS exposure
            commands::nas_get_exposure,
            commands::nas_set_mode,
            commands::nas_set_expose_all,
            commands::nas_set_path_exposed,
            commands::nas_ls_local,
        ])
        .run(tauri::generate_context!())
        .expect("erreur Tauri");
}
