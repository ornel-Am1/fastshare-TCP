//! REPL interactif avec rustyline + ExternalPrinter (redraw propre du prompt).

use anyhow::Result;
use colored::*;
use rustyline::error::ReadlineError;
use rustyline::ExternalPrinter;
use rustyline::{Config, DefaultEditor, Editor};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};

use transfert_core::identite::{Appareil, Compte, DiscoveryId};
use transfert_core::offres::Offres;
use transfert_core::protocole::Message;
use transfert_core::serveur::{ConnectionPending, RawCommand, SessionHandle, TransfertConfig, UiEvent};
use transfert_core::visibilite::{self, Pair};
use transfert_core::{client, serveur};

use crate::barre::{BarreTransfert, Sens};
use crate::ui;

// =============================================================================
// État du REPL
// =============================================================================

#[derive(Clone)]
struct PendingInfo {
    pseudo: String,
    discovery_id: DiscoveryId,
    intent: Option<String>,
}

struct ReplEtat {
    pairs: Vec<Pair>,
    cwd_distant: String,
    pseudo: String,
    account_id: String,
    discovery_id: String,
    barres: HashMap<String, BarreTransfert>,
    barres_terminees: HashSet<String>,
    pending_info: Option<PendingInfo>,
    connection_pending: Arc<RwLock<HashMap<String, ConnectionPending>>>,
}

// =============================================================================
// Boucle principale
// =============================================================================

pub async fn boucle(
    compte: Arc<Compte>,
    appareil: Arc<Appareil>,
    session_active: Arc<RwLock<Option<SessionHandle>>>,
    port: u16,
    config: TransfertConfig,
) -> Result<()> {
    ui::clear();

    // Bannière
    println!(
        "{}",
        "╔═══════════════════════════════════════════════════════════════╗".bright_black()
    );
    println!(
        "{} {} {}",
        "║".bright_black(),
             format!("FastShare CLI v0.1 — {}", compte.pseudo)
                 .bright_cyan()
                 .bold(),
             "  (tape 'help')                          ║".bright_black()
    );
    println!(
        "{}",
        "╚═══════════════════════════════════════════════════════════════╝".bright_black()
    );
    println!();
    println!(
        "  {} {}",
        "account_id  ".bright_black(),
             compte.account_id.hex_court().bright_white()
    );
    println!(
        "  {} {}",
        "discovery_id".bright_black(),
             compte.discovery_id.hex_court().bright_white()
    );
    println!(
        "  {} {}",
        "port        ".bright_black(),
             port.to_string().bright_white()
    );
    println!(
        "  {} {}",
        "racine NAS  ".bright_black(),
             config.racine_nas.display().to_string().bright_white()
    );
    println!(
        "  {} {}",
        "transferts  ".bright_black(),
             config
             .dossier_transferts
             .display()
             .to_string()
             .bright_white()
    );
    println!();

    let _ = std::fs::create_dir_all(&config.racine_nas);
    let _ = std::fs::create_dir_all(&config.dossier_transferts);

    let (ui_tx, mut ui_rx) = mpsc::channel::<UiEvent>(256);

    let (vis_handle, mut vis_rx) =
    visibilite::demarrer_annonce(compte.pseudo.clone(), compte.discovery_id, port)?;
    let cp_shared = Arc::new(RwLock::new(HashMap::new()));

    let srv = serveur::demarrer(
        port,
        compte.clone(),
                                ui_tx.clone(),
                                session_active.clone(),
                                config.clone(),
                                Some(cp_shared.clone()),
    )?;

    let mut etat = ReplEtat {
        pairs: Vec::new(),
        cwd_distant: "/".to_string(),
        pseudo: compte.pseudo.clone(),
        account_id: compte.account_id.hex_court(),
        discovery_id: compte.discovery_id.hex_court(),
        barres: HashMap::new(),
        barres_terminees: HashSet::new(),
        pending_info: None,
        connection_pending: cp_shared.clone(),
    };

    println!("  {} Scan initial…", "🔍".bright_blue());
    if let Ok(mut p) =
        visibilite::scanner(std::time::Duration::from_secs(2), Some(compte.discovery_id)).await
        {
            p.retain(|pair| pair.discovery_id != compte.discovery_id);
            etat.pairs = p;
        }
        afficher_pairs(&etat.pairs);
    println!();

    let ui_tx_pairs = ui_tx.clone();
    tokio::spawn(async move {
        while let Some(pair) = vis_rx.recv().await {
            let _ = ui_tx_pairs
            .send(UiEvent::SessionFermee {
                pair_pseudo: format!(
                    "__PAIR__{}__{}__{}",
                    pair.pseudo,
                    pair.discovery_id.hex(),
                                     pair.adresse
                ),
                raison: String::new(),
            })
            .await;
        }
    });

    // ===== Thread rustyline + ExternalPrinter =====
    let (tx_line, mut rx_line) = mpsc::channel::<String>(32);
    let (tx_printer, rx_printer) = std::sync::mpsc::channel::<Box<dyn ExternalPrinter + Send>>();
    let (tx_prompt, rx_prompt) =
    tokio::sync::watch::channel::<String>(ui::prompt(&etat.pseudo, None, "/"));
    let history_path = std::env::var("HOME")
    .ok()
    .map(|h| PathBuf::from(h).join(".fastshare").join("history"))
    .unwrap_or_else(|| PathBuf::from(".fastshare_history"));

    std::thread::spawn(move || {
        let cfg = Config::builder().auto_add_history(true).build();
        let mut rl: DefaultEditor = Editor::with_config(cfg).expect("rustyline init");
        let _ = rl.load_history(&history_path);

        // Créer et envoyer le printer au main
        match rl.create_external_printer() {
            Ok(printer) => {
                let _ = tx_printer.send(Box::new(printer));
            }
            Err(_) => return,
        }

        let mut rx_prompt = rx_prompt;
        loop {
            let prompt = rx_prompt.borrow_and_update().clone();
            match rl.readline(&prompt) {
                Ok(l) => {
                    if tx_line.blocking_send(l).is_err() {
                        break;
                    }
                }
                Err(ReadlineError::Eof) | Err(ReadlineError::Interrupted) => {
                    let _ = tx_line.blocking_send("quit".to_string());
                    break;
                }
                Err(_) => break,
            }
            let _ = rx_prompt.has_changed();
        }
        if let Some(p) = history_path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = rl.save_history(&history_path);
    });

    // Recevoir le printer
    let mut printer = match rx_printer.recv() {
        Ok(p) => p,
        Err(_) => {
            eprintln!("❌ Impossible de créer le printer rustyline");
            vis_handle.arreter();
            srv.arreter();
            return Ok(());
        }
    };

    println!();

    loop {
        tokio::select! {
            ligne = rx_line.recv() => {
                let Some(l) = ligne else { break; };
                let l = l.trim();
                if l.is_empty() {
                    let pair_actif = session_active.read().await.as_ref().map(|s| s.pair_pseudo.clone());
                    let _ = tx_prompt.send(ui::prompt(&etat.pseudo, pair_actif.as_deref(), &etat.cwd_distant));
                    continue;
                }

                if !traiter_commande(l, &compte, &appareil, &session_active,
                    &ui_tx, &mut etat, &config, &mut printer).await { break; }

                    let pair_actif = session_active.read().await.as_ref().map(|s| s.pair_pseudo.clone());
                let _ = tx_prompt.send(ui::prompt(&etat.pseudo, pair_actif.as_deref(), &etat.cwd_distant));
            }
            Some(event) = ui_rx.recv() => {
                traiter_event(event, &mut etat, &mut printer);

                let pair_actif = session_active.read().await.as_ref().map(|s| s.pair_pseudo.clone());
                let _ = tx_prompt.send(ui::prompt(&etat.pseudo, pair_actif.as_deref(), &etat.cwd_distant));
            }
        }
    }

    // Finir les barres restantes silencieusement (pas d'abandon bruyant)
    for (_, b) in etat.barres.drain() {
        b.silencieux();
    }
    if let Some(s) = session_active.write().await.take() {
        let _ = s.clone_tx().send(Message::Bye).await;
    }
    vis_handle.arreter();
    srv.arreter();
    Ok(())
}

