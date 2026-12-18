pub mod capacites;
pub mod etat;
pub mod fichiers;
pub mod manager;
pub mod nas;
pub mod identite;
pub mod log;
pub mod paths;
pub mod ids;
pub mod offres;
pub mod pairs;
pub mod protocole;
pub mod runtime_session;
pub mod serveur;
pub mod session;
pub mod stockage;
pub mod transport;
pub mod verification;
pub mod visibilite;

/// Version du crate, exposée pour le daemon et l'UI Tauri.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");


pub fn init_log() {
    let debug = std::env::var("FASTSHARE_DEBUG").is_ok();
    log::activer_debug(debug);
    if debug {
        eprintln!("[log] mode DEBUG activé");
    }
}
