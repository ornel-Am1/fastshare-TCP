//! Priorité CPU et I/O maximale pour FastShare.
//!
//! - nice -20 : priorité maximale (nécessite CAP_SYS_NICE ou root)
//! - ionice -c 1 : priorité I/O temps-réel (nécessite root)
//! - taskset : affinité sur tous les cœurs (déjà par défaut, mais explicite)
//!
//! Toutes les opérations sont **best-effort** : si elles échouent
//! (pas root), on continue silencieusement.

#[cfg(target_os = "linux")]
pub fn appliquer_priorite_max() {
    use std::process::Command;

    let pid = std::process::id().to_string();

    // 1) nice -20 (priorité CPU max)
    match Command::new("renice")
        .args(["-n", "-20", "-p", &pid])
        .output()
    {
        Ok(out) if out.status.success() => {
            eprintln!("[priorite] nice -20 appliqué (pid {pid})");
        }
        _ => {
            eprintln!("[priorite] nice -20 échoué (pas root / pas CAP_SYS_NICE)");
        }
    }

    // 2) ionice -c 1 -n 0 (I/O temps-réel)
    match Command::new("ionice")
        .args(["-c", "1", "-n", "0", "-p", &pid])
        .output()
    {
        Ok(out) if out.status.success() => {
            eprintln!("[priorite] ionice -c 1 appliqué");
        }
        _ => {
            eprintln!("[priorite] ionice échoué (pas root)");
        }
    }

    // 3) Gouverneur CPU performance (si root)
    for cpu in 0..64 {
        let path = format!(
            "/sys/devices/system/cpu/cpu{cpu}/cpufreq/scaling_governor"
        );
        if std::path::Path::new(&path).exists() {
            let _ = std::fs::write(&path, "performance");
        } else {
            break;
        }
    }
    eprintln!("[priorite] gouverneur CPU → performance (si root)");
}

#[cfg(not(target_os = "linux"))]
pub fn appliquer_priorite_max() {
    eprintln!("[priorite] non-Linux : pas d'optimisation de priorité");
}