fn afficher_pairs(pairs: &[Pair]) {
    if pairs.is_empty() {
        println!(
            "  {} {}",
            "·".bright_black(),
                 "(aucun pair sur le réseau)".bright_black()
        );
    } else {
        println!("  {}", "Paires disponibles :".bright_black());
        for p in pairs {
            println!(
                "    {} {:<15} {} {}",
                "•".bright_green(),
                     p.pseudo.bright_cyan(),
                     p.discovery_id.hex_court().bright_black(),
                     format!("@ {}", p.adresse).bright_black()
            );
        }
    }
}

// =============================================================================
// Dispatch des commandes
// =============================================================================

async fn traiter_commande(
    ligne: &str,
    compte: &Arc<Compte>,
    appareil: &Arc<Appareil>,
    session_active: &Arc<RwLock<Option<SessionHandle>>>,
    ui_tx: &mpsc::Sender<UiEvent>,
    etat: &mut ReplEtat,
    config: &TransfertConfig,
    printer: &mut Box<dyn ExternalPrinter + Send>,
) -> bool {
    let mots: Vec<&str> = ligne.split_whitespace().collect();
    if mots.is_empty() {
        return true;
    }

    match mots[0] {
        "clear" | "cls" => {
            ui::clear();
            return true;
        }
        "whoami" => {
            ui::print(printer, "");
            ui::print(
                printer,
                &format!(
                    "  {} {}",
                    "pseudo      ".bright_black(),
                         etat.pseudo.bright_white()
                ),
            );
            ui::print(
                printer,
                &format!(
                    "  {} {}",
                    "account_id  ".bright_black(),
                         etat.account_id.bright_white()
                ),
            );
            ui::print(
                printer,
                &format!(
                    "  {} {}",
                    "discovery_id".bright_black(),
                         etat.discovery_id.bright_white()
                ),
            );
            ui::print(printer, "");
            return true;
        }
        _ => {}
    }

    // ═══ Commandes globales (dispo même en session) ═══
    if matches!(mots[0], "accept" | "reject" | "pending") {
        return gerer_accept_reject_pending(mots[0], etat, printer).await;
    }

    if session_active.read().await.is_some() {
        return traiter_chat(&mots, session_active, ui_tx, etat, printer).await;
    }
    traiter_accueil(
        &mots,
        compte,
        appareil,
        session_active,
        ui_tx,
        etat,
        config,
        printer,
    )
    .await
}

// ════════════════════════════════════════════════════════════
// Commandes globales : accept / reject / pending
// ════════════════════════════════════════════════════════════
async fn gerer_accept_reject_pending(
    cmd: &str,
    etat: &mut ReplEtat,
    printer: &mut Box<dyn ExternalPrinter + Send>,
) -> bool {
    let key = etat.pending_info.as_ref().map(|info| {
        format!(
            "{}:{}",
            info.discovery_id.hex(),
                info.intent.as_deref().unwrap_or("connect")
        )
    });

    match cmd {
        "accept" => {
            if let Some(k) = key {
                let mut cp = etat.connection_pending.write().await;
                if let Some(pending) = cp.remove(&k) {
                    let _ = pending.decision_tx.send(true);
                    if let Some(info) = etat.pending_info.take() {
                        ui::success(
                            printer,
                            &format!(
                                "Connexion acceptée avec {} ({})",
                                     info.pseudo,
                                     info.intent.as_deref().unwrap_or("connexion")
                            ),
                        );
                    }
                } else {
                    ui::warn(printer, "aucune demande en attente");
                }
            } else {
                ui::warn(printer, "aucune demande en attente");
            }
        }
        "reject" => {
            if let Some(k) = key {
                let mut cp = etat.connection_pending.write().await;
                if let Some(pending) = cp.remove(&k) {
                    let _ = pending.decision_tx.send(false);
                    if let Some(info) = etat.pending_info.take() {
                        ui::info(printer, &format!("Refusé : {}", info.pseudo));
                    }
                } else {
                    ui::warn(printer, "aucune demande en attente");
                }
            } else {
                ui::warn(printer, "aucune demande en attente");
            }
        }
        "pending" => {
            if let Some(info) = &etat.pending_info {
                ui::print(
                    printer,
                    &format!(
                        "  {} {} ({})",
                             "⏳".bright_yellow(),
                             info.pseudo.bright_cyan(),
                             info.intent.as_deref().unwrap_or("connexion")
                    ),
                );
            } else {
                ui::info(printer, "aucune demande en attente");
            }
        }
        _ => {}
    }
    true
}

