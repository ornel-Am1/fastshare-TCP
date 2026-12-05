mod args;
mod barre;
mod repl;
mod ui;

use anyhow::{anyhow, Result};
use clap::Parser;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;
use transfert_core::serveur::TransfertConfig;
use transfert_core::{identite, stockage};

use crate::args::{Args, Commandes, CompteCmd};

fn home_utilisateur() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    match args.commande {
        Commandes::Compte { cmd } => cmd_compte(cmd).await,
        Commandes::Run {
            pseudo,
            port,
            compte,
            mdp,
            racine,
            no_hash: _,
        } => {
            let compte = Arc::new(charger_ou_creer(&pseudo, compte, mdp)?);
            let appareil = Arc::new(identite::Appareil::generer(&compte));
            let session_active = Arc::new(RwLock::new(None));
            let racine_nas = racine.map(PathBuf::from).unwrap_or_else(home_utilisateur);
            let transferts = home_utilisateur().join("Téléchargements").join("FastShare");
            let capacites = transfert_core::capacites::Capacites::charger_ou_benchmark(&transferts);
            let config = TransfertConfig {
                racine_nas,
                dossier_transferts: transferts,
                capacites,
            };
            repl::boucle(compte, appareil, session_active, port, config).await?;
            Ok(())
        }
    }
}

fn charger_ou_creer(
    pseudo: &str,
    chemin: Option<String>,
    mdp: Option<String>,
) -> Result<identite::Compte> {
    match (chemin, mdp) {
        (Some(c), Some(m)) => {
            let dev = ed25519_dalek::SigningKey::generate(&mut rand::rngs::OsRng);
            let charge =
                stockage::charger_compte(std::path::Path::new(&c), &m, &dev.verifying_key())
                    .map_err(|e| anyhow!("chargement : {e}"))?;
            Ok(charge.vers_compte())
        }
        _ => Ok(identite::Compte::creer(pseudo)),
    }
}

async fn cmd_compte(cmd: CompteCmd) -> Result<()> {
    match cmd {
        CompteCmd::Creer {
            pseudo,
            mdp,
            chemin,
            force,
        } => {
            let chemin = chemin
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(format!(".fastshare/{pseudo}.trfcompte")));
            let cle = ed25519_dalek::SigningKey::generate(&mut rand::rngs::OsRng);
            let d = identite::DiscoveryId::random();
            let dev = ed25519_dalek::SigningKey::generate(&mut rand::rngs::OsRng);
            stockage::sauvegarder_compte(
                &chemin,
                &pseudo,
                &cle,
                d,
                &dev.verifying_key(),
                &mdp,
                force,
            )
            .map_err(|e| anyhow!("{e}"))?;
            let c = identite::Compte::depuis_cle_privee(pseudo.clone(), &cle, d);
            println!("✅ compte créé : {pseudo}");
            println!("   account_id   : {}", c.account_id.hex_court());
            println!("   discovery_id : {}", c.discovery_id.hex_court());
            Ok(())
        }
        CompteCmd::Charger { chemin, mdp } => {
            let dev = ed25519_dalek::SigningKey::generate(&mut rand::rngs::OsRng);
            let c =
                stockage::charger_compte(std::path::Path::new(&chemin), &mdp, &dev.verifying_key())
                    .map_err(|e| anyhow!("{e}"))?;
            println!(
                "✅ compte chargé : {} (account {}, discovery {})",
                c.pseudo,
                c.account_id.hex_court(),
                c.discovery_id.hex_court()
            );
            Ok(())
        }
    }
}
