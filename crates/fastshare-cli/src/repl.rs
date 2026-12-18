//! REPL interactif avec rustyline + ExternalPrinter (redraw propre du prompt).
//!
//! Adapté aux nouvelles API :
//! - `SessionManager::ouvrir_client` (au lieu de `client::ouvrir_session`)
//! - `SessionHandle::envoyer_fichier` / `annuler` / `pause` / `reprendre`
//!   (au lieu de `RawCommand` + `annulations`/`pause_states` bruts)
//! - `serveur::demarrer(port, compte, appareil, manager, config)`
//! - `PairsStore::ouvrir_pour_compte` (au lieu de `charger`)
//! - `ConnectionRequest` : pas encore émis (refus par défaut côté serveur),
//!   mais le code de traitement reste en place pour quand le flux sera câblé.

use anyhow::Result;
use colored::*;
use rustyline::error::ReadlineError;
use rustyline::ExternalPrinter;
use rustyline::{Config, DefaultEditor, Editor};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};

use fastshare_core::identite::{Appareil, Compte};
use fastshare_core::ids::{AccountId, DeviceId, Intent, PendingKey, TransferId};
use fastshare_core::manager::SessionManager;
use fastshare_core::offres::Offres;
use fastshare_core::serveur::{TransfertConfig, UiEvent};
use fastshare_core::session::SessionHandle;
use fastshare_core::visibilite::{self, Pair};
use fastshare_core::serveur;

use crate::barre::{BarreTransfert, Sens};
use crate::ui;

// ════════════════════════════════════════════════════════════
// Helpers async pour lire les métadonnées de session depuis la BD
// ════════════════════════════════════════════════════════════

async fn lire_pseudo(
    etat: &fastshare_core::etat::Etat,
    session_active: &Arc<RwLock<Option<SessionHandle>>>,
) -> String {
    if let Some(s) = session_active.read().await.as_ref() {
        if let Ok(Some(row)) = etat.session(&s.session_id).await {
            return row.pseudo;
        }
    }
    String::new()
}

async fn lire_je_donne(
    etat: &fastshare_core::etat::Etat,
    session_active: &Arc<RwLock<Option<SessionHandle>>>,
) -> Offres {
    if let Some(s) = session_active.read().await.as_ref() {
        if let Ok(Some(row)) = etat.session(&s.session_id).await {
            return Offres {
                nas: row.je_donne_nas,
                transfert: row.je_donne_trf,
            };
        }
    }
    Offres::default()
}

async fn lire_il_donne(
    etat: &fastshare_core::etat::Etat,
    session_active: &Arc<RwLock<Option<SessionHandle>>>,
) -> Offres {
    if let Some(s) = session_active.read().await.as_ref() {
        if let Ok(Some(row)) = etat.session(&s.session_id).await {
            return Offres {
                nas: row.il_donne_nas,
                transfert: row.il_donne_trf,
            };
        }
    }
    Offres::default()
}

// =============================================================================
// État du REPL
// =============================================================================

#[derive(Clone)]
struct PendingInfo {
    pseudo: String,
    account_id: AccountId,
    device_id: DeviceId,
    intent: Intent,
}

struct ReplEtat {
    pairs: Vec<Pair>,
    cwd_distant: String,
    pseudo: String,
    account_id: String,
    device_id: String,
    barres: HashMap<String, BarreTransfert>,
    barres_terminees: HashSet<String>,
    pending_info: Option<PendingInfo>,
    /// noms de transferts envoyés → TransferId (pour annuler/pause/reprendre).
    noms_transferts: HashMap<String, TransferId>,
    /// true pendant une auto-connexion (évite les doublons).
    auto_connecting: bool,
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
        "device_id   ".bright_black(),
        appareil.device_id().hex_court().bright_white()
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

    let device_id = appareil.device_id();
    let (vis_handle, mut vis_rx) = visibilite::demarrer_annonce(
        compte.pseudo.clone(),
        compte.account_id,
        device_id,
        port,
    )?;

    let manager = Arc::new(SessionManager::nouveau(
        config.etat.clone(),
        config.clone(),
        ui_tx.clone(),
        config.pairs.clone(),
    ));

