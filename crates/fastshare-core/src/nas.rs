//! Règles d'exposition NAS (visibilité réelle côté serveur).

use std::collections::BTreeSet;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NasExposure {
    /// "visible" | "authorized" | "hidden" (hidden = rien renvoyé)
    #[serde(default = "default_mode")]
    pub mode: String,
    /// Si vrai, tout est exposé (sauf si mode hidden). Compatibilité/existant.
    #[serde(default = "default_true")]
    pub expose_all: bool,
    /// Chemins virtuels explicitement exposés (quand expose_all=false). Un dossier exposé expose son sous-arbre.
    #[serde(default)]
    pub exposed: BTreeSet<String>,
    /// Permission globale appliquée aux éléments exposés: "rw" | "ro" | "none"
    #[serde(default = "default_perm")]
    pub perm: String,
}
fn default_mode() -> String { "visible".into() }
fn default_true() -> bool { true }
fn default_perm() -> String { "rw".into() }

impl Default for NasExposure {
    fn default() -> Self { Self { mode: default_mode(), expose_all: true, exposed: BTreeSet::new(), perm: default_perm() } }
}

pub fn chemin_config() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    std::path::PathBuf::from(home).join(".fastshare").join("nas_exposure.json")
}

pub fn charger_depuis(path: &std::path::Path) -> NasExposure {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn sauvegarder(cfg: &NasExposure, path: &std::path::Path) -> Result<(), String> {
    if let Some(p) = path.parent() { std::fs::create_dir_all(p).map_err(|e| e.to_string())?; }
    let json = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}


pub fn normaliser(chemin: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for p in chemin.replace('\\', "/").split('/') {
        match p {
            "" | "." => {}
            ".." => { parts.pop(); }
            s => parts.push(s.to_string()),
        }
    }
    format!("/{}", parts.join("/"))
}

impl NasExposure {
    pub fn is_hidden(&self) -> bool { self.mode == "hidden" }

    /// Le chemin (fichier ou dossier) est-il accessible au pair ?
    pub fn chemin_autorise(&self, chemin: &str) -> bool {
        if self.is_hidden() { return false; }
        let c = normaliser(chemin);
        if self.expose_all { return true; }
        if c == "/" {
            // racine navigable si au moins un exposé existe
            return !self.exposed.is_empty();
        }
        if self.exposed.contains(&c) { return true; }
        // sous un dossier exposé
        let mut acc = String::new();
        for part in c.trim_start_matches('/').split('/') {
            if acc.is_empty() { acc = format!("/{}", part); } else { acc = format!("{}/{}", acc, part); }
            if acc == c { break; }
            if self.exposed.contains(&acc) { return true; }
        }
        // ancêtre d'un exposé (permet de naviguer vers lui)
        let prefix = format!("{}/", c);
        self.exposed.iter().any(|e| e.starts_with(&prefix))
    }

    /// Une entrée (enfant direct) doit-elle apparaître dans le listing ?
    pub fn entree_visible(&self, chemin_enfant: &str) -> bool {
        if self.is_hidden() { return false; }
        if self.expose_all { return true; }
        let c = normaliser(chemin_enfant);
        if self.exposed.contains(&c) { return true; }
        // sous un dossier exposé
        let mut acc = String::new();
        for part in c.trim_start_matches('/').split('/') {
            if acc.is_empty() { acc = format!("/{}", part); } else { acc = format!("{}/{}", acc, part); }
            if acc == c { break; }
            if self.exposed.contains(&acc) { return true; }
        }
        // dossier qui contient un exposé plus profond
        let prefix = format!("{}/", c);
        self.exposed.iter().any(|e| e.starts_with(&prefix))
    }
}
