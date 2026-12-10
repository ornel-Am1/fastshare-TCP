//! Structures sérialisables échangées entre le backend et le frontend.
//!
//! Toutes les structures sont `Serialize` (backend → frontend). Aucune
//! n'est `Deserialize` : le frontend n'envoie que des types primitifs
//! (String, bool, u64) aux commandes.
//!
//! Les noms de champs sont en `snake_case` pour rester compatibles avec
//! le code JS existant (`compte.account_id`, `pair.pair_pseudo`, etc.).

use serde::Serialize;

// ════════════════════════════════════════════════════════════
// Comptes
// ════════════════════════════════════════════════════════════

/// Identité minimale d'un compte (retournée par `compte_creer`,
/// `compte_charger`, `compte_info`).
#[derive(Serialize, Clone, Debug)]
pub struct CompteInfoDto {
    pub pseudo: String,
    pub account_id: String,
    pub device_id: String,
    /// Port TCP effectif sur lequel le serveur écoute.
    #[serde(default = "port_defaut")]
    pub port: u16,
}

fn port_defaut() -> u16 { 8443 }

/// Entrée de la liste des comptes locaux (écran de sélection).
/// `est_valide = false` si le header du fichier `.trfcompte` est illisible.
#[derive(Serialize, Clone, Debug)]
pub struct CompteListeDto {
    pub pseudo: String,
    pub account_id: String,
    pub device_id: String,
    pub chemin: String,
    pub est_valide: bool,
}

// ════════════════════════════════════════════════════════════
// Paires (découverte réseau)
// ════════════════════════════════════════════════════════════

/// Paire détectée sur le réseau (retournée par `scanner`).
#[derive(Serialize, Clone, Debug)]
pub struct PairDto {
    pub pseudo: String,
    pub account_id: String,
    pub device_id: String,
    pub adresse: String,
}

// ════════════════════════════════════════════════════════════
// Sessions
// ════════════════════════════════════════════════════════════

/// Offres de partage (NAS / transfert). Les deux sont **toujours**
/// accordés dès la connexion dans la logique actuelle, mais le DTO
/// reste générique pour permettre une révocation future.
#[derive(Serialize, Clone, Debug)]
pub struct OffresDto {
    pub nas: bool,
    pub transfert: bool,
}

/// Informations complètes sur une session active.
#[derive(Serialize, Clone, Debug)]
pub struct SessionInfoDto {
    pub pair_pseudo: String,
    pub pair_account_id: String,
    pub pair_device_id: String,
    pub je_donne: OffresDto,
    pub il_donne: OffresDto,
}

/// Entrée légère de la liste des sessions actives (polling 1 Hz).
#[derive(Serialize, Clone, Debug)]
pub struct SessionActiveDto {
    pub account_id: String,
    pub device_id: String,
    pub pseudo: String,
}

// ════════════════════════════════════════════════════════════
// Statut global
// ════════════════════════════════════════════════════════════

#[derive(Serialize, Clone, Debug)]
pub struct StatutDto {
    pub compte_charge: bool,
    pub serveur_actif: bool,
    pub visibilite_active: bool,
    pub session_active: bool,
}

// ════════════════════════════════════════════════════════════
// Historique
// ════════════════════════════════════════════════════════════

#[derive(Serialize, Clone, Debug)]
pub struct EntreeHistDto {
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

// ════════════════════════════════════════════════════════════
// Notifications
// ════════════════════════════════════════════════════════════

#[derive(Serialize, Clone, Debug)]
pub struct NotifDto {
    pub id: String,
    pub icon: String,
    pub text: String,
    pub time: String,
    pub date: String,
    pub unread: bool,
}

// ════════════════════════════════════════════════════════════
// Benchmark
// ════════════════════════════════════════════════════════════

#[derive(Serialize, Clone, Debug)]
pub struct BenchmarkDto {
    pub lecture_mbs: u64,
    pub ecriture_mbs: u64,
}
