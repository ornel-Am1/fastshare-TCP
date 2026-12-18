mod args;
mod barre;
mod comptes;
mod repl;
mod ui;

use anyhow::{anyhow, Result};
use clap::Parser;
use std::path::PathBuf;
use std::sync::Arc;
use fastshare_core::pairs::PairsStore;
use fastshare_core::serveur::TransfertConfig;

use crate::args::{Args, Commandes};

fn home_utilisateur() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn trouver_port_libre(port_depart: u16) -> u16 {
    for port in port_depart..port_depart + 100 {
        if std::net::TcpListener::bind(("0.0.0.0", port)).is_ok() {
            return port;
        }
    }
    port_depart
}

/// Demande une entrée utilisateur (sans mot de passe, juste une string).
fn demander(prompt: &str) -> Result<String> {
    use std::io::{self, Write};
    print!("{}", prompt);
    io::stdout().flush()?;
    let mut s = String::new();
    io::stdin().read_line(&mut s)?;
    Ok(s.trim().to_string())
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    match args.commande {
        Commandes::Compte { cmd } => cmd_compte(cmd).await,
        Commandes::Run { pseudo, port, .. } => lancer_repl(pseudo, port).await,
    }
}

async fn lancer_repl(pseudo_arg: Option<String>, port_arg: u16) -> Result<()> {
    // ⚡ Port configurable : --port explicite, sinon FASTSHARE_PORT, sinon 8443
    let port_depart = if port_arg != 8443 {
        port_arg
    } else {
        fastshare_core::paths::port_depart()
    };
    let comptes = comptes::lister_comptes();

    let (compte, appareil) = if let Some(pseudo) = pseudo_arg {
        // Compte spécifié par --pseudo
        let info = comptes
            .iter()
            .find(|c| c.pseudo == pseudo)
            .ok_or_else(|| anyhow!("Aucun compte nommé '{}' — créez-en un avec `compte creer`", pseudo))?;
        comptes::charger_compte(&info.chemin).await?
    } else if comptes.is_empty() {
        // Aucun compte : création automatique
        println!("╔═══════════════════════════════════════════════════════════════╗");
        println!("║  Aucun compte trouvé dans ~/.fastshare/                       ║");
        println!("╚═══════════════════════════════════════════════════════════════╝");
        let pseudo = demander("Pseudo : ")?;
        if pseudo.is_empty() {
            return Err(anyhow!("Pseudo requis"));
        }
        println!("Création du compte '{}'…", pseudo);
        comptes::creer_compte(&pseudo).await?
    } else {
        // Menu de sélection
        println!("╔═══════════════════════════════════════════════════════════════╗");
        println!("║  Comptes disponibles                                          ║");
        println!("╚═══════════════════════════════════════════════════════════════╝");
        for (i, c) in comptes.iter().enumerate() {
            let etat = if c.est_valide { "✅" } else { "⚠ " };
            println!(
                "  {} {}. {}  (account {}, device {})",
                etat, i + 1, c.pseudo, c.account_id, c.device_id
            );
        }
        println!("  0. Créer un nouveau compte");
        let choix = demander("Choix [0-N] : ")?;
        let choix: usize = choix.parse().map_err(|_| anyhow!("choix invalide"))?;

        if choix == 0 {
            let pseudo = demander("Pseudo : ")?;
            if pseudo.is_empty() {
                return Err(anyhow!("Pseudo requis"));
            }
            comptes::creer_compte(&pseudo).await?
        } else {
            let info = comptes
                .get(choix - 1)
                .ok_or_else(|| anyhow!("choix hors limites"))?;
            comptes::charger_compte(&info.chemin).await?
        }
    };

    let port = trouver_port_libre(port_depart);
    if port != port_depart {
        println!("ℹ  Port {} occupé, utilisation du port {} libre", port_depart, port);
    }

    let compte = Arc::new(compte);
    let appareil = Arc::new(appareil);
    let session_active = Arc::new(tokio::sync::RwLock::new(None));

    let racine_nas = home_utilisateur();
    let transferts = home_utilisateur().join("Téléchargements").join("FastShare");
    let _ = std::fs::create_dir_all(&transferts);

    let capacites = fastshare_core::capacites::Capacites::charger_ou_detecter();
    let etat = Arc::new(
        fastshare_core::etat::Etat::ouvrir_pour_compte(
            &compte.account_id,
            fastshare_core::etat::ModePersistance::Persistant,
        )
        .map_err(|e| anyhow!("etat : {e}"))?,
    );
    etat.purger_au_demarrage().await.map_err(|e| anyhow!("purge : {e}"))?;

    let pairs = Arc::new(
        PairsStore::ouvrir_pour_compte(&compte.account_id)
            .map_err(|e| anyhow!("pairs : {e}"))?,
    );

    // ⚡ Charger les règles d'exposition NAS (visibilité + éléments exposés)
    let nas_cfg_path = home_utilisateur().join(".fastshare").join("nas_exposure.json");
    let nas_exposure = fastshare_core::nas::charger_depuis(&nas_cfg_path);

    let config = TransfertConfig {
        racine_nas,
        dossier_transferts: transferts,
        capacites,
        etat,
        pairs: pairs.clone(),
        nas_exposure: Arc::new(tokio::sync::RwLock::new(nas_exposure)),
    };

    println!("\n  🚀 Lancement sur le port {}\n", port);
    repl::boucle(compte, appareil, session_active, port, config).await?;
    Ok(())
}

async fn cmd_compte(cmd: crate::args::CompteCmd) -> Result<()> {
    match cmd {
        crate::args::CompteCmd::Creer { pseudo, .. } => {
            comptes::creer_compte(&pseudo).await?;
            println!("✅ Compte '{}' créé dans ~/.fastshare/{}.trfcompte", pseudo, pseudo);
            Ok(())
        }
        crate::args::CompteCmd::Charger { chemin } => {
            let (compte, appareil) =
                comptes::charger_compte(std::path::Path::new(&chemin)).await?;
            println!(
                "✅ Compte chargé : {} (account {}, device {})",
                compte.pseudo,
                compte.account_id.hex_court(),
                appareil.device_id().hex_court()
            );
            Ok(())
        }
    }
}
