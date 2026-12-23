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

/// Crashes on the runtime's threads (the Steam engine runs there), for the
/// window to report: the engine stops answering after one.
static CRASHES: OnceLock<(async_channel::Sender<String>, async_channel::Receiver<String>)> = OnceLock::new();

/// Report panics on runtime threads (after the usual message on stderr).
pub fn watch_crashes() {
    let (tx, _) = CRASHES.get_or_init(|| async_channel::unbounded());
    let tx = tx.clone();
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default(info);
        if std::thread::current().name().is_some_and(|n| n.starts_with("rusted-rt")) {
            let what = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_else(|| "unknown error".into());
            let at = info.location().map(|l| format!(" ({}:{})", l.file(), l.line())).unwrap_or_default();
            let _ = tx.try_send(format!("{what}{at}"));
        }
    }));
}

/// The next crash on a runtime thread.
pub async fn next_crash() -> Option<String> {
    CRASHES.get()?.1.recv().await.ok()
}
