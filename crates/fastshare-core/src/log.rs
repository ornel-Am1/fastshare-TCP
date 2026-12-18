//! Logging conditionnel pour le core.
//!
//! Activer : `FASTSHARE_DEBUG=1 cargo run`

use std::sync::atomic::{AtomicBool, Ordering};

static DEBUG_ACTIF: AtomicBool = AtomicBool::new(false);

pub fn activer_debug(actif: bool) {
    DEBUG_ACTIF.store(actif, Ordering::Relaxed);
}

pub fn debug_actif() -> bool {
    DEBUG_ACTIF.load(Ordering::Relaxed)
}

#[macro_export]
macro_rules! debug {
    ($($arg:tt)*) => {
        if $crate::log::debug_actif() {
            eprintln!($($arg)*);
        }
    };
}
