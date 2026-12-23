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

/// Unpack a picture. Done on the runtime's threads: on the main thread it
/// would hold up drawing, which shows as stutter while scrolling. With
/// `cover`, one larger than needed to cover that size is made smaller.
fn decode(bytes: Vec<u8>, cover: Option<(u32, u32)>) -> Option<gdk::Texture> {
    if let Some((w, h)) = cover {
        // The size alone first: most are small enough as they are.
        let size = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok());
        let scale = size.map_or(1.0, |(iw, ih)| (w as f64 / iw as f64).max(h as f64 / ih as f64));
        if let (Some((iw, ih)), true) = (size, scale < 1.0) {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let (w, h) = ((iw as f64 * scale).round() as u32, (ih as f64 * scale).round() as u32);
                let px = image::imageops::thumbnail(&img.into_rgba8(), w, h);
                return Some(gdk::MemoryTexture::new(w as i32, h as i32, gdk::MemoryFormat::R8g8b8a8, &glib::Bytes::from_owned(px.into_raw()), w as usize * 4).upcast());
            }
        }
    }
    gdk::Texture::from_bytes(&glib::Bytes::from_owned(bytes)).ok()
}

async fn fetch_decoded(url: String, cover: Option<(u32, u32)>) -> Option<gdk::Texture> {
    // A few at a time: a fast scroll asks for hundreds.
    static DECODERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
    let bytes = fetch(url).await?;
    let _permit = DECODERS.acquire().await.ok()?;
    tokio::task::spawn_blocking(move || decode(bytes, cover)).await.ok()?
}

/// Unpacked pictures kept in memory, up to this many bytes.
const MEMORY_BYTES: usize = 384 * 1024 * 1024;

#[derive(Default)]
struct Memory {
    /// The picture (none: there isn't one), and when it was last used.
    map: HashMap<String, (Option<gdk::Texture>, u64)>,
    bytes: usize,
    clock: u64,
}

impl Memory {
    fn size(t: &Option<gdk::Texture>) -> usize {
        t.as_ref().map_or(0, |t| t.width() as usize * t.height() as usize * 4)
    }

    fn get(&mut self, key: &str) -> Option<Option<gdk::Texture>> {
        self.clock += 1;
        let e = self.map.get_mut(key)?;
        e.1 = self.clock;
        Some(e.0.clone())
    }

    fn insert(&mut self, key: String, tex: Option<gdk::Texture>, limit: usize) {
        self.clock += 1;
        self.bytes += Self::size(&tex);
        if let Some((old, _)) = self.map.insert(key, (tex, self.clock)) {
            self.bytes -= Self::size(&old);
        }
        if self.bytes <= limit {
            return;
        }
        // Forget those unused longest, down to three quarters.
        let mut old: Vec<(u64, String)> = self.map.iter().filter(|(_, v)| v.0.is_some()).map(|(k, v)| (v.1, k.clone())).collect();
        old.sort_unstable();
        for (_, k) in old {
            if self.bytes <= limit / 4 * 3 {
                break;
            }
            if let Some((t, _)) = self.map.remove(&k) {
                self.bytes -= Self::size(&t);
            }
        }
    }
}

thread_local! {
    static MEMORY: RefCell<Memory> = RefCell::default();
    static WAITING: RefCell<HashMap<String, Vec<Box<dyn FnOnce(Option<gdk::Texture>)>>>> = RefCell::new(HashMap::new());
}

/// Get a picture; `done` runs on the main thread (at once when cached).
pub fn load(url: &str, done: impl FnOnce(Option<gdk::Texture>) + 'static) {
    load_cover(url, None, done);
}

fn load_cover(url: &str, cover: Option<(u32, u32)>, done: impl FnOnce(Option<gdk::Texture>) + 'static) {
    if !allowed(url) {
        done(None);
        return;
    }
    let key = cover.map_or_else(|| url.to_string(), |(w, h)| format!("{url} {w}x{h}"));
    if let Some(hit) = MEMORY.with(|m| m.borrow_mut().get(&key)) {
        done(hit);
        return;
    }
    let first = WAITING.with(|w| {
        let mut w = w.borrow_mut();
        let list = w.entry(key.clone()).or_default();
        list.push(Box::new(done));
        list.len() == 1
    });
    if !first {
        return;
    }
    rt::spawn(fetch_decoded(url.to_string(), cover), move |tex| {
        MEMORY.with(|m| m.borrow_mut().insert(key.clone(), tex.clone(), MEMORY_BYTES));
        let waiters = WAITING.with(|w| w.borrow_mut().remove(&key)).unwrap_or_default();
        for f in waiters {
            f(tex.clone());
        }
    });
}

