pub mod capacites;
pub mod client;
pub mod fichiers;
pub mod identite;
pub mod offres;
pub mod protocole;
pub mod serveur;
pub mod stockage;
pub mod transport;
pub mod verification;
pub mod visibilite;

/// Version du crate, exposée pour le daemon et l'UI Tauri.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
