//! Barre de progression : une ligne par update (`\n`), alignement fixe.
//! Pas de `\r` ni de clear — chaque update est une ligne définitive.

use std::io::{self, Write};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sens {
    Envoi,
    Reception,
}

/// Largeur fixe du nom (padding à droite avec espaces).
const NOM_WIDTH: usize = 25;
/// Largeur fixe de la barre (blocs `█` / `░`).
const BAR_WIDTH: usize = 25;

pub struct BarreTransfert {
    nom: String,
    total: u64,
    debut: Instant,
    dernier_affichage: Instant,
    derniere_position: u64,
    sens: Sens,
}

impl BarreTransfert {
    pub fn nouvelle(nom: &str, total: u64, sens: Sens) -> Self {
        Self {
            nom: nom.to_string(),
            total,
            debut: Instant::now(),
            // Reculer d'une seconde → la première barre s'affiche toujours
            dernier_affichage: Instant::now() - Duration::from_secs(1),
            derniere_position: 0,
            sens,
        }
    }

    /// Affiche une ligne de progression sur stderr.
    /// Throttle 500 ms (2 lignes/seconde) pour ne pas noyer le terminal.
    pub fn afficher(&mut self, position: u64) {
        // Si la position recule → nouveau transfert sur cette barre
        if position < self.derniere_position {
            self.debut = Instant::now();
            self.dernier_affichage = Instant::now() - Duration::from_secs(1);
            self.derniere_position = 0;
        }
        self.derniere_position = position;

        // On n'affiche pas à 100% — c'est finish() qui s'en charge
        if position >= self.total || self.total == 0 {
            return;
        }

        if self.dernier_affichage.elapsed() < Duration::from_millis(1000) {
            return;
        }
        self.dernier_affichage = Instant::now();

        let pct = (position * 100 / self.total) as u32;
        let elapsed = self.debut.elapsed().as_secs_f64();
        let debit = if elapsed > 0.1 {
            (position as f64 / 1_048_576.0) / elapsed
        } else {
            0.0
        };

        let ligne = formater_ligne(&self.nom, pct, debit, self.sens, false);
        let _ = writeln!(io::stderr(), "{}", ligne);
        let _ = io::stderr().flush();
    }

    /// Affiche la dernière barre (100%) + la ligne de résumé.
    pub fn finish(self) {
        let elapsed = self.debut.elapsed().as_secs_f64();
        let debit = if elapsed > 0.0 {
            (self.total as f64 / 1_048_576.0) / elapsed
        } else {
            0.0
        };

        // Barre à 100%
        let ligne = formater_ligne(&self.nom, 100, debit, self.sens, true);
        let _ = writeln!(io::stderr(), "{}", ligne);

        // Ligne de résumé
        let icone = match self.sens {
            Sens::Envoi => "✅",
            Sens::Reception => "✅",
        };
        let _ = writeln!(
            io::stderr(),
            "  {} {} : {} en {:.2}s ({:.1} Mo/s)",
            icone,
            self.nom,
            format_taille(self.total),
            elapsed,
            debit
        );
        let _ = io::stderr().flush();
    }

    /// Rien à nettoyer en mode `\n`.
    pub fn silencieux(self) {}

    pub fn abandon(&self, raison: &str) {
        let _ = writeln!(io::stderr(), "  ❌ {} : {}", self.nom, raison);
        let _ = io::stderr().flush();
    }
}

/// Construit une ligne de largeur fixe avec couleurs ANSI.
fn formater_ligne(nom: &str, pct: u32, debit: f64, sens: Sens, complet: bool) -> String {
    // Codes ANSI
    const RESET: &str = "\x1b[0m";
    const CYAN: &str = "\x1b[96m";       // envoi
    const BLEU: &str = "\x1b[94m";       // réception
    const VERT: &str = "\x1b[92m";       // succès / 100%
    const JAUNE: &str = "\x1b[93m";      // pourcentage
    const GRIS: &str = "\x1b[90m";       // nom
    const BLANC: &str = "\x1b[97m";      // débit

    let icone = match sens {
        Sens::Envoi => "📤",
        Sens::Reception => "📥",
    };

    // Couleur de la barre selon le sens
    let couleur_barre = match sens {
        Sens::Envoi => CYAN,
        Sens::Reception => BLEU,
    };

    // Couleur finale si complet
    let couleur_pct = if complet { VERT } else { JAUNE };

    // Nom tronqué à NOM_WIDTH chars max (avec "…")
    let nom_affiche: String = if nom.chars().count() > NOM_WIDTH {
        let tronque: String = nom.chars().take(NOM_WIDTH - 1).collect();
        format!("{}…", tronque)
    } else {
        nom.to_string()
    };
    let nom_len = nom_affiche.chars().count();
    let padding = " ".repeat(NOM_WIDTH.saturating_sub(nom_len));

    // Barre : NOM_WIDTH blocs, tous remplis si complet
    let filled = if complet {
        BAR_WIDTH
    } else {
        (pct as usize * BAR_WIDTH / 100).min(BAR_WIDTH)
    };
    let empty = BAR_WIDTH - filled;

    // Blocs pleins colorés, blocs vides en gris foncé
    let barres_pleines = format!("{}{}{}", couleur_barre, "█".repeat(filled), RESET);
    let barres_vides = format!("{}{}{}", GRIS, "░".repeat(empty), RESET);
    let bar = format!("{}{}", barres_pleines, barres_vides);

    format!(
        "  {icone} {gris}{nom}{padding}{reset} [{bar}] {couleur_pct}{pct:>3}%{reset} ({blanc}{debit:>6.1} Mo/s{reset})",
        icone = icone,
        gris = GRIS,
        nom = nom_affiche,
        padding = padding,
        reset = RESET,
        bar = bar,
        couleur_pct = couleur_pct,
        pct = pct,
        blanc = BLANC,
        debit = debit,
    )
}

fn format_taille(octets: u64) -> String {
    const K: u64 = 1024;
    const M: u64 = K * K;
    const G: u64 = M * K;
    if octets >= G {
        format!("{:.1} Go", octets as f64 / G as f64)
    } else if octets >= M {
        format!("{:.1} Mo", octets as f64 / M as f64)
    } else if octets >= K {
        format!("{:.1} Ko", octets as f64 / K as f64)
    } else {
        format!("{} o", octets)
    }
}