    let srv = serveur::demarrer(
        port,
        compte.clone(),
        appareil.clone(),
        manager.clone(),
        config.clone(),
    )?;

    let mut etat = ReplEtat {
        pairs: Vec::new(),
        cwd_distant: "/".to_string(),
        pseudo: compte.pseudo.clone(),
        account_id: compte.account_id.hex_court(),
        device_id: device_id.hex_court(),
        barres: HashMap::new(),
        barres_terminees: HashSet::new(),
        pending_info: None,
        noms_transferts: HashMap::new(),
        auto_connecting: false,
    };

    println!("  {} Scan initial…", "🔍".bright_blue());
    if let Ok(mut p) = visibilite::scanner(
        std::time::Duration::from_secs(2),
        Some(compte.account_id),
        Some(device_id),
    )
    .await
    {
        p.retain(|pair| !(pair.account_id == compte.account_id && pair.device_id == device_id));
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
                        "__PAIR__{}__{}__{}__{}",
                        pair.pseudo,
                        pair.account_id.hex(),
                        pair.device_id.hex(),
                        pair.adresse
                    ),
                    pair_device_id: pair.device_id,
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
                    let pair_actif = {
                        let pseudo = lire_pseudo(&config.etat, &session_active).await;
                        if pseudo.is_empty() { None } else { Some(pseudo) }
                    };
                    let _ = tx_prompt.send(ui::prompt(&etat.pseudo, pair_actif.as_deref(), &etat.cwd_distant));
                    continue;
                }

                if !traiter_commande(l, &compte, &appareil, &session_active,
                    &ui_tx, &mut etat, &config, &manager, &mut printer).await { break; }

                let pair_actif = {
                    let pseudo = lire_pseudo(&config.etat, &session_active).await;
                    if pseudo.is_empty() { None } else { Some(pseudo) }
                };
                let _ = tx_prompt.send(ui::prompt(&etat.pseudo, pair_actif.as_deref(), &etat.cwd_distant));
            }
            Some(event) = ui_rx.recv() => {
                traiter_event(event, &mut etat, &mut printer, &session_active, &manager).await;

                let pair_actif = {
                    let pseudo = lire_pseudo(&config.etat, &session_active).await;
                    if pseudo.is_empty() { None } else { Some(pseudo) }
                };
                let _ = tx_prompt.send(ui::prompt(&etat.pseudo, pair_actif.as_deref(), &etat.cwd_distant));
            }
        }
    }

    for (_, b) in etat.barres.drain() {
        b.silencieux();
    }
    if let Some(s) = session_active.write().await.take() {
        let _ = s.fermer().await;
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
                p.device_id.hex_court().bright_black(),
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
    manager: &Arc<SessionManager>,
    printer: &mut Box<dyn ExternalPrinter + Send>,
) -> bool {
    let _ = config; // utilisé via manager, gardé pour signature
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
                &format!("  {} {}", "pseudo      ".bright_black(), etat.pseudo.bright_white()),
            );
            ui::print(
                printer,
                &format!("  {} {}", "account_id  ".bright_black(), etat.account_id.bright_white()),
            );
            ui::print(
                printer,
                &format!("  {} {}", "device_id   ".bright_black(), etat.device_id.bright_white()),
            );
            ui::print(printer, "");
            return true;
        }
        _ => {}
    }

    if matches!(mots[0], "accept" | "reject" | "pending") {
        return gerer_accept_reject_pending(mots[0], etat, manager, printer).await;
    }

    // ⚡ Vérifier que le handle est toujours VIVANT
    if session_active.read().await.is_some() {
        let vivant = {
            let s = session_active.read().await;
            if let Some(h) = s.as_ref() {
                config.etat.session(&h.session_id).await.ok().flatten().is_some()
            } else {
                false
            }
        };
        if !vivant {
            let _ = session_active.write().await.take();
            ui::warn(printer, "session terminée");
        }
    }

    // ⚡ Auto-connexion si commande de chat et pas de session
    let commandes_chat = [
        "msg", "envoie", "envoi", "get", "get-dossier", "ls", "pwd", "cd",
        "cat", "head", "stat", "mkdir", "rm", "rmdir", "touch", "mv", "cp",
        "share", "perm", "annule", "annuler", "pause", "reprendre", "transferts",
    ];
    let est_commande_chat = commandes_chat.contains(&mots[0]);

    if est_commande_chat && session_active.read().await.is_none() {
        // ⚡ Anti-boucle
        if etat.auto_connecting {
            ui::warn(printer, "connexion déjà en cours…");
            return true;
        }
        if etat.pairs.is_empty() {
            ui::error(printer, "aucun pair — fais 'scan' d'abord");
            return true;
        }
        etat.auto_connecting = true;
        let pair = etat.pairs[0].clone();
        ui::info(printer, &format!("connexion automatique à {}…", pair.pseudo));
        let addr = pair.adresse;
        let active = session_active.clone();
        let compte_c = compte.clone();
        let appareil_c = appareil.clone();
        let manager_c = manager.clone();
        let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), String>>();
        tokio::spawn(async move {
            match manager_c
                .ouvrir_client(addr, &compte_c, &appareil_c, Intent::Transfert)
                .await
            {
                Ok(h) => {
                    *active.write().await = Some(h);
                    let _ = tx.send(Ok(()));
                }
                Err(e) => {
                    let _ = tx.send(Err(e));
                }
            }
        });
        let resultat = rx.await;
        etat.auto_connecting = false;
        match resultat {
            Ok(Ok(())) => {
                ui::success(printer, &format!("session ouverte avec {}", pair.pseudo));
            }
            Ok(Err(e)) => {
                ui::error(printer, &format!("échec : {e}"));
                return true;
            }
            Err(_) => {
                ui::error(printer, "échec d'ouverture");
                return true;
            }
        }
    }

    if session_active.read().await.is_some() {
        return traiter_chat(&mots, session_active, ui_tx, etat, config, printer).await;
    }
    traiter_accueil(
        &mots, compte, appareil, session_active, ui_tx, etat, config, manager, printer,
    )
    .await
}

