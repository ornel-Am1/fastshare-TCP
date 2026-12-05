//! Configuration persistante dans ~/.fastshare/config.json

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

fn default_pseudo() -> String { "alice".into() }
fn default_interface() -> String { "auto".into() }
fn default_confiance() -> String { "demander".into() }
fn default_racine() -> String {
    std::env::var("HOME").unwrap_or_else(|_| "/".into())
}
fn default_reception() -> String {
    format!("{}/Téléchargements/FastShare", std::env::var("HOME").unwrap_or_else(|_| ".".into()))
}
fn default_true() -> bool { true }
fn default_si_existe() -> String { "renommer".into() }
fn default_limite() -> u64 { 0 }
fn default_notifications() -> String { "silencieuses".into() }
fn default_port_tcp() -> u16 { 8443 }
fn default_port_udp() -> u16 { 54321 }
fn default_intervalle() -> u64 { 2 }
fn default_chunks() -> u64 { 4 }
fn default_canaux() -> u8 { 4 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_pseudo")]
    pub pseudo: String,
    #[serde(default)]
    pub reseau: ReseauCfg,
    #[serde(default)]
    pub dossiers: DossiersCfg,
    #[serde(default)]
    pub transferts: TransfertsCfg,
    #[serde(default)]
    pub systeme: SystemeCfg,
    #[serde(default)]
    pub avance: AvanceCfg,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReseauCfg {
    #[serde(default = "default_interface")]
    pub interface: String,
    #[serde(default = "default_confiance")]
    pub confiance: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DossiersCfg {
    #[serde(default = "default_racine")]
    pub racine: String,
    #[serde(default = "default_reception")]
    pub reception: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransfertsCfg {
    #[serde(default = "default_true")]
    pub verifier_blake3: bool,
    #[serde(default = "default_si_existe")]
    pub si_existe: String,
    #[serde(default = "default_limite")]
    pub limite_vitesse: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemeCfg {
    #[serde(default)]
    pub demarrer_avec_os: bool,
    #[serde(default = "default_notifications")]
    pub notifications: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AvanceCfg {
    #[serde(default = "default_port_tcp")]
    pub port_tcp: u16,
    #[serde(default = "default_port_udp")]
    pub port_udp: u16,
    #[serde(default = "default_intervalle")]
    pub intervalle_annonce_s: u64,
    #[serde(default = "default_chunks")]
    pub taille_chunks_mo: u64,
    #[serde(default = "default_canaux")]
    pub canaux_paralleles: u8,
}

impl Default for Config {
    fn default() -> Self {
        serde_json::from_str("{}").unwrap()
    }
}

impl Default for ReseauCfg {
    fn default() -> Self { serde_json::from_str("{}").unwrap() }
}
impl Default for DossiersCfg {
    fn default() -> Self { serde_json::from_str("{}").unwrap() }
}
impl Default for TransfertsCfg {
    fn default() -> Self { serde_json::from_str("{}").unwrap() }
}
impl Default for SystemeCfg {
    fn default() -> Self { serde_json::from_str("{}").unwrap() }
}
impl Default for AvanceCfg {
    fn default() -> Self { serde_json::from_str("{}").unwrap() }
}

pub fn chemin_config() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".fastshare").join("config.json")
}

pub fn charger() -> Config {
    let path = chemin_config();
    if !path.exists() {
        return Config::default();
    }
    std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn sauvegarder(cfg: &Config) -> Result<(), String> {
    let path = chemin_config();
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn reinitialiser() -> Result<(), String> {
    let path = chemin_config();
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    Ok(())
}
