//! One Rusted at a time on Windows. Elsewhere GTK sees to that over D-Bus,
//! which Windows doesn't have; two would share their files, and Steam would
//! sign one of them out. The first listens on a named pipe, and the ones
//! started after it (by game shortcuts) leave it their arguments and end.

use std::io::Write;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

/// More than any arguments Rusted takes.
const MAX: u64 = 4096;

#[link(name = "user32")]
unsafe extern "system" {
    fn AllowSetForegroundWindow(process: u32) -> i32;
}

/// This user's pipe: others signed in to the PC have their own Rusted.
fn name() -> String {
    let who: String = ["USERDOMAIN", "USERNAME"].iter().filter_map(|v| std::env::var(v).ok()).collect::<Vec<_>>().join("-");
    let who: String = who.chars().map(|c| if c == '\\' || c == '/' { '_' } else { c }).collect();
    format!(r"\\.\pipe\{}-{who}", crate::APP_ID)
}

/// Give `args` to the Rusted that's open. False when there is none.
fn hand_over(name: &str, args: &[String]) -> bool {
    for _ in 0..20 {
        match std::fs::OpenOptions::new().write(true).open(name) {
            Ok(mut pipe) => {
                // Windows only lets the program the user just started come to
                // the front: pass that on, whichever process it is (-1).
                // SAFETY: takes a number, touches no memory.
                unsafe { AllowSetForegroundWindow(u32::MAX) };
                return serde_json::to_vec(args).is_ok_and(|b| pipe.write_all(&b).is_ok());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return false,
            // Busy with another one.
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    false
}

fn listen(name: &str, first: bool) -> std::io::Result<NamedPipeServer> {
    ServerOptions::new().access_outbound(false).first_pipe_instance(first).reject_remote_clients(true).create(name)
}

async fn serve(name: String, mut pipe: NamedPipeServer, tx: async_channel::Sender<Vec<String>>) {
    loop {
        if pipe.connect().await.is_ok() {
            let mut buf = Vec::new();
            // The end of the message is an error here: the other side is gone.
            let _ = tokio::time::timeout(Duration::from_secs(2), (&mut pipe).take(MAX).read_to_end(&mut buf)).await;
            if let Ok(args) = serde_json::from_slice(&buf) {
                let _ = tx.send(args).await;
            }
        }
        // The next one before this one goes, so the name is never free.
        match listen(&name, false) {
            Ok(next) => pipe = next,
            Err(e) => {
                tracing::warn!("can't hear other starts any more: {e}");
                return;
            }
        }
    }
}

/// `None`: another Rusted is open and has the arguments now. Otherwise what
/// the ones started later ask for. Needs the runtime.
pub fn only_one(args: &[String]) -> Option<async_channel::Receiver<Vec<String>>> {
    only_one_named(name(), args)
}

fn only_one_named(name: String, args: &[String]) -> Option<async_channel::Receiver<Vec<String>>> {
    let (tx, rx) = async_channel::unbounded();
    let rt = crate::rt::handle();
    let _in = rt.enter();
    // A second try, for when the other one just closed or just started.
    for _ in 0..2 {
        if hand_over(&name, args) {
            return None;
        }
        match listen(&name, true) {
            Ok(pipe) => {
                rt.spawn(serve(name, pipe, tx));
                return Some(rx);
            }
            Err(e) => tracing::warn!("can't listen for other starts: {e}"),
        }
    }
    Some(rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_starts_reach_the_first() {
        crate::rt::init();
        let name = format!(r"\\.\pipe\rusted-test-{}", std::process::id());
        let first = only_one_named(name.clone(), &[]).expect("the first one stays");
        for game in ["480", "220", "440"] {
            let args = vec!["--play".to_string(), game.to_string()];
            assert!(only_one_named(name.clone(), &args).is_none());
            assert_eq!(first.recv_blocking().unwrap(), args);
        }
    }
}