async fn gerer_accept_reject_pending(
    cmd: &str,
    etat: &mut ReplEtat,
    manager: &Arc<SessionManager>,
    printer: &mut Box<dyn ExternalPrinter + Send>,
) -> bool {
    match cmd {
        "accept" | "reject" => {
            let accepte = cmd == "accept";
            let Some(info) = etat.pending_info.as_ref() else {
                ui::warn(printer, "aucune demande en attente (déjà acceptée ou expirée ?)");
                return true;
            };
            let key = PendingKey::nouveau(info.account_id, info.device_id, info.intent);
            let pseudo = info.pseudo.clone();
            if manager.repondre_pending(&key, accepte).await {
                if accepte {
                    ui::success(printer, &format!("connexion acceptée avec {}", pseudo.bright_cyan()));
                } else {
                    ui::info(printer, &format!("connexion refusée : {}", pseudo));
                }
                etat.pending_info = None;
            } else {
                ui::warn(printer, "demande expirée ou déjà traitée");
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
                        info.intent.label()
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
    manager: &Arc<SessionManager>,
    printer: &mut Box<dyn ExternalPrinter + Send>,
) -> bool {
    match mots[0] {
        "accept" | "reject" | "pending" => {
            gerer_accept_reject_pending(mots[0], etat, manager, printer).await;
        }
        "help" | "?" => {
            ui::print(printer, "");
            ui::print(printer, &format!("  {}", "Commandes accueil :".bright_white().bold()));
            ui::print(printer, &format!("    {} — rescanner le réseau", "scan".bright_cyan()));
            ui::print(printer, &format!("    {} — ouvrir un chat", "chat <device_id>".bright_cyan()));
            ui::print(printer, &format!("    {} — infos compte", "whoami".bright_cyan()));
            ui::print(printer, &format!("    {} — effacer l'écran", "clear".bright_cyan()));
            ui::print(printer, &format!("    {} — quitter", "quit".bright_cyan()));
            ui::print(printer, "");
        }
        "scan" => {
            ui::print(printer, "");
            ui::info(printer, "Scan en cours…");
            if let Ok(mut p) = visibilite::scanner(
                std::time::Duration::from_secs(3),
                Some(compte.account_id),
                Some(appareil.device_id()),
            )
            .await
            {
                p.retain(|pair| {
                    !(pair.account_id == compte.account_id
                        && pair.device_id == appareil.device_id())
                });
                etat.pairs = p;
                ui::print(printer, "");
                afficher_pairs_to(printer, &etat.pairs);
                ui::print(printer, "");
            }
        }
        "chat" => {
            if mots.len() < 2 {
                ui::warn(printer, "usage: chat <device_id>");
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
                .find(|p| p.device_id.hex().starts_with(&prefix))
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
            let manager_c = manager.clone();
            etat.cwd_distant = "/".to_string();

            // ⚡ Attendre l'ouverture AVANT de rendre la main
            let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), String>>();
            tokio::spawn(async move {
                match manager_c
                    .ouvrir_client(addr, &compte_c, &appareil_c, Intent::Transfert)
                    .await
                {
                    Ok(handle) => {
                        *active.write().await = Some(handle);
                        let _ = tx.send(Ok(()));
                    }
                    Err(e) => {
                        let _ = ui
                            .send(UiEvent::ErreurFichier {
                                message: format!("connexion : {e}"),
                            })
                            .await;
                        let _ = tx.send(Err(e));
                    }
                }
            });

            match rx.await {
                Ok(Ok(())) => ui::success(printer, &format!("session ouverte avec {}", pair.pseudo)),
                Ok(Err(e)) => ui::error(printer, &format!("échec : {e}")),
                Err(_) => ui::error(printer, "échec d'ouverture"),
            }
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
    etat_repl: &mut ReplEtat,
    config: &TransfertConfig,
    printer: &mut Box<dyn ExternalPrinter + Send>,
) -> bool {
    // On clone le handle (clone léger) pour éviter de tenir le lock.
    let handle_opt = { session_active.read().await.clone() };
    let Some(handle) = handle_opt else {
        return true;
    };
    let pair_pseudo = lire_pseudo(&config.etat, session_active).await;
    let _ = ui_tx;

    match mots[0] {
        "help" | "?" => {
            ui::print(printer, "");
            ui::print(printer, &format!("  {}", "Commandes chat :".bright_white().bold()));
            ui::print(printer, &format!("    {} — message texte", "msg <texte>".bright_cyan()));
            ui::print(printer, &format!("    {} — permissions", "share nas|transfert on|off".bright_cyan()));
            ui::print(printer, &format!("    {} — voir les permissions", "perm".bright_cyan()));
            ui::print(printer, &format!("    {} — lister", "ls [chemin]".bright_cyan()));
            ui::print(printer, &format!("    {} — cwd distant", "pwd".bright_cyan()));
            ui::print(printer, &format!("    {} — changer de dossier", "cd <chemin>".bright_cyan()));
            ui::print(printer, &format!("    {} — télécharger", "get <chemin> [dest]".bright_cyan()));
            ui::print(printer, &format!("    {} — télécharger un dossier", "get-dossier <chemin>".bright_cyan()));
            ui::print(printer, &format!("    {} — envoyer fichiers", "envoie <f1> [f2] ...".bright_cyan()));
            ui::print(printer, &format!("    {} — envoyer un dossier", "envoie-dossier <dir>".bright_cyan()));
            ui::print(printer, &format!("    {} — annuler un transfert", "annule <nom>".bright_cyan()));
            ui::print(printer, &format!("    {} — mettre en pause", "pause <nom>".bright_cyan()));
            ui::print(printer, &format!("    {} — reprendre", "reprendre <nom>".bright_cyan()));
            ui::print(printer, &format!("    {} — lister les transferts", "transferts".bright_cyan()));
            ui::print(printer, "");
            ui::print(printer, &format!("  {}", "Commandes distantes :".bright_white().bold()));
            ui::print(printer, &format!("    {} — afficher un fichier", "cat <chemin>".bright_cyan()));
            ui::print(printer, &format!("    {} — premières lignes", "head <chemin> [n]".bright_cyan()));
            ui::print(printer, &format!("    {} — métadonnées", "stat <chemin>".bright_cyan()));
            ui::print(printer, &format!("    {} — créer un dossier", "mkdir <chemin>".bright_cyan()));
            ui::print(printer, &format!("    {} — supprimer un fichier", "rm <chemin>".bright_cyan()));
            ui::print(printer, &format!("    {} — supprimer un dossier", "rmdir <chemin>".bright_cyan()));
            ui::print(printer, &format!("    {} — créer un fichier vide", "touch <chemin>".bright_cyan()));
            ui::print(printer, &format!("    {} — déplacer/renommer", "mv <src> <dst>".bright_cyan()));
            ui::print(printer, &format!("    {} — copier", "cp <src> <dst>".bright_cyan()));
            ui::print(printer, &format!("    {} — quitter", "quit".bright_cyan()));
            ui::print(printer, "");
        }
        "pwd" => ui::print(printer, &format!("  {}", etat_repl.cwd_distant.bright_yellow())),
        "cd" => {
            if mots.len() < 2 {
                ui::warn(printer, "usage: cd <chemin>");
                return true;
            }
            etat_repl.cwd_distant = normaliser_cwd(&etat_repl.cwd_distant, mots[1]);
            ui::print(
                printer,
                &format!("  {} {}", "cwd →".bright_black(), etat_repl.cwd_distant.bright_yellow()),
            );
        }
        "msg" => {
            if mots.len() < 2 {
                ui::warn(printer, "usage: msg <texte>");
                return true;
            }
            let texte = mots[1..].join(" ");
            if handle.envoyer_texte(texte.clone(), uuid::Uuid::new_v4().to_string()).await.is_err()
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
                let sid = handle.session_id;
                let row = config.etat.session(&sid).await.ok().flatten();
                let mut nas = row.as_ref().map(|r| r.je_donne_nas).unwrap_or(false);
                let mut transfert = row.as_ref().map(|r| r.je_donne_trf).unwrap_or(false);
                if champ == "nas" {
                    nas = activer;
                } else {
                    transfert = activer;
                }
                let _ = config.etat.maj_session_offres(&sid, nas, transfert, false, false).await;
                Offres { nas, transfert }
            };
            let _ = handle.envoyer_perm_update(offres).await;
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
                    &format!("tu autorises {} à t'envoyer des fichiers", pair_pseudo.bright_cyan()),
                ),
                "transfert" => ui::warn(
                    printer,
                    &format!("tu retires l'envoi de fichiers à {}", pair_pseudo.bright_cyan()),
                ),
                _ => {}
            }
        }
        "perm" => {
            let je = lire_je_donne(&config.etat, session_active).await;
            let il = lire_il_donne(&config.etat, session_active).await;
            ui::print(printer, "");
            ui::print(
                printer,
                &format!("  {} {}", "┌─ Permissions avec".bright_black(), pair_pseudo.bright_cyan().bold()),
            );
            ui::print(printer, &format!("  {} Tu autorises : {}", "│".bright_black(), je.resume().bright_white()));
            ui::print(printer, &format!("  {} Il t'autorise : {}", "│".bright_black(), il.resume().bright_white()));
            ui::print(printer, &format!("  {} cwd distant   : {}", "│".bright_black(), etat_repl.cwd_distant.bright_yellow()));
            ui::print(printer, &format!("  {}", "└─────────────────────────────".bright_black()));
            ui::print(printer, "");
        }
        "ls" => {
            let il_donne = lire_il_donne(&config.etat, session_active).await;
            if !il_donne.nas {
                ui::error(
                    printer,
                    &format!("{} ne t'a pas autorisé à voir son NAS", pair_pseudo.bright_cyan()),
                );
                ui::info(printer, "demande-lui de faire : share nas on");
                return true;
            }
            let brut = mots.get(1).map(|s| s.to_string()).unwrap_or_default();
            let absolu = if brut.is_empty() {
                etat_repl.cwd_distant.clone()
            } else if brut.starts_with('/') {
                brut
            } else {
                format!("{}/{}", etat_repl.cwd_distant.trim_end_matches('/'), brut)
            };
            if handle.ls_distant(absolu).await.is_err() {
                ui::error(printer, "échec d'envoi");
            }
        }
        "get" => {
            if mots.len() < 2 {
                ui::warn(printer, "usage: get <chemin> [dest]");
                return true;
            }
            let il_donne = lire_il_donne(&config.etat, session_active).await;
            if !il_donne.nas {
                ui::error(printer, "NAS non accordé");
                return true;
            }
            let brut = mots[1].to_string();
            let chemin_distant = if brut.starts_with('/') {
                brut
            } else {
                format!("{}/{}", etat_repl.cwd_distant.trim_end_matches('/'), brut)
            };
            let nom_distant = Path::new(&chemin_distant)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("fichier")
                .to_string();
            let transfer_id = TransferId::random();
            etat_repl.noms_transferts.insert(nom_distant.clone(), transfer_id);
            if handle.get_fichier(transfer_id, nom_distant, chemin_distant).await.is_err()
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
            let il_donne = lire_il_donne(&config.etat, session_active).await;
            if !il_donne.nas {
                ui::error(printer, "NAS non accordé");
                return true;
            }
            let brut = mots[1].to_string();
            let chemin_distant = if brut.starts_with('/') {
                brut
            } else {
                format!("{}/{}", etat_repl.cwd_distant.trim_end_matches('/'), brut)
            };
            if handle.get_dossier(chemin_distant).await.is_err() {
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
            let il_donne = lire_il_donne(&config.etat, session_active).await;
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
            for p in paths {
                let nom = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("fichier")
                    .to_string();
                let transfer_id = TransferId::random();
                etat_repl.noms_transferts.insert(nom.clone(), transfer_id);
                let h = handle.clone();
                let p2 = p.clone();
                let n2 = nom.clone();
                tokio::spawn(async move {
                    if let Err(e) = h.envoyer_fichier(p2.clone(), n2, transfer_id, 0).await {
                        eprintln!("[envoi] {} : {e}", p2.display());
                    }
                });
            }
        }
        "envoi-dossier" | "envoie-dossier" => {
            if mots.len() < 2 {
                ui::warn(printer, "usage: envoie-dossier|envoi-dossier <dir>");
                return true;
            }
            let il_donne = lire_il_donne(&config.etat, session_active).await;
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
            let fichiers = match fastshare_core::fichiers::parcourir_dossier(&dir) {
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
                &format!("{} → {} fichiers, {}", base_name, fichiers.len(), ui::taille(total)),
            );
            for (local, rel) in fichiers {
                let nom_distant = format!("{}/{}", base_name, rel);
                let transfer_id = TransferId::random();
                etat_repl.noms_transferts.insert(nom_distant.clone(), transfer_id);
                let h = handle.clone();
                let local2 = local.clone();
                let nom2 = nom_distant.clone();
                tokio::spawn(async move {
                    if let Err(e) = h.envoyer_fichier(local2.clone(), nom2, transfer_id, 0).await {
                        eprintln!("[envoi-dossier] {} : {e}", local2.display());
                    }
                });
            }
        }
        "cat" | "head" | "stat" | "mkdir" | "rm" | "rmdir" | "touch" | "mv" | "cp" => {
            let il_donne = lire_il_donne(&config.etat, session_active).await;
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
                resoudre_chemin(&etat_repl.cwd_distant, mots[1])
            } else {
                if mots.len() < 2 {
                    ui::warn(printer, &format!("usage: {} <chemin> [n]", op));
                    return true;
                }
                resoudre_chemin(&etat_repl.cwd_distant, mots[1])
            };
            let arg = if op == "mv" || op == "cp" {
                resoudre_chemin(&etat_repl.cwd_distant, mots[2])
            } else if op == "head" {
                mots.get(2).map(|s| s.to_string()).unwrap_or_default()
            } else {
                String::new()
            };
            if handle.fs_op(op.to_string(), chemin, arg).await.is_err()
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
            let Some(tid) = etat_repl.noms_transferts.get(&nom).copied() else {
                ui::error(printer, &format!("transfert '{}' inconnu", nom));
                return true;
            };
            if handle.annuler(tid).await.is_err() {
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
            let Some(tid) = etat_repl.noms_transferts.get(&nom).copied() else {
                ui::error(printer, &format!("transfert '{}' inconnu", nom));
                return true;
            };
            if handle.pause(tid).await.is_err() {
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
            let Some(tid) = etat_repl.noms_transferts.get(&nom).copied() else {
                ui::error(printer, &format!("transfert '{}' inconnu", nom));
                return true;
            };
            if handle.reprendre(tid).await.is_err() {
                ui::error(printer, "échec d'envoi");
            } else {
                ui::info(printer, &format!("▶  reprise demandée : {}", nom));
            }
        }
        "transferts" => {
            let noms: Vec<String> = etat_repl.noms_transferts.keys().cloned().collect();
            if noms.is_empty() {
                ui::info(printer, "aucun transfert en cours");
            } else {
                ui::print(printer, "");
                ui::print(printer, &format!("  {}", "Transferts connus :".bright_white().bold()));
                for nom in noms {
                    ui::print(printer, &format!("    {} {}", "•".bright_cyan(), nom));
                }
                ui::print(printer, "");
            }
        }
        "quit" | "exit" => {
            let _ = handle.fermer().await;
            let _ = handle.fermer().await;
            let _ = session_active.write().await.take();
            etat_repl.cwd_distant = "/".to_string();
            ui::info(printer, "session fermée");
        }
        _ => {
            let texte = mots.join(" ");
            if handle.envoyer_texte(texte.clone(), uuid::Uuid::new_v4().to_string()).await.is_err()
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
            &format!("  {} {}", "·".bright_black(), "(aucun pair sur le réseau)".bright_black()),
        );
    } else {
        ui::print(printer, &format!("  {}", "Paires disponibles :".bright_black()));
        for p in pairs {
            ui::print(
                printer,
                &format!(
                    "    {} {:<15} {} {}",
                    "•".bright_green(),
                    p.pseudo.bright_cyan(),
                    p.device_id.hex_court().bright_black(),
                    format!("@ {}", p.adresse).bright_black()
                ),
            );
        }
    }
}

async fn traiter_event(
    event: UiEvent,
    etat: &mut ReplEtat,
    printer: &mut Box<dyn ExternalPrinter + Send>,
    session_active: &Arc<RwLock<Option<SessionHandle>>>,
    manager: &Arc<SessionManager>,
) {
    match event {
        UiEvent::ConnectionRequest {
            pair_pseudo,
            pair_account_id,
            pair_device_id,
            adresse,
            intent,
        } => {
            etat.pending_info = Some(PendingInfo {
                pseudo: pair_pseudo.clone(),
                account_id: pair_account_id,
                device_id: pair_device_id,
                intent,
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
            ui::print(printer, &format!("  {} {}", "  adresse".bright_black(), adresse.to_string().bright_white()));
            let label = match intent {
                Intent::Chat => "💬 Chat",
                Intent::Transfert => "📤 Transfert",
                Intent::Periph => "📁 Périphérique",
            };
            ui::print(printer, &format!("  {} {}", "  permission".bright_black(), label.bright_cyan()));
            ui::info(printer, "→ tape 'accept' pour accepter, 'reject' pour refuser");
            ui::print(printer, "");
        }
        UiEvent::SessionOuverte {
            pair_pseudo,
            pair_account_id: _,
            pair_device_id,
            pair_device_type: _,
            je_donne,
            il_donne,
        } => {
            // ⚡ Récupérer le handle depuis le manager et remplir session_active
            let handle_opt = manager.resoudre(&pair_device_id.hex()).await;
            if let Some(handle) = handle_opt {
                let mut active = session_active.write().await;
                if active.is_none() {
                    *active = Some(handle);
                    eprintln!("[REPL] session_active rempli pour {}", pair_pseudo);
                }
            } else {
                eprintln!("[REPL] ⚠️  handle introuvable pour {}", pair_pseudo);
            }

            ui::print(printer, "");
            ui::print(printer, &format!("  {}", "┌─────────────────────────────────────────────────────".bright_green()));
            ui::print(
                printer,
                &format!(
                    "  {} 💬 Chat avec {} ({})",
                    "│".bright_green(),
                    pair_pseudo.bright_cyan().bold(),
                    pair_device_id.hex_court().bright_black()
                ),
            );
            let je_label = match (je_donne.nas, je_donne.transfert) {
                (true, true) => "Chat + Transfert + NAS",
                (false, true) => "Chat + Transfert",
                (true, false) => "Chat + NAS",
                (false, false) => "Chat seulement",
            };
            ui::print(printer, &format!("  {} Je donne : {}", "│".bright_green(), je_label.bright_white()));
            let il_label = match (il_donne.nas, il_donne.transfert) {
                (true, true) => "Chat + Transfert + NAS",
                (false, true) => "Chat + Transfert",
                (true, false) => "Chat + NAS",
                (false, false) => "Chat seulement",
            };
            ui::print(printer, &format!("  {} Il donne : {}", "│".bright_green(), il_label.bright_white()));
            ui::print(printer, &format!("  {}", "└─────────────────────────────────────────────────────".bright_green()));
            ui::print(printer, "");
        }
        UiEvent::Texte { pair_pseudo, contenu, id: _ } => ui::recv(printer, &pair_pseudo, &contenu),
        UiEvent::TexteSupprime { .. } => {}
        UiEvent::PermUpdate { pair_pseudo, il_donne } => ui::notif(
            printer,
            &format!("{} change : il donne {}", pair_pseudo.bright_cyan(), il_donne.resume().bright_white()),
        ),
        UiEvent::SessionFermee { pair_pseudo, pair_device_id: _, raison } => {
            if let Some(rest) = pair_pseudo.strip_prefix("__PAIR__") {
                let parties: Vec<&str> = rest.splitn(4, "__").collect();
                if parties.len() == 4 {
                    if let (Some(a), Some(d)) = (
                        AccountId::depuis_hex(parties[1]),
                        DeviceId::depuis_hex(parties[2]),
                    ) {
                        if let Ok(addr) = parties[3].parse() {
                            let p = Pair {
                                pseudo: parties[0].into(),
                                account_id: a,
                                device_id: d,
                                adresse: addr,
                            };
                            if !etat.pairs.iter().any(|x| {
                                x.account_id == p.account_id && x.device_id == p.device_id
                            }) {
                                ui::print(
                                    printer,
                                    &format!(
                                        "  {} {} {} {}",
                                        "✨".bright_yellow(),
                                        p.pseudo.bright_cyan().bold(),
                                        p.device_id.hex_court().bright_black(),
                                        format!("@ {}", p.adresse).bright_black()
                                    ),
                                );
                                etat.pairs.push(p);
                            }
                        }
                    }
                }
            } else {
                // ⚡ Vider la session active
                let _ = session_active.write().await.take();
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
            if etat.barres_terminees.contains(&nom) {
                return;
            }
            if total > 0 && envoye < total {
                if !etat.barres.contains_key(&nom) {
                    etat.barres.insert(nom.clone(), BarreTransfert::nouvelle(&nom, total, Sens::Envoi));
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
                    etat.barres.insert(nom.clone(), BarreTransfert::nouvelle(&nom, total, Sens::Reception));
                }
                if let Some(b) = etat.barres.get_mut(&nom) {
                    b.afficher(recu);
                }
            }
        }
        UiEvent::FichierRecu { nom, chemin, hash_ok, .. } => {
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
        UiEvent::FichierEnvoye { nom, .. } => ui::success(printer, &format!("{} envoyé", nom)),
        UiEvent::FichierAnnule { nom, .. } => ui::info(printer, &format!("{} annulé", nom)),
        UiEvent::FichierEnPause { nom, .. } => ui::info(printer, &format!("⏸  {} en pause", nom)),
        UiEvent::FichierRepris { nom, .. } => ui::info(printer, &format!("▶  {} repris", nom)),
        UiEvent::ListeRecue { entrees, chemin, .. } => {
            let chemin_affiche = if chemin.is_empty() { "?" } else { chemin.as_str() };
            ui::print(printer, "");
            ui::print(
                printer,
                &format!("  {} {}", "📁".bright_yellow(), chemin_affiche.bright_yellow().bold()),
            );
            for e in entrees {
                let icone = if e.dossier { "📁" } else { "📄" };
                let nom = if e.dossier { e.nom.bright_cyan() } else { e.nom.bright_white() };
                ui::print(
                    printer,
                    &format!("    {} {:<40} {}", icone, nom, ui::taille(e.taille).bright_black()),
                );
            }
            ui::print(printer, "");
        }
        UiEvent::ErreurFichier { message } => {
            for (_, b) in etat.barres.drain() {
                b.abandon(&message);
            }
            ui::error(printer, &message);
        }
        UiEvent::FsOpReponse { ok, message, sortie } => {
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
