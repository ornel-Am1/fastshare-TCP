//! Structures sérialisables échangées entre le frontend et le backend.

use serde::Serialize;

#[derive(Serialize)]
pub struct PairDto {
    pub pseudo: String,
    pub discovery_id: String,
    pub adresse: String,
}

#[derive(Serialize)]
pub struct CompteInfoDto {
    pub pseudo: String,
    pub account_id: String,
    pub discovery_id: String,
}

#[derive(Serialize)]
pub struct OffresDto {
    pub nas: bool,
    pub transfert: bool,
}

#[derive(Serialize)]
pub struct SessionInfoDto {
    pub pair_pseudo: String,
    pub pair_discovery_id: String,
    pub je_donne: OffresDto,
    pub il_donne: OffresDto,
}

#[derive(Serialize)]
pub struct StatutDto {
    pub compte_charge: bool,
    pub serveur_actif: bool,
    pub visibilite_active: bool,
    pub session_active: bool,
}

#[derive(Serialize)]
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

#[derive(Serialize)]
pub struct SessionActiveDto {
    pub discovery_id: String,
    pub pseudo: String,
}

#[derive(Serialize)]
pub struct NotifDto {
    pub id: String,
    pub icon: String,
    pub text: String,
    pub time: String,
    pub date: String,
    pub unread: bool,
}
