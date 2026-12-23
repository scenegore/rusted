//! Downloads GE-Proton (GloriousEggroll's Proton build, the one most Linux
//! launchers use) from its GitHub releases. The archive is checked against
//! the SHA-512 sum published with the release before anything is unpacked,
//! and it's unpacked where both Steam and Rusted look for Proton builds:
//! `<Steam>/compatibilitytools.d/<version>`.

use sha2::{Digest, Sha512};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const RELEASES: &str = "https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases";
/// Every file we fetch must come from this project's own release downloads.
const DOWNLOADS: &str = "https://github.com/GloriousEggroll/proton-ge-custom/releases/download/";

static RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone)]
pub enum Progress {
    Status(String),
    Bytes { done: u64, total: u64 },
}

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
}

/// Where Proton builds go: Steam's folder (Steam sees them too), else ours.
pub fn target_dir() -> PathBuf {
    local::find_steam_root()
        .or_else(local::default_steam_root)
        .filter(|r| r.is_dir())
        .map(|r| r.join("compatibilitytools.d"))
        .unwrap_or_else(client::compat::runners_dir)
}

/// A release name that's safe as a folder name: "GE-Proton11-19".
fn valid_tag(tag: &str) -> bool {
    tag.starts_with("GE-Proton") && tag.len() < 64 && tag.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
}

/// The hex SHA-512 in a `sha512sum` file ("<hex>  <file name>").
fn parse_sum(text: &str) -> Option<String> {
    let hex = text.split_whitespace().next()?.to_ascii_lowercase();
    (hex.len() == 128 && hex.chars().all(|c| c.is_ascii_hexdigit())).then_some(hex)
}

pub fn running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

/// Download, check and unpack a GE-Proton release (`None`: the latest).
/// Returns its name.
pub async fn install(tag: Option<String>, progress: async_channel::Sender<Progress>) -> Result<String, String> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("A GE-Proton download is already running".into());
    }
    let result = run(tag, &progress).await;
    RUNNING.store(false, Ordering::SeqCst);
    result
}

