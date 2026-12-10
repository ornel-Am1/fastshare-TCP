//! Runtime tokio dédié aux transferts de fichiers.
//!
//! Isolé du runtime Tauri principal (qui sert la WebView, l'IPC et les events).
//! Permet au transfert de ne pas être affamé par le rendu UI continu de WebKit.
//!
//! Nombre de workers adaptatif :
//!   - 1-2 cœurs : 2 workers (évite le thrashing)
//!   - 3+ cœurs  : 4 workers (masque les I/O waits)

use std::sync::OnceLock;
use tokio::runtime::Runtime;

static RUNTIME: OnceLock<Runtime> = OnceLock::new();

/// Obtient (ou crée) le runtime dédié aux transferts.
pub fn obtenir() -> &'static Runtime {
    RUNTIME.get_or_init(|| {
        let cpu = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);

        let workers = if cpu < 3 { 2 } else { 4 };

        eprintln!(
            "[runtime_transfert] démarrage : {cpu} cœurs détectés → {workers} workers transfert"
        );

        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(workers)
            .thread_name("fastshare-xfer")
            .enable_all()
            .build()
            .expect("impossible de créer le runtime transfert")
    })
}

/// Lance une tâche sur le runtime transfert (comme `tokio::spawn`).
#[allow(dead_code)]
pub fn spawn<F>(fut: F) -> tokio::task::JoinHandle<F::Output>
where
    F: std::future::Future + Send + 'static,
    F::Output: Send + 'static,
{
    obtenir().spawn(fut)
}

/// Lance une tâche bloquante sur le runtime transfert.
#[allow(dead_code)]
pub fn spawn_blocking<F, R>(f: F) -> tokio::task::JoinHandle<R>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    obtenir().spawn_blocking(f)
}
