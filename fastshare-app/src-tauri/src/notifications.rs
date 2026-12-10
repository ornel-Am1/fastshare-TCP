//! Notifications système via notify-send (Linux).
//! Fallback silencieux si absent.

use std::process::Command;

/// Envoie une notification système. Fail silencieux.
pub fn envoyer(titre: &str, corps: &str, urgence: &str) {
    let _ = Command::new("notify-send")
        .arg("--app-name=FastShare")
        .arg(format!("--urgency={}", urgence))
        .arg("--icon=dialog-information")
        .arg("--expire-time=4000")
        .arg(titre)
        .arg(corps)
        .spawn();
}

/// Variante silencieuse (urgence=low, expire court).
pub fn envoyer_low(titre: &str, corps: &str) {
    let _ = Command::new("notify-send")
        .arg("--app-name=FastShare")
        .arg("--urgency=low")
        .arg("--icon=dialog-information")
        .arg("--expire-time=2000")
        .arg(titre)
        .arg(corps)
        .spawn();
}

/// Variante urgente (urgency=critical, expire long).
pub fn envoyer_urgent(titre: &str, corps: &str) {
    let _ = Command::new("notify-send")
        .arg("--app-name=FastShare")
        .arg("--urgency=critical")
        .arg("--icon=dialog-warning")
        .arg("--expire-time=8000")
        .arg(titre)
        .arg(corps)
        .spawn();
}

pub fn format_taille(octets: u64) -> String {
    const K: u64 = 1024;
    const M: u64 = K * K;
    const G: u64 = M * K;
    if octets >= G { format!("{:.1} Go", octets as f64 / G as f64) }
    else if octets >= M { format!("{:.1} Mo", octets as f64 / M as f64) }
    else if octets >= K { format!("{:.1} Ko", octets as f64 / K as f64) }
    else { format!("{} o", octets) }
}