async fn run(tag: Option<String>, progress: &async_channel::Sender<Progress>) -> Result<String, String> {
    let status = |s: &str| {
        let _ = progress.try_send(Progress::Status(s.into()));
    };
    let url = match &tag {
        Some(t) if !valid_tag(t) => return Err(format!("Unexpected release name {t:?}")),
        Some(t) => format!("{RELEASES}/tags/{t}"),
        None => format!("{RELEASES}/latest"),
    };
    status("Looking for the release…");
    let http = reqwest::Client::builder()
        .user_agent(concat!("Rusted/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .build()
        .map_err(|e| e.to_string())?;
    let release: Release = http
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Couldn't reach GitHub: {e}"))?
        .json()
        .await
        .map_err(|e| format!("GitHub sent an unexpected answer: {e}"))?;
    let tag = release.tag_name;
    if !valid_tag(&tag) {
        return Err(format!("Unexpected release name {tag:?}"));
    }
    let dir = target_dir();
    if dir.join(&tag).join("proton").is_file() {
        return Ok(tag);
    }
    let find = |name: &str| release.assets.iter().find(|a| a.name == name && a.browser_download_url.starts_with(DOWNLOADS));
    let (archive, sum) = [format!("{tag}-x86_64"), tag.clone()]
        .iter()
        .find_map(|base| Some((find(&format!("{base}.tar.gz"))?, find(&format!("{base}.sha512sum"))?)))
        .ok_or("The release has no Linux x86-64 download with a checksum")?;

    let want = http
        .get(&sum.browser_download_url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Couldn't download the checksum: {e}"))?
        .text()
        .await
        .ok()
        .and_then(|t| parse_sum(&t))
        .ok_or("The release's checksum file is unreadable")?;

    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    let part = dir.join(format!(".rusted-{tag}.tar.gz.part"));
    status(&format!("Downloading {tag}…"));
    // A dropped connection carries on where it stopped, a few times; after
    // that the part stays for the next try (another click) to carry on from.
    let mut tries = 0;
    let got = loop {
        match download(&http, &archive.browser_download_url, archive.size, &part, progress).await {
            Ok(hex) => break hex,
            Err(e) if tries < 5 => {
                tries += 1;
                tracing::info!("GE-Proton download: {e}, retrying ({tries}/5)");
                status(&format!("Connection dropped, carrying on ({tries}/5)…"));
                tokio::time::sleep(std::time::Duration::from_secs(2 * tries)).await;
            }
            Err(e) => return Err(e),
        }
    };
    if got != want {
        let _ = std::fs::remove_file(&part);
        return Err("The download doesn't match the release's checksum, so it was thrown away".into());
    }
    status("Unpacking…");
    let (tag2, dir2, part2) = (tag.clone(), dir.clone(), part.clone());
    tokio::task::spawn_blocking(move || unpack(&part2, &dir2, &tag2)).await.map_err(|e| e.to_string())??;
    // Kept until now: a failed unpack doesn't cost the download.
    let _ = std::fs::remove_file(&part);
    client::compat::rescan();
    Ok(tag)
}

/// Stream `url` into `to`, returning the file's SHA-512 (hex).
async fn download(http: &reqwest::Client, url: &str, size: u64, to: &Path, progress: &async_channel::Sender<Progress>) -> Result<String, String> {
    use std::io::{Read, Write};
    // A download cut short before carries on: hash what's there, fetch the rest.
    let mut hash = Sha512::new();
    let mut have = 0u64;
    if let Ok(mut f) = std::fs::File::open(to) {
        let mut buf = vec![0u8; 1 << 20];
        loop {
            match f.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    hash.update(&buf[..n]);
                    have += n as u64;
                }
                Err(_) => {
                    (hash, have) = (Sha512::new(), 0);
                    break;
                }
            }
        }
    }
    if have >= size {
        (hash, have) = (Sha512::new(), 0);
    }
    let mut req = http.get(url);
    if have > 0 {
        req = req.header(reqwest::header::RANGE, format!("bytes={have}-"));
    }
    let mut resp = req.send().await.and_then(|r| r.error_for_status()).map_err(|e| format!("Download failed: {e}"))?;
    // The server may ignore the range and send it all: start over then.
    if have > 0 && resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        (hash, have) = (Sha512::new(), 0);
    }
    let total = have + resp.content_length().unwrap_or(size - have);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(have > 0)
        .truncate(have == 0)
        .open(to)
        .map_err(|e| format!("Couldn't write {}: {e}", to.display()))?;
    let mut file = std::io::BufWriter::new(file);
    let (mut done, mut shown) = (have, have);
    while let Some(chunk) = resp.chunk().await.map_err(|e| format!("Download failed: {e}"))? {
        hash.update(&chunk);
        file.write_all(&chunk).map_err(|e| format!("Couldn't write the download: {e}"))?;
        done += chunk.len() as u64;
        if done - shown > 1 << 20 || done == total {
            shown = done;
            let _ = progress.try_send(Progress::Bytes { done, total });
        }
    }
    file.flush().map_err(|e| format!("Couldn't write the download: {e}"))?;
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Unpack into a scratch folder next to the target, then move the build in
/// place, so a failed unpack never leaves a half Proton where Steam looks.
fn unpack(archive: &Path, dir: &Path, tag: &str) -> Result<(), String> {
    let scratch = dir.join(format!(".rusted-unpack-{tag}"));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
    let result = (|| {
        let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(std::io::BufReader::new(file)));
        tar.set_preserve_permissions(true);
        tar.set_overwrite(false);
        // `unpack` refuses entries that would land outside `scratch`.
        tar.unpack(&scratch).map_err(|e| format!("Couldn't unpack: {e}"))?;
        // The build's folder: the one with the `proton` script in it
        // (normally named like the release, but don't count on it).
        let built = std::fs::read_dir(&scratch)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.join("proton").is_file())
            .ok_or_else(|| {
                let names: Vec<String> = std::fs::read_dir(&scratch).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                format!("The download doesn't contain a Proton build (found: {})", names.join(", "))
            })?;
        std::fs::rename(&built, dir.join(tag)).map_err(|e| format!("Couldn't move it into place: {e}"))
    })();
    let _ = std::fs::remove_dir_all(&scratch);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_names_are_plain_folder_names() {
        assert!(valid_tag("GE-Proton11-19") && valid_tag("GE-Proton9-27"));
        assert!(!valid_tag("GE-Proton/../../x") && !valid_tag("Proton-9") && !valid_tag("GE-Proton 9"));
    }

    #[test]
    fn reads_sha512sum_files() {
        let hex = "a".repeat(128);
        assert_eq!(parse_sum(&format!("{hex}  GE-Proton11-19-x86_64.tar.gz\n")), Some(hex));
        assert_eq!(parse_sum("nothing here"), None);
    }
}

#[cfg(test)]
mod live {
    /// Really downloads and installs GE-Proton (like the Settings button):
    /// `cargo test -p rusted ge_proton_live -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn ge_proton_live() {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let (tx, rx) = async_channel::unbounded();
        let tag = rt.block_on(async {
            let printer = tokio::spawn(async move {
                let mut last = 0;
                while let Ok(p) = rx.recv().await {
                    match p {
                        super::Progress::Status(s) => println!("{s}"),
                        super::Progress::Bytes { done, total } if done * 10 / total.max(1) != last => {
                            last = done * 10 / total.max(1);
                            println!("{} / {} MB", done >> 20, total >> 20);
                        }
                        _ => {}
                    }
                }
            });
            let r = super::install(None, tx).await;
            let _ = printer.await;
            r
        });
        let tag = tag.expect("install");
        assert!(super::target_dir().join(&tag).join("proton").is_file());
        println!("installed {tag} in {}", super::target_dir().display());
    }
}
