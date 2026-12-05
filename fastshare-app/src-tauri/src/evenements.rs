//! Pont entre les événements internes (UiEvent) et le frontend Tauri.

use serde_json::json;
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;

use transfert_core::serveur::UiEvent;

fn format_taille_hist(octets: u64) -> String {
    const K: u64 = 1024;
    const M: u64 = K * K;
    const G: u64 = M * K;
    if octets >= G { format!("{:.1} Go", octets as f64 / G as f64) }
    else if octets >= M { format!("{:.1} Mo", octets as f64 / M as f64) }
    else if octets >= K { format!("{:.1} Ko", octets as f64 / K as f64) }
    else { format!("{} o", octets) }
}

pub fn spawn_bridge(app: AppHandle, mut rx: mpsc::Receiver<UiEvent>) {
    tauri::async_runtime::spawn(async move {
        while let Some(event) = rx.recv().await {
            match event {
                UiEvent::ConnectionRequest { pair_pseudo, pair_discovery_id, adresse, intent } => {
                    let intent_key = intent.clone().unwrap_or_else(|| "connect".into());
                    let conn_id = format!("{}:{}", pair_discovery_id.hex(), intent_key);
                    crate::notifications::envoyer_urgent(
                                    "Demande de connexion",
                                    &format!("{} souhaite se connecter", pair_pseudo),
                                );
                    let _ = app.emit("connection_request", json!({
                        "conn_id": conn_id,
                        "pair_pseudo": pair_pseudo,
                        "pair_discovery_id": pair_discovery_id.hex(),
                        "adresse": adresse.to_string(),
                        "intent": intent,
                    }));
                }
                UiEvent::SessionOuverte { pair_pseudo, pair_discovery_id, pair_device_type, je_donne, il_donne } => {
                    crate::notifications::envoyer(
                                    "Session ouverte",
                                    &format!("Connecté à {}", pair_pseudo),
                                    "normal",
                                );
                    let _ = app.emit("session_ouverte", json!({
                        "pair_pseudo": pair_pseudo,
                        "pair_discovery_id": pair_discovery_id.hex(),
                    "pair_device_type": pair_device_type,
                        "je_donne": { "nas": je_donne.nas, "transfert": je_donne.transfert },
                        "il_donne": { "nas": il_donne.nas, "transfert": il_donne.transfert },
                    }));
                }
                UiEvent::Texte { pair_pseudo, contenu, id } => {
                    let _ = app.emit("message_recu", json!({
                        "pair_pseudo": pair_pseudo,
                        "contenu": contenu,
                "id": id,
                    }));
                }
        UiEvent::TexteSupprime { pair_pseudo, id } => {
            let _ = app.emit("message_supprime", json!({
                "pair_pseudo": pair_pseudo,
                "id": id,
            }));
        }
                UiEvent::PermUpdate { pair_pseudo, il_donne } => {
                    crate::notifications::envoyer_low(
                                    "Permissions mises à jour",
                                    &format!("{} a changé ses permissions", pair_pseudo),
                                );
                    let _ = app.emit("perm_update", json!({
                        "pair_pseudo": pair_pseudo,
                        "il_donne": { "nas": il_donne.nas, "transfert": il_donne.transfert },
                    }));
                }
                UiEvent::SessionFermee { pair_pseudo, raison } => {
                    crate::notifications::envoyer_low(
                                    "Session fermée",
                                    &format!("{} : {}", pair_pseudo, raison),
                                );
                    let _ = app.emit("session_fermee", json!({
                        "pair_pseudo": pair_pseudo,
                        "raison": raison,
                    }));
                }
                UiEvent::ProgressionEnvoi { nom, envoye, total, pair_pseudo } => {
                    let _ = app.emit("transfert_progression", json!({
                        "nom": nom, "envoye": envoye, "total": total,
                        "pair_pseudo": pair_pseudo, "sens": "envoi",
                    }));
                }
                UiEvent::ProgressionReception { nom, recu, total, pair_pseudo } => {
                    let _ = app.emit("transfert_progression", json!({
                        "nom": nom, "envoye": recu, "total": total,
                        "pair_pseudo": pair_pseudo, "sens": "reception",
                    }));
                }
                UiEvent::FichierRecu { nom, chemin, hash_ok, pair_pseudo } => {
                    let taille = std::fs::metadata(&chemin).map(|m| m.len()).unwrap_or(0);
                    if taille > 1_048_576 {
                                    crate::notifications::envoyer(
                                        "Fichier reçu",
                                        &format!("{} ({})", nom, crate::notifications::format_taille(taille)),
                                        "normal",
                                    );
                                }
                    let _ = app.emit("fichier_recu", json!({
                        "nom": nom,
                        "chemin": chemin.to_string_lossy(),
                        "hash_ok": hash_ok,
                        "pair_pseudo": pair_pseudo,
                        "taille": taille,
                    }));
                }
                UiEvent::FichierEnPause { nom, pair_pseudo } => {
            let _ = app.emit("fichier_en_pause", json!({
                "nom": nom,
                "pair_pseudo": pair_pseudo,
            }));
        }
        UiEvent::FichierRepris { nom, pair_pseudo } => {
            let _ = app.emit("fichier_repris", json!({
                "nom": nom,
                "pair_pseudo": pair_pseudo,
            }));
        }
        UiEvent::FichierAnnule { nom, pair_pseudo } => {
            crate::notifications::envoyer(
                            "Transfert annulé",
                            &format!("{}", nom),
                            "normal",
                        );
            let _ = app.emit("fichier_annule", json!({
                "nom": nom,
                "pair_pseudo": pair_pseudo,
            }));
        }
        UiEvent::FichierEnvoye { nom, pair_pseudo } => {
            crate::historique::ajouter(crate::historique::EntreeHistorique {
                id: "".into(), date: "".into(), date_key: "".into(),
                type_: "sent".into(),
                icon: "📤".into(),
                nom: nom.clone(),
                taille: "—".into(),
                pair: pair_pseudo.clone(),
                integrite: "ok".into(),
            });
                    crate::notifications::envoyer_low(
                                    "Fichier envoyé",
                                    &format!("{} → {}", nom, pair_pseudo),
                                );
                    let _ = app.emit("fichier_envoye", json!({
                        "nom": nom, "pair_pseudo": pair_pseudo,
                    }));
                }
                UiEvent::ListeRecue { pair_pseudo, entrees, chemin } => {
                    let items: Vec<_> = entrees.iter().map(|e| json!({
                        "nom": e.nom, "taille": e.taille, "dossier": e.dossier,
                    })).collect();
                    let _ = app.emit("liste_recue", json!({
                        "pair_pseudo": pair_pseudo,
                        "chemin": chemin,
                        "entrees": items,
                    }));
                }
                UiEvent::ErreurFichier { message } => {
                    crate::notifications::envoyer_urgent(
                                    "Erreur de transfert",
                                    &message,
                                );
                    let _ = app.emit("erreur_fichier", json!({ "message": message }));
                }
                UiEvent::FsOpReponse { ok, message, sortie } => {
                    let _ = app.emit("fs_op_reponse", json!({
                        "ok": ok, "message": message, "sortie": sortie,
                    }));
                }
                UiEvent::LsRecursifReponse { fichiers, erreur } => {
                    let _ = app.emit("ls_recursif_reponse", json!({
                        "fichiers": fichiers, "erreur": erreur,
                    }));
                }
            }
        }
    });
}
