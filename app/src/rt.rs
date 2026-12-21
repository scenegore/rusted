//! The tokio runtime the Steam backend runs on, and a bridge that runs a
//! future there and hands its result back to the GTK main thread.

use std::future::Future;
use std::sync::OnceLock;

static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

pub fn init() {
    RT.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(4).enable_all().thread_name("rusted-rt").build().expect("tokio runtime"));
}

pub fn handle() -> tokio::runtime::Handle {
    RT.get().expect("runtime started").handle().clone()
}

/// Run `fut` on the runtime; `done` gets its output on the main thread.
pub fn spawn<T, F>(fut: F, done: impl FnOnce(T) + 'static)
where
    T: Send + 'static,
    F: Future<Output = T> + Send + 'static,
{
    let (tx, rx) = async_channel::bounded(1);
    handle().spawn(async move {
        let _ = tx.send(fut.await).await;
    });
    gtk::glib::spawn_future_local(async move {
        if let Ok(v) = rx.recv().await {
            done(v);
        }
    });
}

/// Run blocking work on the runtime's blocking pool.
pub fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(T) + 'static) {
    spawn(async move { tokio::task::spawn_blocking(f).await.expect("blocking task") }, done)
}