async fn traiter_accueil(
    mots: &[&str],
    compte: &Arc<Compte>,
    appareil: &Arc<Appareil>,
    session_active: &Arc<RwLock<Option<SessionHandle>>>,
    ui_tx: &mpsc::Sender<UiEvent>,
    etat: &mut ReplEtat,
    config: &TransfertConfig,
    printer: &mut Box<dyn ExternalPrinter + Send>,
) -> bool {
    match mots[0] {
        "accept" => {
            let key = etat.pending_info.as_ref().map(|info| {
                format!("{}:{}", info.discovery_id.hex(), info.intent.as_deref().unwrap_or("connect"))
            });
            if let Some(k) = key {
                let mut cp = etat.connection_pending.write().await;
                if let Some(pending) = cp.remove(&k) {
                    let _ = pending.decision_tx.send(true);
                    if let Some(info) = etat.pending_info.take() {
                        ui::success(printer, &format!("Connexion acceptée avec {}", info.pseudo));
                    }
                } else {
                    ui::warn(printer, "aucune demande en attente");
                }
            } else {
                ui::warn(printer, "aucune demande en attente");
            }
        }
        "reject" => {
            let key = etat.pending_info.as_ref().map(|info| {
                format!("{}:{}", info.discovery_id.hex(), info.intent.as_deref().unwrap_or("connect"))
            });
            if let Some(k) = key {
                let mut cp = etat.connection_pending.write().await;
                if let Some(pending) = cp.remove(&k) {
                    let _ = pending.decision_tx.send(false);
                    if let Some(info) = etat.pending_info.take() {
                        ui::info(printer, &format!("Refusé : {}", info.pseudo));
                    }
                } else {
                    ui::warn(printer, "aucune demande en attente");
                }
            } else {
                ui::warn(printer, "aucune demande en attente");
            }
        }
        "pending" => {
            if let Some(info) = &etat.pending_info {
                ui::print(
                    printer,
                    &format!(
                        "  {} {} ({})",
                             "⏳".bright_yellow(),
                             info.pseudo.bright_cyan(),
                             info.intent.as_deref().unwrap_or("connexion")
                    ),
                );
            } else {
                ui::info(printer, "aucune demande en attente");
            }
        }
        "help" | "?" => {
            ui::print(printer, "");
            ui::print(
                printer,
                &format!("  {}", "Commandes accueil :".bright_white().bold()),
            );
            ui::print(
                printer,
                &format!("    {} — accepter la demande en attente", "accept".bright_cyan()),
            );
            ui::print(
                printer,
                &format!("    {} — refuser la demande en attente", "reject".bright_cyan()),
            );
            ui::print(
                printer,
                &format!("    {} — voir la demande en attente", "pending".bright_cyan()),
            );
            ui::print(
                printer,
                &format!("    {} — rescanner le réseau", "scan".bright_cyan()),
            );
            ui::print(
                printer,
                &format!(
                    "    {} — ouvrir un chat",
                    "chat <discovery_id>".bright_cyan()
                ),
            );
            ui::print(
                printer,
                &format!("    {} — infos compte", "whoami".bright_cyan()),
            );
            ui::print(
                printer,
                &format!("    {} — effacer l'écran", "clear".bright_cyan()),
            );
            ui::print(printer, &format!("    {} — quitter", "quit".bright_cyan()));
            ui::print(printer, "");
        }
        "scan" => {
            ui::print(printer, "");
            ui::info(printer, "Scan en cours…");
            if let Ok(mut p) =
                visibilite::scanner(std::time::Duration::from_secs(3), Some(compte.discovery_id))
                .await
                {
                    p.retain(|pair| pair.discovery_id != compte.discovery_id);
                    etat.pairs = p;
                    ui::print(printer, "");
                    afficher_pairs_to(printer, &etat.pairs);
                    ui::print(printer, "");
                }
        }
        "chat" => {
            if mots.len() < 2 {
                ui::warn(printer, "usage: chat <discovery_id>");
                if !etat.pairs.is_empty() {
                    ui::print(printer, "");
                    afficher_pairs_to(printer, &etat.pairs);
                }
                return true;
            }
            let prefix = mots[1].to_lowercase();
            let Some(pair) = etat
            .pairs
            .iter()
            .find(|p| p.discovery_id.hex().starts_with(&prefix))
            else {
                ui::error(printer, "pair introuvable — fais 'scan' d'abord");
                return true;
            };
            ui::print(printer, "");
            ui::print(
                printer,
                &format!(
                    "  {} {} {} {}",
                    "🔌".bright_blue(),
                         "connexion à".bright_black(),
                         pair.pseudo.bright_cyan().bold(),
                         format!("({})…", pair.adresse).bright_black()
                ),
            );
            let addr = pair.adresse;
            let ui = ui_tx.clone();
            let active = session_active.clone();
            let compte_c = compte.clone();
            let appareil_c = appareil.clone();
            let cfg_clone = config.clone();
            etat.cwd_distant = "/".to_string();
            tokio::spawn(async move {
                if let Err(e) = client::ouvrir_session(
                    addr,
                    &compte_c,
                    &appareil_c,
                    None,
                    ui.clone(),
                                                       active,
                                                       None,
                                                       cfg_clone,
                )
                    .await
                    {
                        let _ = ui
                        .send(UiEvent::ErreurFichier {
                            message: format!("connexion : {e}"),
                        })
                        .await;
                    }
            });
        }
        "quit" | "exit" => {
            println!("  {} Bye.", "👋".bright_blue());
            return false;
        }
        _ => ui::error(printer, &format!("commande inconnue : '{}'", mots[0])),
    }
    true
}

