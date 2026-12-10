use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "fastshare", version)]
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
        /// Pseudo du compte à utiliser. Si absent, affiche un menu.
        #[arg(long)]
        pseudo: Option<String>,
        /// Port TCP. Si occupé, un port libre est choisi automatiquement.
        #[arg(long, default_value_t = 8443)]
        port: u16,
        /// Chemin d'un fichier `.trfcompte` (optionnel).
        #[arg(long)]
        compte: Option<String>,
        /// Racine du NAS.
        #[arg(long)]
        racine: Option<String>,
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
        force: bool,
    },
    Charger {
        #[arg(long)]
        chemin: String,
    },
}
