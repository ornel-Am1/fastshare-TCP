//! Gestion des comptes locaux (fichiers `.trfcompte` dans `~/.fastshare/`).
//!
//! FastShare n'utilise plus de mot de passe. La clé de chiffrement du fichier
//! est dérivée d'une chaîne vide, ce qui équivaut à un stockage en clair
//! (protégé par les permissions du système de fichiers).

use std::path::{Path, PathBuf};

use anyhow::anyhow;
use fastshare_core::identite::{Appareil, Compte};
use fastshare_core::pairs::PairsStore;
use fastshare_core::stockage;

pub struct CompteInfo {
    pub chemin: PathBuf,
    pub nom_fichier: String,
    pub pseudo: String,
    pub account_id: String,
    pub device_id: String,
    pub est_valide: bool,
}

fn dossier_comptes() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(".fastshare")
}

/// Liste les comptes existants dans `~/.fastshare/*.trfcompte`.
pub fn lister_comptes() -> Vec<CompteInfo> {
    let dir = dossier_comptes();
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("trfcompte") {
            continue;
        }
        let nom_fichier = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("?")
            .to_string();
        match lire_header(&path) {
            Ok((pseudo, account_id, device_id)) => out.push(CompteInfo {
                chemin: path,
                nom_fichier,
                pseudo,
                account_id,
                device_id,
                est_valide: true,
            }),
            Err(_) => out.push(CompteInfo {
                chemin: path,
                nom_fichier,
                pseudo: "?".into(),
                account_id: "?".into(),
                device_id: "?".into(),
                est_valide: false,
            }),
        }
    }
    out.sort_by(|a, b| a.pseudo.cmp(&b.pseudo));
    out
}

fn lire_header(path: &Path) -> Result<(String, String, String), String> {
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
    Ok((
        pseudo,
        account_id.iter().map(|b| format!("{:02x}", b)).collect::<String>(),
        device_id.iter().map(|b| format!("{:02x}", b)).collect::<String>(),
    ))
}

/// Crée un nouveau compte dans `~/.fastshare/<pseudo>.trfcompte`.
///
/// **Plus de mot de passe** : la clé de chiffrement est dérivée de `""`,
/// ce qui équivaut à un stockage en clair protégé par les permissions
/// du système de fichiers (`~/.fastshare/` est 0700 par défaut).
pub async fn creer_compte(pseudo: &str) -> Result<(Compte, Appareil), anyhow::Error> {
    let chemin = dossier_comptes().join(format!("{}.trfcompte", pseudo));
    std::fs::create_dir_all(dossier_comptes()).map_err(|e| anyhow!("create_dir_all : {e}"))?;

    let cle_compte = ed25519_dalek::SigningKey::generate(&mut rand::rngs::OsRng);
    let cle_appareil = ed25519_dalek::SigningKey::generate(&mut rand::rngs::OsRng);
    let compte = Compte::depuis_cle_privee(pseudo.to_string(), &cle_compte);
    let certificat = compte.certifier_appareil(&cle_appareil.verifying_key());
    let appareil = Appareil::depuis_cle_privee(cle_appareil.clone(), certificat.clone());

    // ✅ Pas de mdp : on passe ""
    stockage::sauvegarder_compte(
        &chemin,
        pseudo,
        &cle_compte,
        &cle_appareil,
        &certificat,
        "",
        false,
    )
    .map_err(|e| anyhow!("sauvegarde : {e}"))?;

    // Initialise l'arborescence du compte (state.db + pairs/) et migre
    // l'ancien pairs.json s'il existe encore.
    fastshare_core::etat::creer_espaces_compte(&compte.account_id)
        .map_err(|e| anyhow!("espaces compte : {e}"))?;
    let pairs = PairsStore::ouvrir_pour_compte(&compte.account_id)
        .map_err(|e| anyhow!("pairs : {e}"))?;
    if let Err(e) = pairs.migrer_depuis_json_si_present().await {
        eprintln!("[comptes] migration pairs.json ignorée : {e}");
    }

    Ok((compte, appareil))
}

/// Charge un compte existant depuis son fichier.
///
/// **Plus de mot de passe** : on passe `""` à `charger_compte`.
pub async fn charger_compte(chemin: &Path) -> Result<(Compte, Appareil), anyhow::Error> {
    let charge = stockage::charger_compte(chemin, "")
        .map_err(|e| anyhow!("chargement : {e}"))?;

    // Idempotent : crée state.db + pairs/ si absents, migre pairs.json.
    fastshare_core::etat::creer_espaces_compte(&charge.compte.account_id)
        .map_err(|e| anyhow!("espaces compte : {e}"))?;
    let pairs = PairsStore::ouvrir_pour_compte(&charge.compte.account_id)
        .map_err(|e| anyhow!("pairs : {e}"))?;
    if let Err(e) = pairs.migrer_depuis_json_si_present().await {
        eprintln!("[comptes] migration pairs.json ignorée : {e}");
    }

    Ok((charge.compte, charge.appareil))
}
