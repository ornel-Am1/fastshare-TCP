//! Helpers de présentation : couleurs, formatage, prompt, bordures.

use colored::*;
use rustyline::ExternalPrinter;

/// Écrit via le printer rustyline (gère le redraw du prompt).
pub fn print(printer: &mut Box<dyn ExternalPrinter + Send>, msg: &str) {
    let _ = printer.print(format!("{}\n", msg));
}

#[allow(dead_code)]
pub fn print_raw(printer: &mut Box<dyn ExternalPrinter + Send>, msg: &str) {
    let _ = printer.print(msg.to_string());
}

/// Ligne de séparation visuelle.
#[allow(dead_code)]
pub fn separator() -> String {
    "─".repeat(60).bright_black().to_string()
}

/// Nettoie l'écran.
pub fn clear() {
    print!("\x1B[2J\x1B[1;1H");
    use std::io::Write;
    let _ = std::io::stdout().flush();
}

pub fn horodatage() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!(
        "{:02}:{:02}:{:02}",
        (secs / 3600) % 24,
        (secs / 60) % 60,
        secs % 60
    )
}

pub fn taille(octets: u64) -> String {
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

#[allow(dead_code)]
pub fn duree(s: f64) -> String {
    if s < 1.0 {
        format!("{:.0} ms", s * 1000.0)
    } else if s < 60.0 {
        format!("{:.2} s", s)
    } else if s < 3600.0 {
        format!("{:.0} min {:.0} s", (s / 60.0).floor(), s % 60.0)
    } else {
        format!(
            "{:.0} h {:.0} min",
            (s / 3600.0).floor(),
            (s % 3600.0) / 60.0
        )
    }
}

/// Prompt style : "alice @ bob:/Documents $"
pub fn prompt(pseudo: &str, pair: Option<&str>, cwd: &str) -> String {
    match pair {
        Some(p) => format!(
            "{} {} {}:{} {} ",
            pseudo.bright_cyan().bold(),
            "@".bright_black(),
            p.bright_magenta(),
            cwd.bright_yellow(),
            "$".bright_black()
        ),
        None => format!("{} {} ", pseudo.bright_cyan().bold(), "$".bright_black()),
    }
}

// =============================================================================
// Messages avec bordures et espacement
// =============================================================================

/// Message reçu d'un pair (avec bordure à gauche).
pub fn recv(printer: &mut Box<dyn ExternalPrinter + Send>, from: &str, msg: &str) {
    print(printer, "");
    print(
        printer,
        &format!(
            "  {} {} {} {}",
            "┃".bright_blue(),
            format!("[{}]", horodatage()).bright_black(),
            "📨".bright_blue(),
            format!("{}", from.bright_magenta().bold())
        ),
    );
    print(
        printer,
        &format!("  {} {}", "┃".bright_blue(), msg.bright_white()),
    );
    print(printer, "");
}

/// Message envoyé (avec bordure à gauche).
pub fn send(printer: &mut Box<dyn ExternalPrinter + Send>, msg: &str) {
    print(
        printer,
        &format!(
            "  {} {} {}",
            "┃".bright_green(),
            format!("[{}]", horodatage()).bright_black(),
            "📤".bright_green()
        ),
    );
    print(printer, &format!("  {} {}", "┃".bright_green(), msg));
    print(printer, "");
}

/// Notification de changement de permission.
pub fn notif(printer: &mut Box<dyn ExternalPrinter + Send>, msg: &str) {
    print(printer, "");
    print(
        printer,
        &format!(
            "  {} {} {}",
            "┃".bright_yellow(),
            "🔔".bright_yellow(),
            msg.bright_yellow()
        ),
    );
    print(printer, "");
}

/// Message de succès.
pub fn success(printer: &mut Box<dyn ExternalPrinter + Send>, msg: &str) {
    print(printer, "");
    print(
        printer,
        &format!(
            "  {} {} {}",
            "┃".bright_green(),
            "✅".bright_green(),
            msg.bright_green()
        ),
    );
    print(printer, "");
}

/// Message d'erreur.
pub fn error(printer: &mut Box<dyn ExternalPrinter + Send>, msg: &str) {
    print(printer, "");
    print(
        printer,
        &format!(
            "  {} {} {}",
            "┃".bright_red(),
            "❌".bright_red(),
            msg.bright_red()
        ),
    );
    print(printer, "");
}

/// Warning.
pub fn warn(printer: &mut Box<dyn ExternalPrinter + Send>, msg: &str) {
    print(printer, "");
    print(
        printer,
        &format!(
            "  {} {} {}",
            "┃".bright_yellow(),
            "⚠️ ".bright_yellow(),
            msg.bright_yellow()
        ),
    );
    print(printer, "");
}

/// Info (sans bordure, discret).
pub fn info(printer: &mut Box<dyn ExternalPrinter + Send>, msg: &str) {
    print(
        printer,
        &format!("  {} {}", "ℹ️ ".bright_black(), msg.bright_black()),
    );
}

/// Sortie de commande (texte brut, aligné).
#[allow(dead_code)]
pub fn output(printer: &mut Box<dyn ExternalPrinter + Send>, msg: &str) {
    print(printer, msg);
}

/// Ligne vide.
#[allow(dead_code)]
pub fn blank(printer: &mut Box<dyn ExternalPrinter + Send>) {
    print(printer, "");
}
