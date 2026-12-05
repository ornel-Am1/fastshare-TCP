mod commandes;
mod config;
mod dto;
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
            commandes::compte_creer,
            commandes::compte_charger,
            commandes::logout,
            commandes::compte_info,
            commandes::scanner,
            commandes::visibilite_statut,
            commandes::statut,
            commandes::session_ouvrir,
            commandes::session_fermer,
            commandes::session_info,
            commandes::session_actuelle,
            commandes::sessions_actives,
            commandes::envoyer_texte,
            commandes::supprimer_texte,
            commandes::annuler_transfert,
            commandes::pause_transfert,
            commandes::reprendre_transfert,
            commandes::share_nas,
            commandes::share_transfert,
            commandes::ls_distant,
            commandes::get_fichier,
            commandes::get_dossier,
            commandes::envoyer_fichier,
            commandes::envoyer_path,
            commandes::ouvrir_dossier,
            commandes::ouvrir_fichier,
            commandes::path_is_dir,
            commandes::envoyer_dossier,
            commandes::fs_op,
            commandes::historique_lister,
            commandes::notifications_lister,
            commandes::settings_load,
            commandes::lancer_benchmark,
            commandes::lancer_benchmark_rafale,
            commandes::settings_save,
            commandes::settings_reset,
            commandes::link_demander,
            commandes::link_accepter,
            commandes::link_refuser,
            commandes::connection_accepter,
            commandes::connection_refuser,
            commandes::session_demander_perm,
            commandes::dossier_reception,
            commandes::envoyer_fichier_vers,
            commandes::envoyer_dossier_vers,
        ])
        .run(tauri::generate_context!())
        .expect("erreur Tauri");
}
