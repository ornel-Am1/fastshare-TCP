//! Chemins de données FastShare — configurables par instance.
//!
//! Par défaut : `~/.fastshare/`.
//! Surchargeable via `FASTSHARE_DATA_DIR`.
//!
//! ```bash
//! # Instance 1 (défaut)
//! ./fastshare-app
//!
//! # Instance 2
//! FASTSHARE_DATA_DIR=$HOME/.fastshare-2 ./fastshare-app
//! ```

use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    std::env::var("FASTSHARE_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            std::env::var("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(".fastshare")
        })
}

pub fn config_json() -> PathBuf {
    data_dir().join("config.json")
}

pub fn nas_exposure_json() -> PathBuf {
    data_dir().join("nas_exposure.json")
}

pub fn capacites_json() -> PathBuf {
    data_dir().join("capacites.json")
}

pub fn history_json() -> PathBuf {
    data_dir().join("history.json")
}

pub fn compte_fichier(pseudo: &str) -> PathBuf {
    data_dir().join(format!("{}.trfcompte", pseudo))
}

pub fn state_db(account_id: &crate::ids::AccountId) -> PathBuf {
    data_dir()
        .join("comptes")
        .join(account_id.hex_court())
        .join("state.db")
}

pub fn pairs_dir(account_id: &crate::ids::AccountId) -> PathBuf {
    data_dir()
        .join("comptes")
        .join(account_id.hex_court())
        .join("pairs")
}

pub fn pair_db(account_id: &crate::ids::AccountId, pair_hex8: &str) -> PathBuf {
    pairs_dir(account_id).join(format!("{}.db", pair_hex8))
}

pub fn port_depart() -> u16 {
    std::env::var("FASTSHARE_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(8443)
}

pub fn dossier_transferts() -> PathBuf {
    std::env::var("FASTSHARE_TRANSFERTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            std::env::var("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|_| PathBuf::from("."))
                .join("Téléchargements")
                .join("FastShare")
        })
}

pub fn racine_nas() -> PathBuf {
    std::env::var("FASTSHARE_NAS_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            std::env::var("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|_| PathBuf::from("."))
        })
}

pub fn instance_label() -> String {
    std::env::var("FASTSHARE_DATA_DIR")
        .ok()
        .map(|p| PathBuf::from(p)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("default")
            .to_string())
        .unwrap_or_else(|| "default".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_dir_par_defaut() {
        std::env::remove_var("FASTSHARE_DATA_DIR");
        let dir = data_dir();
        assert!(dir.to_string_lossy().contains(".fastshare"));
    }

    #[test]
    fn data_dir_surcharge() {
        std::env::set_var("FASTSHARE_DATA_DIR", "/tmp/test-fs-2");
        let dir = data_dir();
        assert_eq!(dir, PathBuf::from("/tmp/test-fs-2"));
        std::env::remove_var("FASTSHARE_DATA_DIR");
    }
}