async fn traiter_chat(
    mots: &[&str],
    session_active: &Arc<RwLock<Option<SessionHandle>>>,
    ui_tx: &mpsc::Sender<UiEvent>,
    etat: &mut ReplEtat,
    printer: &mut Box<dyn ExternalPrinter + Send>,
) -> bool {
    let (tx_opt, pair_pseudo) = {
        let g = session_active.read().await;
        match g.as_ref() {
            Some(s) => (Some(s.clone_tx()), s.pair_pseudo.clone()),
            None => (None, String::new()),
        }
    };
    let Some(tx) = tx_opt else {
        return true;
    };

    match mots[0] {
        "help" | "?" => {
            ui::print(printer, "");
            ui::print(
                printer,
                &format!("  {}", "Commandes chat :".bright_white().bold()),
            );
            ui::print(
                printer,
                &format!("    {} — message texte", "msg <texte>".bright_cyan()),
            );
            ui::print(
                printer,
                &format!(
                    "    {} — permissions",
                    "share nas|transfert on|off".bright_cyan()
                ),
            );
            ui::print(
                printer,
                &format!("    {} — voir les permissions", "perm".bright_cyan()),
            );
            ui::print(
                printer,
                &format!("    {} — lister", "ls [chemin]".bright_cyan()),
            );
            ui::print(
                printer,
                &format!("    {} — cwd distant", "pwd".bright_cyan()),
            );
            ui::print(
                printer,
                &format!("    {} — changer de dossier", "cd <chemin>".bright_cyan()),
            );
            ui::print(
                printer,
                &format!("    {} — télécharger", "get <chemin> [dest]".bright_cyan()),
            );
            ui::print(
                printer,
                &format!(
                    "    {} — télécharger un dossier",
                    "get-dossier <chemin>".bright_cyan()
                ),
            );
            ui::print(
                printer,
                &format!(
                    "    {} — envoyer fichiers",
                    "envoie <f1> [f2] ...".bright_cyan()
                ),
            );
            ui::print(
                printer,
                &format!(
                    "    {} — envoyer un dossier",
                    "envoie-dossier <dir>".bright_cyan()
                ),
            );
            ui::print(
                printer,
                &format!("    {} — annuler un transfert", "annule <nom>".bright_cyan()),
            );
            ui::print(
                printer,
                &format!("    {} — mettre en pause", "pause <nom>".bright_cyan()),
            );
            ui::print(
                printer,
                &format!("    {} — reprendre", "reprendre <nom>".bright_cyan()),
            );
            ui::print(
                printer,
                &format!("    {} — lister les transferts en cours", "transferts".bright_cyan()),
            );
            ui::print(printer, "");
            ui::print(
                printer,
                &format!("  {}", "Commandes distantes :".bright_white().bold()),
            );
            ui::print(
                printer,
                &format!("    {} — afficher un fichier", "cat <chemin>".bright_cyan()),
            );
            ui::print(
                printer,
                &format!(
                    "    {} — premières lignes",
                    "head <chemin> [n]".bright_cyan()
                ),
            );
            ui::print(
                printer,
                &format!("    {} — métadonnées", "stat <chemin>".bright_cyan()),
            );
            ui::print(
                printer,
                &format!("    {} — créer un dossier", "mkdir <chemin>".bright_cyan()),
            );
            ui::print(
                printer,
                &format!("    {} — supprimer un fichier", "rm <chemin>".bright_cyan()),
            );
            ui::print(
                printer,
                &format!(
                    "    {} — supprimer un dossier",
                    "rmdir <chemin>".bright_cyan()
                ),
            );
            ui::print(
                printer,
                &format!(
                    "    {} — créer un fichier vide",
                    "touch <chemin>".bright_cyan()
                ),
            );
            ui::print(
                printer,
                &format!("    {} — déplacer/renommer", "mv <src> <dst>".bright_cyan()),
            );
            ui::print(
                printer,
                &format!("    {} — copier", "cp <src> <dst>".bright_cyan()),
            );
            ui::print(printer, &format!("    {} — quitter", "quit".bright_cyan()));
            ui::print(printer, "");
        }
        "pwd" => ui::print(printer, &format!("  {}", etat.cwd_distant.bright_yellow())),
        "cd" => {
            if mots.len() < 2 {
                ui::warn(printer, "usage: cd <chemin>");
                return true;
            }
            etat.cwd_distant = normaliser_cwd(&etat.cwd_distant, mots[1]);
            ui::print(
                printer,
                &format!(
                    "  {} {}",
                    "cwd →".bright_black(),
                         etat.cwd_distant.bright_yellow()
                ),
            );
        }
        "msg" => {
            if mots.len() < 2 {
                ui::warn(printer, "usage: msg <texte>");
                return true;
            }
            let texte = mots[1..].join(" ");
            if tx
                .send(Message::Texte {
                    contenu: texte.clone(),
                      id: uuid::Uuid::new_v4().to_string(),
                })
                .await
                .is_err()
                {
                    ui::error(printer, "échec d'envoi");
                } else {
                    ui::send(printer, &texte);
                }
        }
        "share" => {
            if mots.len() < 3 {
                ui::warn(printer, "usage: share nas|transfert on|off");
                return true;
            }
            let activer = matches!(mots[2], "on" | "1");
            let champ = mots[1];
            if champ != "nas" && champ != "transfert" {
                return true;
            }
            let offres = {
                let mut g = session_active.write().await;
                let Some(s) = g.as_mut() else {
                    return true;
                };
                if champ == "nas" {
                    s.je_donne.nas = activer;
                } else {
                    s.je_donne.transfert = activer;
                }
                s.je_donne
            };
            let _ = tx.send(Message::PermUpdate { je_donne: offres }).await;
            match champ {
                "nas" if activer => ui::success(
                    printer,
                    &format!("tu autorises {} à voir TON NAS", pair_pseudo.bright_cyan()),
                ),
                "nas" => ui::warn(
                    printer,
                    &format!("tu retires l'accès NAS à {}", pair_pseudo.bright_cyan()),
                ),
                "transfert" if activer => ui::success(
                    printer,
                    &format!(
                        "tu autorises {} à t'envoyer des fichiers",
                        pair_pseudo.bright_cyan()
                    ),
                ),
                "transfert" => ui::warn(
                    printer,
                    &format!(
                        "tu retires l'envoi de fichiers à {}",
                        pair_pseudo.bright_cyan()
                    ),
                ),
                _ => {}
            }
        }
        "perm" => {
            let (je, il) = {
                let g = session_active.read().await;
                match g.as_ref() {
                    Some(s) => (s.je_donne, s.il_donne),
                    None => (Offres::default(), Offres::default()),
                }
            };
            ui::print(printer, "");
            ui::print(
                printer,
                &format!(
                    "  {} {}",
                    "┌─ Permissions avec".bright_black(),
                         pair_pseudo.bright_cyan().bold()
                ),
            );
            ui::print(
                printer,
                &format!(
                    "  {} Tu autorises : {}",
                    "│".bright_black(),
                         je.resume().bright_white()
                ),
            );
            ui::print(
                printer,
                &format!(
                    "  {} Il t'autorise : {}",
                    "│".bright_black(),
                         il.resume().bright_white()
                ),
            );
            ui::print(
                printer,
                &format!(
                    "  {} cwd distant   : {}",
                    "│".bright_black(),
                         etat.cwd_distant.bright_yellow()
                ),
            );
            ui::print(
                printer,
                &format!("  {}", "└─────────────────────────────".bright_black()),
            );
            ui::print(printer, "");
        }
        "ls" => {
            let il_donne = {
                let g = session_active.read().await;
                g.as_ref().map(|s| s.il_donne).unwrap_or_default()
            };
            if !il_donne.nas {
                ui::error(
                    printer,
                    &format!(
                        "{} ne t'a pas autorisé à voir son NAS",
                        pair_pseudo.bright_cyan()
                    ),
                );
                ui::info(printer, "demande-lui de faire : share nas on");
                return true;
            }
            let brut = mots.get(1).map(|s| s.to_string()).unwrap_or_default();
            let absolu = if brut.is_empty() {
                etat.cwd_distant.clone()
            } else if brut.starts_with('/') {
                brut
            } else {
                format!("{}/{}", etat.cwd_distant.trim_end_matches('/'), brut)
            };
            if tx
                .send(Message::LsDemande { chemin: absolu })
                .await
                .is_err()
                {
                    ui::error(printer, "échec d'envoi");
                }
        }
        "get" => {
            if mots.len() < 2 {
                ui::warn(printer, "usage: get <chemin> [dest]");
                return true;
            }
            let il_donne = {
                let g = session_active.read().await;
                g.as_ref().map(|s| s.il_donne).unwrap_or_default()
            };
            if !il_donne.nas {
                ui::error(printer, "NAS non accordé");
                return true;
            }
            let brut = mots[1].to_string();
            let chemin_distant = if brut.starts_with('/') {
                brut
            } else {
                format!("{}/{}", etat.cwd_distant.trim_end_matches('/'), brut)
            };
            let dest = if mots.len() >= 3 {
                PathBuf::from(mots[2])
            } else {
                PathBuf::from(
                    Path::new(&chemin_distant)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("fichier"),
                )
            };
            let nom_distant = Path::new(&chemin_distant)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("fichier")
            .to_string();
            {
                let g = session_active.read().await;
                if let Some(s) = g.as_ref() {
                    let t = match transfert_core::fichiers::TransfertEnCours::nouveau(
                        nom_distant.clone(),
                                                                                      0,
                                                                                      "".into(),
                                                                                      dest.clone(),
                    )
                    .await
                    {
                        Ok(t) => t,
                        Err(e) => {
                            ui::error(printer, &format!("création : {e}"));
                            return true;
                        }
                    };
                    *s.transfert.lock().await = Some(t);
                }
            }
            if tx
                .send(Message::FichierDemande {
                    sens: "get".into(),
                      nom: nom_distant,
                      chemin_distant,
                      taille: 0,
                      hash: "".into(),
                })
                .await
                .is_err()
                {
                    ui::error(printer, "échec");
                } else {
                    ui::info(printer, "téléchargement en cours…");
                }
        }
        "get-dossier" => {
            if mots.len() < 2 {
                ui::warn(printer, "usage: get-dossier <chemin>");
                return true;
            }
            let il_donne = {
                let g = session_active.read().await;
                g.as_ref().map(|s| s.il_donne).unwrap_or_default()
            };
            if !il_donne.nas {
                ui::error(printer, "NAS non accordé");
                return true;
            }
            let brut = mots[1].to_string();
            let chemin_distant = if brut.starts_with('/') {
                brut
            } else {
                format!("{}/{}", etat.cwd_distant.trim_end_matches('/'), brut)
            };
            if tx
                .send(Message::GetDossierDemande {
                    chemin: chemin_distant,
                })
                .await
                .is_err()
                {
                    ui::error(printer, "échec");
                } else {
                    ui::info(printer, "téléchargement du dossier en cours…");
                }
        }
        "envoi" | "envoie" => {
            if mots.len() < 2 {
                ui::warn(printer, "usage: envoie|envoi <f1> [f2] ...");
                return true;
            }
            let il_donne = {
                let g = session_active.read().await;
                g.as_ref().map(|s| s.il_donne).unwrap_or_default()
            };
            if !il_donne.transfert {
                ui::error(printer, "transfert non accordé");
                return true;
            }
            let paths: Vec<PathBuf> = mots[1..].iter().map(PathBuf::from).collect();
            let manquants: Vec<_> = paths.iter().filter(|p| !p.exists()).collect();
            if !manquants.is_empty() {
                for p in manquants {
                    ui::error(printer, &format!("introuvable : {}", p.display()));
                }
                return true;
            }
            let ui = ui_tx.clone();
            let pair = pair_pseudo.clone();
            let tx_clone = tx.clone();
            let (annulations, pause_states) = {
                let g = session_active.read().await;
                match g.as_ref() {
                    Some(s) => (s.annulations.clone(), s.pause_states.clone()),
                    None => {
                        drop(g);
                        ui::error(printer, "session fermée");
                        return true;
                    }
                }
            };
            // Utiliser le pipeline raw via cmd_tx
            let cmd_tx_opt = {
                let g = session_active.read().await;
                g.as_ref().map(|s| s.cmd_tx.clone())
            };
            let Some(cmd_tx) = cmd_tx_opt else {
                ui::error(printer, "session fermée");
                return true;
            };
            tokio::spawn(async move {
                for p in paths {
                    let nom = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("fichier")
                    .to_string();
                    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
                    if cmd_tx
                        .send(RawCommand::EnvoyerFichier {
                            path: p.clone(),
                              nom: nom.clone(),
                              reply_tx,
                        })
                        .await
                        .is_err()
                        {
                            let _ = ui
                            .send(UiEvent::ErreurFichier {
                                message: format!("{} : échec d'envoi de la commande raw", p.display()),
                            })
                            .await;
                            continue;
                        }
                        match reply_rx.await {
                            Ok(Ok(())) => {}
                            Ok(Err(e)) => {
                                let _ = ui
                                .send(UiEvent::ErreurFichier {
                                    message: format!("{} : {e}", p.display()),
                                })
                                .await;
                            }
                            Err(_) => {
                                let _ = ui
                                .send(UiEvent::ErreurFichier {
                                    message: format!("{} : session interrompue", p.display()),
                                })
                                .await;
                            }
                        }
                }
            });
        }
        "envoi-dossier" | "envoie-dossier" => {
            if mots.len() < 2 {
                ui::warn(printer, "usage: envoie-dossier|envoi-dossier <dir>");
                return true;
            }
            let il_donne = {
                let g = session_active.read().await;
                g.as_ref().map(|s| s.il_donne).unwrap_or_default()
            };
            if !il_donne.transfert {
                ui::error(printer, "transfert non accordé");
                return true;
            }
            let dir = PathBuf::from(mots[1]);
            if !dir.is_dir() {
                ui::error(printer, "n'est pas un dossier");
                return true;
            }
            let base_name = dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("dossier")
            .to_string();
            let fichiers = match transfert_core::fichiers::parcourir_dossier(&dir) {
                Ok(f) => f,
                Err(e) => {
                    ui::error(printer, &e);
                    return true;
                }
            };
            if fichiers.is_empty() {
                ui::warn(printer, "dossier vide");
                return true;
            }
            let total: u64 = fichiers
            .iter()
            .filter_map(|(p, _)| std::fs::metadata(p).ok().map(|m| m.len()))
            .sum();
            ui::info(
                printer,
                &format!(
                    "{} → {} fichiers, {}",
                    base_name,
                    fichiers.len(),
                         ui::taille(total)
                ),
            );
            let ui = ui_tx.clone();
            let pair = pair_pseudo.clone();
            let tx_clone = tx.clone();
            let (annulations2, pause_states2) = {
                let g = session_active.read().await;
                match g.as_ref() {
                    Some(s) => (s.annulations.clone(), s.pause_states.clone()),
                    None => {
                        drop(g);
                        ui::error(printer, "session fermée");
                        return true;
                    }
                }
            };
            // Utiliser le pipeline raw via cmd_tx
            let cmd_tx_opt = {
                let g = session_active.read().await;
                g.as_ref().map(|s| s.cmd_tx.clone())
            };
            let Some(cmd_tx) = cmd_tx_opt else {
                ui::error(printer, "session fermée");
                return true;
            };
            tokio::spawn(async move {
                let total = fichiers.len();
                for (i, (local, rel)) in fichiers.iter().enumerate() {
                    let nom_distant = format!("{}/{}", base_name, rel);
                    let _ = i;
                    let _ = total;
                    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
                    if cmd_tx
                        .send(RawCommand::EnvoyerFichier {
                            path: local.clone(),
                              nom: nom_distant.clone(),
                              reply_tx,
                        })
                        .await
                        .is_err()
                        {
                            let _ = ui
                            .send(UiEvent::ErreurFichier {
                                message: format!("{} : échec d'envoi de la commande raw", local.display()),
                            })
                            .await;
                            continue;
                        }
                        match reply_rx.await {
                            Ok(Ok(())) => {}
                            Ok(Err(e)) => {
                                let _ = ui
                                .send(UiEvent::ErreurFichier {
                                    message: format!("{} : {e}", local.display()),
                                })
                                .await;
                            }
                            Err(_) => {
                                let _ = ui
                                .send(UiEvent::ErreurFichier {
                                    message: format!("{} : session interrompue", local.display()),
                                })
                                .await;
                            }
                        }
                }
                let _ = ui
                .send(UiEvent::FichierEnvoye {
                    pair_pseudo: pair,
                    nom: base_name,
                })
                .await;
            });
        }
        "cat" | "head" | "stat" | "mkdir" | "rm" | "rmdir" | "touch" | "mv" | "cp" => {
            let il_donne = {
                let g = session_active.read().await;
                g.as_ref().map(|s| s.il_donne).unwrap_or_default()
            };
            if !il_donne.nas {
                ui::error(
                    printer,
                    &format!("{} ne t'a pas autorisé à voir son NAS", pair_pseudo),
                );
                return true;
            }
            let op = mots[0];
            let chemin = if op == "mv" || op == "cp" {
                if mots.len() < 3 {
                    ui::warn(printer, &format!("usage: {} <src> <dst>", op));
                    return true;
                }
                resoudre_chemin(&etat.cwd_distant, mots[1])
            } else {
                if mots.len() < 2 {
                    ui::warn(printer, &format!("usage: {} <chemin> [n]", op));
                    return true;
                }
                resoudre_chemin(&etat.cwd_distant, mots[1])
            };
            let arg = if op == "mv" || op == "cp" {
                resoudre_chemin(&etat.cwd_distant, mots[2])
            } else if op == "head" {
                mots.get(2).map(|s| s.to_string()).unwrap_or_default()
            } else {
                String::new()
            };
            if tx
                .send(Message::FsOpDemande {
                    op: op.into(),
                      chemin,
                      arg,
                })
                .await
                .is_err()
                {
                    ui::error(printer, "échec d'envoi");
                }
        }
        "annule" | "annuler" => {
            if mots.len() < 2 {
                ui::warn(printer, "usage: annule <nom>");
                return true;
            }
            let nom = mots[1..].join(" ");
            let annulations_opt = {
                let g = session_active.read().await;
                g.as_ref().map(|s| s.annulations.clone())
            };
            if let Some(map) = annulations_opt {
                let map = map.lock().await;
                if let Some(tok) = map.get(&nom) {
                    tok.cancel();
                }
            }
            if tx.send(Message::AnnulerFichier { nom: nom.clone() }).await.is_err() {
                ui::error(printer, "échec d'envoi");
            } else {
                ui::info(printer, &format!("annulation demandée : {}", nom));
            }
        }
        "pause" => {
            if mots.len() < 2 {
                ui::warn(printer, "usage: pause <nom>");
                return true;
            }
            let nom = mots[1..].join(" ");
            let ps_opt = {
                let g = session_active.read().await;
                g.as_ref().map(|s| s.pause_states.clone())
            };
            if let Some(map) = ps_opt {
                let map = map.lock().await;
                if let Some(ps) = map.get(&nom) {
                    ps.pause();
                } else {
                    ui::error(printer, &format!("transfert '{}' introuvable", nom));
                    return true;
                }
            }
            if tx.send(Message::PauseFichier { nom: nom.clone() }).await.is_err() {
                ui::error(printer, "échec d'envoi");
            } else {
                ui::info(printer, &format!("⏸  pause demandée : {}", nom));
            }
        }
        "reprendre" | "reprends" => {
            if mots.len() < 2 {
                ui::warn(printer, "usage: reprendre <nom>");
                return true;
            }
            let nom = mots[1..].join(" ");
            let ps_opt = {
                let g = session_active.read().await;
                g.as_ref().map(|s| s.pause_states.clone())
            };
            if let Some(map) = ps_opt {
                let map = map.lock().await;
                if let Some(ps) = map.get(&nom) {
                    ps.resume();
                } else {
                    ui::error(printer, &format!("transfert '{}' introuvable", nom));
                    return true;
                }
            }
            if tx.send(Message::ReprendreFichier { nom: nom.clone() }).await.is_err() {
                ui::error(printer, "échec d'envoi");
            } else {
                ui::info(printer, &format!("▶  reprise demandée : {}", nom));
            }
        }
        "transferts" => {
            let (annulations_opt, pause_states_opt) = {
                let g = session_active.read().await;
                match g.as_ref() {
                    Some(s) => (Some(s.annulations.clone()), Some(s.pause_states.clone())),
                    None => (None, None),
                }
            };
            let noms = {
                let mut set = std::collections::HashSet::new();
                if let Some(map) = annulations_opt {
                    for k in map.lock().await.keys() {
                        set.insert(k.clone());
                    }
                }
                if let Some(map) = pause_states_opt {
                    for k in map.lock().await.keys() {
                        set.insert(k.clone());
                    }
                }
                set
            };
            if noms.is_empty() {
                ui::info(printer, "aucun transfert en cours");
            } else {
                ui::print(printer, "");
                ui::print(printer, &format!("  {}", "Transferts en cours :".bright_white().bold()));
                let ps_opt2 = {
                    let g = session_active.read().await;
                    g.as_ref().map(|s| s.pause_states.clone())
                };
                for nom in noms {
                    let en_pause = if let Some(map) = &ps_opt2 {
                        let map = map.lock().await;
                        map.get(&nom).map(|ps| ps.en_pause.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(false)
                    } else {
                        false
                    };
                    let etat = if en_pause { "⏸  en pause".bright_yellow() } else { "· en cours".bright_white() };
                    ui::print(printer, &format!("    {} {} {}", "•".bright_cyan(), nom.bright_white(), etat));
                }
                ui::print(printer, "");
            }
        }
        "quit" | "exit" => {
            let _ = tx.send(Message::Bye).await;
            let _ = session_active.write().await.take();
            etat.cwd_distant = "/".to_string();
            ui::info(printer, "session fermée");
        }
        _ => {
            let texte = mots.join(" ");
            if tx
                .send(Message::Texte {
                    contenu: texte.clone(),
                      id: uuid::Uuid::new_v4().to_string(),
                })
                .await
                .is_err()
                {
                    ui::error(printer, "échec");
                } else {
                    ui::send(printer, &texte);
                }
        }
    }
    true
}

fn normaliser_cwd(cwd: &str, chemin: &str) -> String {
    let base = if chemin.starts_with('/') {
        "/".to_string()
    } else {
        cwd.to_string()
    };
    let mut parts: Vec<&str> = if chemin.starts_with('/') {
        Vec::new()
    } else {
        base.split('/').filter(|s| !s.is_empty()).collect()
    };
    for p in chemin.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    format!("/{}", parts.join("/"))
}

fn resoudre_chemin(cwd: &str, chemin: &str) -> String {
    if chemin.starts_with('/') {
        chemin.to_string()
    } else {
        format!("{}/{}", cwd.trim_end_matches('/'), chemin)
    }
}

fn afficher_pairs_to(printer: &mut Box<dyn ExternalPrinter + Send>, pairs: &[Pair]) {
    if pairs.is_empty() {
        ui::print(
            printer,
            &format!(
                "  {} {}",
                "·".bright_black(),
                     "(aucun pair sur le réseau)".bright_black()
            ),
        );
    } else {
        ui::print(
            printer,
            &format!("  {}", "Paires disponibles :".bright_black()),
        );
        for p in pairs {
            ui::print(
                printer,
                &format!(
                    "    {} {:<15} {} {}",
                    "•".bright_green(),
                         p.pseudo.bright_cyan(),
                         p.discovery_id.hex_court().bright_black(),
                         format!("@ {}", p.adresse).bright_black()
                ),
            );
        }
    }
}

fn traiter_event(
    event: UiEvent,
    etat: &mut ReplEtat,
    printer: &mut Box<dyn ExternalPrinter + Send>,
) {
    match event {
        UiEvent::ConnectionRequest {
            pair_pseudo,
            pair_discovery_id,
            adresse,
            intent,
        } => {
            etat.pending_info = Some(PendingInfo {
                pseudo: pair_pseudo.clone(),
                                     discovery_id: pair_discovery_id,
                                     intent: intent.clone(),
            });

            ui::print(printer, "");
            ui::print(
                printer,
                &format!(
                    "  {} {} {} {}",
                    "🔔".bright_yellow(),
                         "Demande de connexion".bright_yellow().bold(),
                         "de".bright_black(),
                         pair_pseudo.bright_cyan().bold()
                ),
            );
            ui::print(
                printer,
                &format!(
                    "  {} {}",
                    "  adresse".bright_black(),
                         adresse.to_string().bright_white()
                ),
            );
            if let Some(ref i) = intent {
                let label = match i.as_str() {
                    "chat" => "💬 Chat",
                    "transfert" => "📤 Transfert",
                    "periph" => "📁 Périphérique",
                    _ => "?",
                };
                ui::print(
                    printer,
                    &format!(
                        "  {} {}",
                        "  permission".bright_black(),
                             label.bright_cyan()
                    ),
                );
            }
            ui::info(printer, "→ tape 'accept' pour accepter, 'reject' pour refuser");
            ui::print(printer, "");
        }
        UiEvent::SessionOuverte {
            pair_pseudo,
            pair_discovery_id,
            pair_device_type: _,
            je_donne,
            il_donne,
        } => {
            ui::print(printer, "");
            ui::print(
                printer,
                &format!(
                    "  {}",
                    "┌─────────────────────────────────────────────────────".bright_green()
                ),
            );
            ui::print(
                printer,
                &format!(
                    "  {} 💬 Chat avec {} ({})",
                         "│".bright_green(),
                         pair_pseudo.bright_cyan().bold(),
                         pair_discovery_id.hex_court().bright_black()
                ),
            );
            let je_label = match (je_donne.nas, je_donne.transfert) {
                (true, true) => "Chat + Transfert + NAS",
                (false, true) => "Chat + Transfert",
                (true, false) => "Chat + NAS",
                (false, false) => "Chat seulement",
            };
            ui::print(
                printer,
                &format!(
                    "  {} Je donne : {}",
                    "│".bright_green(),
                         je_label.bright_white()
                ),
            );
            let il_label = match (il_donne.nas, il_donne.transfert) {
                (true, true) => "Chat + Transfert + NAS",
                (false, true) => "Chat + Transfert",
                (true, false) => "Chat + NAS",
                (false, false) => "Chat seulement",
            };
            ui::print(
                printer,
                &format!(
                    "  {} Il donne : {}",
                    "│".bright_green(),
                         il_label.bright_white()
                ),
            );
            ui::print(
                printer,
                &format!(
                    "  {}",
                    "└─────────────────────────────────────────────────────".bright_green()
                ),
            );
            ui::print(printer, "");
        }
        UiEvent::Texte {
            pair_pseudo,
            contenu,
            id: _,
        } => ui::recv(printer, &pair_pseudo, &contenu),
        UiEvent::TexteSupprime { pair_pseudo: _, id: _ } => {}
        UiEvent::PermUpdate {
            pair_pseudo,
            il_donne,
        } => ui::notif(
            printer,
            &format!(
                "{} change : il donne {}",
                pair_pseudo.bright_cyan(),
                     il_donne.resume().bright_white()
            ),
        ),
        UiEvent::SessionFermee {
            pair_pseudo,
            raison,
        } => {
            if let Some(rest) = pair_pseudo.strip_prefix("__PAIR__") {
                let parties: Vec<&str> = rest.splitn(3, "__").collect();
                if parties.len() == 3 {
                    if let Some(d) = DiscoveryId::depuis_hex(parties[1]) {
                        if let Ok(addr) = parties[2].parse() {
                            let p = Pair {
                                pseudo: parties[0].into(),
                                discovery_id: d,
                                adresse: addr,
                            };
                            if !etat.pairs.iter().any(|x| x.discovery_id == p.discovery_id) {
                                ui::print(
                                    printer,
                                    &format!(
                                        "  {} {} {} {}",
                                        "✨".bright_yellow(),
                                             p.pseudo.bright_cyan().bold(),
                                             p.discovery_id.hex_court().bright_black(),
                                             format!("@ {}", p.adresse).bright_black()
                                    ),
                                );
                                etat.pairs.push(p);
                            }
                        }
                    }
                }
            } else {
                ui::print(printer, "");
                ui::print(
                    printer,
                    &format!(
                        "  {} Session avec {} fermée — {}",
                        "🔚".bright_black(),
                             pair_pseudo.bright_cyan(),
                             raison.bright_black()
                    ),
                );
                ui::print(printer, "");
            }
        }
        UiEvent::ProgressionEnvoi { nom, envoye, total, .. } => {
            // Ignorer si terminé
            if etat.barres_terminees.contains(&nom) {
                return;
            }
            // Ignorer les updates finaux (finish s'en charge)
            if total > 0 && envoye < total {
                if !etat.barres.contains_key(&nom) {
                    etat.barres.insert(
                        nom.clone(),
                                       BarreTransfert::nouvelle(&nom, total, Sens::Envoi),
                    );
                }
                if let Some(b) = etat.barres.get_mut(&nom) {
                    b.afficher(envoye);
                }
            }
        }
        UiEvent::ProgressionReception { nom, recu, total, .. } => {
            if etat.barres_terminees.contains(&nom) {
                return;
            }
            if total > 0 && recu < total {
                if !etat.barres.contains_key(&nom) {
                    etat.barres.insert(
                        nom.clone(),
                                       BarreTransfert::nouvelle(&nom, total, Sens::Reception),
                    );
                }
                if let Some(b) = etat.barres.get_mut(&nom) {
                    b.afficher(recu);
                }
            }
        }
        UiEvent::FichierRecu {
            nom,
            chemin,
            hash_ok,
            ..
        } => {
            let icone = if hash_ok { "✅" } else { "⚠️ " };
            ui::print(
                printer,
                &format!(
                    "  {} {} {} {}",
                    icone.bright_green(),
                         nom.bright_green(),
                         "→".bright_black(),
                         chemin.display().to_string().bright_black()
                ),
            );
        }
        UiEvent::FichierEnvoye { nom, .. } => {
            ui::success(printer, &format!("{} envoyé", nom));
        }
        UiEvent::FichierAnnule { nom, .. } => {
            ui::info(printer, &format!("{} annulé", nom));
        }
        UiEvent::FichierEnPause { nom, .. } => {
            ui::info(printer, &format!("⏸  {} en pause", nom));
        }
        UiEvent::FichierRepris { nom, .. } => {
            ui::info(printer, &format!("▶  {} repris", nom));
        }
        UiEvent::ListeRecue {
            entrees, chemin, ..
        } => {
            let chemin_affiche = if chemin.is_empty() {
                "?"
            } else {
                chemin.as_str()
            };
            ui::print(printer, "");
            ui::print(
                printer,
                &format!(
                    "  {} {}",
                    "📁".bright_yellow(),
                         chemin_affiche.bright_yellow().bold()
                ),
            );
            for e in entrees {
                let icone = if e.dossier { "📁" } else { "📄" };
                let nom = if e.dossier {
                    e.nom.bright_cyan()
                } else {
                    e.nom.bright_white()
                };
                ui::print(
                    printer,
                    &format!(
                        "    {} {:<40} {}",
                        icone,
                        nom,
                        ui::taille(e.taille).bright_black()
                    ),
                );
            }
            ui::print(printer, "");
        }
        UiEvent::ErreurFichier { message } => {
            // Abandonner toutes les barres actives (on ne sait pas laquelle a échoué)
            for (_, b) in etat.barres.drain() {
                b.abandon(&message);
            }
            ui::error(printer, &message);
        }
        UiEvent::FsOpReponse {
            ok,
            message,
            sortie,
        } => {
            if let Some(s) = sortie {
                ui::print(printer, "");
                for line in s.lines() {
                    ui::print(printer, &format!("  {}", line));
                }
                ui::print(printer, "");
            }
            if !message.is_empty() {
                if ok {
                    ui::success(printer, &message);
                } else {
                    ui::error(printer, &message);
                }
            }
        }
        UiEvent::LsRecursifReponse { fichiers, erreur } => {
            if let Some(e) = erreur {
                ui::error(printer, &e);
            } else {
                ui::info(printer, &format!("{} fichiers", fichiers.len()));
            }
        }
    }
}
