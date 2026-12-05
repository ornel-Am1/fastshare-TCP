use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "transfert-daemon", version)]
pub struct Args {
    #[command(subcommand)]
    pub commande: Commandes,
}

#[derive(Subcommand, Debug)]
pub enum Commandes {
    Compte {
        #[command(subcommand)]
        cmd: CompteCmd,
    },
    Run {
        #[arg(long)]
        pseudo: String,
        #[arg(long, default_value_t = 8443)]
        port: u16,
        #[arg(long)]
        compte: Option<String>,
        #[arg(long)]
        mdp: Option<String>,
        /// Racine du NAS exposée (défaut : ~/)
        #[arg(long)]
        racine: Option<String>,
        /// Désactive la vérification SHA-256 sur les transferts (LAN de confiance).
        #[arg(long, default_value_t = false)]
        no_hash: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum CompteCmd {
    Creer {
        #[arg(long)]
        pseudo: String,
        #[arg(long)]
        mdp: String,
        #[arg(long)]
        chemin: Option<String>,
        #[arg(long)]
        force: bool,
    },
    Charger {
        #[arg(long)]
        chemin: String,
        #[arg(long)]
        mdp: String,
    },
}
