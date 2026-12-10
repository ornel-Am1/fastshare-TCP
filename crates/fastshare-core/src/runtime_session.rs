//! Runtime Tokio dédié aux sessions (client et serveur).
//!
//! **Pourquoi ?**
//!
//! Le runtime Tauri (utilisé par `tauri::async_runtime`) sert :
//! - la WebView (WebKitGTK)
//! - l'IPC (invoke)
//! - le bridge d'événements (`app.emit`)
//!
//! Si les sessions (transferts, hash, I/O disque) tournent sur ce même
//! runtime, elles **entrent en concurrence** avec la WebView. Résultat :
//! débit qui chute (90 Mo/s en CLI → 25 Mo/s en Tauri), CPU qui sature.
//!
//! **Solution** : un runtime dédié, avec ses propres workers, isolé du
//! runtime Tauri. Les sessions spawnent dessus. La WebView garde son CPU.

use std::sync::OnceLock;
use tokio::runtime::Runtime;

static RUNTIME_SESSIONS: OnceLock<Runtime> = OnceLock::new();

/// Obtient (ou crée) le runtime dédié aux sessions.
pub fn obtenir() -> &'static Runtime {
    RUNTIME_SESSIONS.get_or_init(|| {
        let cpu = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let workers = if cpu < 3 { 2 } else { 4 };

        eprintln!(
            "[runtime_session] démarrage : {cpu} cœurs détectés → {workers} workers session"
        );

        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(workers)
            .thread_name("fastshare-session")
            .enable_all()
            .build()
            .expect("impossible de créer le runtime session")
    })
}

/// Spawn une tâche sur le runtime session.
pub fn spawn<F>(fut: F) -> tokio::task::JoinHandle<F::Output>
where
    F: std::future::Future + Send + 'static,
    F::Output: Send + 'static,
{
    obtenir().spawn(fut)
}

/// Spawn une tâche bloquante sur le runtime session.
pub fn spawn_blocking<F, R>(f: F) -> tokio::task::JoinHandle<R>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    obtenir().spawn_blocking(f)
}
