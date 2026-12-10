//! Toggles de partage.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Offres {
    pub nas: bool,
    pub transfert: bool,
}

impl Offres {
    pub fn resume(&self) -> &'static str {
        match (self.nas, self.transfert) {
            (false, false) => "rien",
            (true, false) => "NAS",
            (false, true) => "Transfert",
            (true, true) => "NAS + Transfert",
        }
    }
}
