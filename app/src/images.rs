//! Pictures from Steam's CDNs: memory cache, disk cache, then the network.
//! Only https addresses on Steam's own hosts are fetched, at most 15 MB each.

use crate::rt;
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

const MAX_BYTES: usize = 15 * 1024 * 1024;
const ALLOWED_HOSTS: &[&str] = &[
    "steamstatic.com",
    "steampowered.com",
    "steamcommunity.com",
    "steamusercontent.com",
    "akamaihd.net",
    "steamcdn-a.akamaihd.net",
];

/// Is this an address we'll fetch? https, on one of Steam's hosts.
pub fn allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
    if host.contains('@') || host.contains(':') {
        return false;
    }
    ALLOWED_HOSTS.iter().any(|h| host == *h || host.ends_with(&format!(".{h}")))
}

fn http() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::custom(|a| if a.previous().len() < 4 && allowed(a.url().as_str()) { a.follow() } else { a.stop() }))
            .build()
            .expect("http client")
    })
}

fn limiter() -> &'static tokio::sync::Semaphore {
    static S: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
    S.get_or_init(|| tokio::sync::Semaphore::new(8))
}

fn cache_dir() -> PathBuf {
    directories::ProjectDirs::from("io.github", "scenegore", "Rusted").map(|d| d.cache_dir().join("images")).unwrap_or_else(|| std::env::temp_dir().join("rusted-images"))
}

fn cache_file(url: &str) -> PathBuf {
    // FNV-1a: stable across runs (unlike std's hasher), fine for file names.
    let mut h: u64 = 0xcbf29ce484222325;
    for b in url.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    cache_dir().join(format!("{h:016x}"))
}

/// Fetch the bytes: disk cache first. `None` when missing (404) or refused.
async fn fetch(url: String) -> Option<Vec<u8>> {
    let file = cache_file(&url);
    if let Ok(b) = tokio::fs::read(&file).await {
        return (!b.is_empty()).then_some(b);
    }
    let missing = file.with_extension("404");
    if missing.exists() {
        return None;
    }
    let _permit = limiter().acquire().await.ok()?;
    let resp = http().get(&url).send().await.ok()?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        let _ = tokio::fs::create_dir_all(cache_dir()).await;
        let _ = tokio::fs::write(&missing, b"").await;
        return None;
    }
    if !resp.status().is_success() || resp.content_length().is_some_and(|l| l as usize > MAX_BYTES) {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let _ = tokio::fs::create_dir_all(cache_dir()).await;
    let tmp = file.with_extension("part");
    if tokio::fs::write(&tmp, &bytes).await.is_ok() {
        let _ = tokio::fs::rename(&tmp, &file).await;
    }
    Some(bytes.to_vec())
}

thread_local! {
    static MEMORY: RefCell<HashMap<String, Option<gdk::Texture>>> = RefCell::new(HashMap::new());
    static WAITING: RefCell<HashMap<String, Vec<Box<dyn FnOnce(Option<gdk::Texture>)>>>> = RefCell::new(HashMap::new());
}

/// Get a picture; `done` runs on the main thread (at once when cached).
pub fn load(url: &str, done: impl FnOnce(Option<gdk::Texture>) + 'static) {
    if !allowed(url) {
        done(None);
        return;
    }
    if let Some(hit) = MEMORY.with(|m| m.borrow().get(url).cloned()) {
        done(hit);
        return;
    }
    let first = WAITING.with(|w| {
        let mut w = w.borrow_mut();
        let list = w.entry(url.to_string()).or_default();
        list.push(Box::new(done));
        list.len() == 1
    });
    if !first {
        return;
    }
    let key = url.to_string();
    rt::spawn(fetch(url.to_string()), move |bytes| {
        let tex = bytes.and_then(|b| gdk::Texture::from_bytes(&glib::Bytes::from_owned(b)).ok());
        MEMORY.with(|m| {
            let mut m = m.borrow_mut();
            // Keep memory bounded: forget everything past a few thousand pictures.
            if m.len() > 3000 {
                m.clear();
            }
            m.insert(key.clone(), tex.clone());
        });
        let waiters = WAITING.with(|w| w.borrow_mut().remove(&key)).unwrap_or_default();
        for f in waiters {
            f(tex.clone());
        }
    });
}

/// The first of `urls` that exists.
pub fn load_first(urls: Vec<String>, done: impl FnOnce(Option<gdk::Texture>) + 'static) {
    let mut urls = urls.into_iter();
    let Some(url) = urls.next() else {
        done(None);
        return;
    };
    let rest: Vec<String> = urls.collect();
    load(&url, move |t| match t {
        Some(t) => done(Some(t)),
        None => load_first(rest, done),
    });
}

/// Show a picture in `picture` (it remembers which one it wants, so a
/// recycled list row never gets a late, wrong one).
pub fn set_picture(picture: &gtk::Picture, urls: Vec<String>) {
    let want = urls.first().cloned().unwrap_or_default();
    picture.set_widget_name(&want);
    picture.set_paintable(None::<&gdk::Paintable>);
    let weak = picture.downgrade();
    load_first(urls, move |t| {
        if let Some(p) = weak.upgrade().filter(|p| p.widget_name() == want) {
            p.set_paintable(t.as_ref());
        }
    });
}

/// An avatar's picture into an `adw::Avatar`.
pub fn set_avatar(avatar: &adw::Avatar, url: String) {
    let weak = avatar.downgrade();
    avatar.set_widget_name(&url);
    load(&url.clone(), move |t| {
        if let Some(a) = weak.upgrade().filter(|a| a.widget_name() == url) {
            a.set_custom_image(t.as_ref());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn only_steam_hosts_over_https() {
        assert!(allowed("https://cdn.akamai.steamstatic.com/steam/apps/570/header.jpg"));
        assert!(allowed("https://avatars.steamstatic.com/x_medium.jpg"));
        assert!(!allowed("http://cdn.akamai.steamstatic.com/a.jpg"));
        assert!(!allowed("https://steamstatic.com.evil.example/a.jpg"));
        assert!(!allowed("https://evil.example/?u=steamstatic.com"));
        assert!(!allowed("https://user@evil.example/steamstatic.com"));
        assert!(!allowed("file:///etc/passwd"));
    }
}
