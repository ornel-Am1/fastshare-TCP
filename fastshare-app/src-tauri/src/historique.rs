use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntreeHistorique {
    pub id: String,
    pub date: String,
    pub date_key: String,
    #[serde(rename = "type")]
    pub type_: String,
    pub icon: String,
    pub nom: String,
    pub taille: String,
    pub pair: String,
    pub integrite: String,
}

fn chemin_historique() -> PathBuf {
    fastshare_core::paths::history_json()
}

/// Supprime définitivement l'historique persistant.
pub fn vider() {
    let path = chemin_historique();
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
}

pub fn lister() -> Vec<EntreeHistorique> {
    let path = chemin_historique();
    if !path.exists() { return vec![]; }
    std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn ajouter(mut entree: EntreeHistorique) {
    let path = chemin_historique();
    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    
    // Générer les métadonnées de date
    let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    entree.id = format!("h_{}", ts);
    entree.date_key = if ts > 0 { "today".to_string() } else { "older".to_string() };
    
    // Formater la date lisible
    let secs = ts % 86400;
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    entree.date = format!("Aujourd'hui {:02}:{:02}", h, m);

    let mut list = lister();
    list.insert(0, entree);
    list.truncate(200); // Garder les 200 derniers

    if let Ok(json) = serde_json::to_vec_pretty(&list) {
        let _ = std::fs::write(&path, json);
    }
}