/// The first of `urls` that exists.
fn load_first_cover(urls: Vec<String>, cover: Option<(u32, u32)>, done: impl FnOnce(Option<gdk::Texture>) + 'static) {
    let mut urls = urls.into_iter();
    let Some(url) = urls.next() else {
        done(None);
        return;
    };
    let rest: Vec<String> = urls.collect();
    load_cover(&url, cover, move |t| match t {
        Some(t) => done(Some(t)),
        None => load_first_cover(rest, cover, done),
    });
}

/// Show a picture in `picture` (it remembers which one it wants, so a
/// recycled list row never gets a late, wrong one).
pub fn set_picture(picture: &gtk::Picture, urls: Vec<String>) {
    set_picture_cover(picture, urls, None, |_| {});
}

/// [`set_picture`] for one shown at most `cover` large (in pixels); `shown`
/// hears whether there was a picture. One that had to load fades in.
pub fn set_picture_cover(picture: &gtk::Picture, urls: Vec<String>, cover: Option<(u32, u32)>, shown: impl FnOnce(bool) + 'static) {
    let want = urls.first().cloned().unwrap_or_default();
    picture.set_widget_name(&want);
    picture.set_paintable(None::<&gdk::Paintable>);
    picture.remove_css_class("fade-in");
    let weak = picture.downgrade();
    let at_once = std::rc::Rc::new(std::cell::Cell::new(true));
    let now = at_once.clone();
    load_first_cover(urls, cover, move |t| {
        if let Some(p) = weak.upgrade().filter(|p| p.widget_name() == want) {
            if !now.get() {
                p.add_css_class("fade-in");
            }
            p.set_paintable(t.as_ref());
            shown(t.is_some());
        }
    });
    at_once.set(false);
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
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(w, h, image::Rgba([200, 10, 10, 255])).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn large_pictures_shrink_to_cover() {
        let size = |w, h, cover| decode(png(w, h), cover).map(|t| (t.width(), t.height()));
        assert_eq!(size(600, 900, Some((300, 450))), Some((300, 450)));
        // A wide one still covers the height; a small one stays as it is.
        assert_eq!(size(920, 430, Some((100, 215))), Some((460, 215)));
        assert_eq!(size(100, 150, Some((300, 450))), Some((100, 150)));
        assert_eq!(size(600, 900, None), Some((600, 900)));
        assert!(decode(b"not a picture".to_vec(), Some((10, 10))).is_none());
    }

    #[test]
    fn memory_forgets_the_least_used() {
        let tex = decode(png(10, 10), None);
        let mut m = Memory::default();
        for k in ["a", "b", "c", "d"] {
            m.insert(k.into(), tex.clone(), 1600);
        }
        assert!(m.get("a").is_some());
        m.insert("e".into(), tex, 1600);
        assert!(m.get("a").is_some() && m.get("e").is_some());
        assert!(m.get("b").is_none() && m.get("c").is_none());
        assert_eq!(m.bytes, 1200);
    }

    /// `cargo test -p rusted --release decode_cost -- --ignored --nocapture`:
    /// what a library picture costs, on this PC's saved ones.
    #[test]
    #[ignore]
    fn decode_cost() {
        let files: Vec<Vec<u8>> = std::fs::read_dir(cache_dir()).unwrap().flatten().filter_map(|f| std::fs::read(f.path()).ok()).filter(|b| image::load_from_memory(b).is_ok_and(|i| i.height() > i.width())).take(100).collect();
        for cover in [None, Some((300, 450))] {
            let start = std::time::Instant::now();
            let bytes: usize = files.iter().map(|b| Memory::size(&decode(b.clone(), cover))).sum();
            println!("{} pictures, {cover:?}: {:.1} ms and {} KB each", files.len(), start.elapsed().as_secs_f64() * 1000.0 / files.len() as f64, bytes / files.len() / 1024);
        }
    }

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
