//! Erreurs typées pour les commandes Tauri.
//!
//! Toutes les commandes retournent `Result<T, AppError>` au lieu de
//! `Result<T, String>`. Cela permet au frontend de réagir par **code**
//! (ex. `PAIRE_INCONNUE`, `NAS_NON_ACCORDE`) plutôt que par message.
//!
//! `AppError` est sérialisé en JSON `{ code, message }`.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct AppError {
    pub code: String,
    pub message: String,
}

impl AppError {
    pub fn nouveau(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    // ─── Codes connus (frontend peut matcher dessus) ───
    pub fn aucun_compte() -> Self {
        Self::nouveau("AUCUN_COMPTE", "Aucun compte chargé")
    }
    pub fn compte_introuvable() -> Self {
        Self::nouveau("COMPTE_INTROUVABLE", "Compte introuvable sur le disque")
    }
    pub fn mdp_invalide() -> Self {
        Self::nouveau("MDP_INVALIDE", "Mot de passe invalide")
    }
    pub fn session_absente() -> Self {
        Self::nouveau("SESSION_ABSENTE", "Aucune session active")
    }
    pub fn session_introuvable() -> Self {
        Self::nouveau("SESSION_INTROUVABLE", "Session introuvable")
    }
    pub fn pair_introuvable(id: &str) -> Self {
        Self::nouveau("PAIR_INTROUVABLE", format!("Pair {id} introuvable — fais un scan d'abord"))
    }
    pub fn pair_inconnu(id: &str) -> Self {
        Self::nouveau("PAIR_INCONNU", format!("Paire inconnue : {id} (refus par défaut)"))
    }
    pub fn deja_connecte() -> Self {
        Self::nouveau("DEJA_CONNECTE", "Une session est déjà ouverte pour ce pair")
    }
    pub fn nas_non_accorde() -> Self {
        Self::nouveau("NAS_NON_ACCORDE", "Le pair ne t'a pas autorisé à voir son NAS")
    }
    pub fn transfert_non_accorde() -> Self {
        Self::nouveau("TRANSFERT_NON_ACCORDE", "Le pair ne t'a pas autorisé à lui envoyer des fichiers")
    }
    pub fn chemin_invalide(msg: impl Into<String>) -> Self {
        Self::nouveau("CHEMIN_INVALIDE", msg)
    }
    pub fn fichier_introuvable(chemin: &str) -> Self {
        Self::nouveau("FICHIER_INTROUVABLE", format!("Fichier introuvable : {chemin}"))
    }
    pub fn transfert_introuvable(nom: &str) -> Self {
        Self::nouveau("TRANSFERT_INTROUVABLE", format!("Transfert '{nom}' introuvable"))
    }
    pub fn timeout(msg: impl Into<String>) -> Self {
        Self::nouveau("TIMEOUT", msg)
    }
    pub fn interne(msg: impl Into<String>) -> Self {
        Self::nouveau("ERREUR_INTERNE", msg)
    }
    pub fn non_implemente(msg: impl Into<String>) -> Self {
        Self::nouveau("NON_IMPLEMENTE", msg)
    }
}

// ─── Conversions pratiques ───

impl From<String> for AppError {
    fn from(s: String) -> Self {
        Self::interne(s)
    }
}

impl From<&str> for AppError {
    fn from(s: &str) -> Self {
        Self::interne(s)
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self::interne(format!("I/O : {e}"))
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

/// Résultat standard des commandes Tauri.
pub type AppResult<T> = Result<T, AppError>;
