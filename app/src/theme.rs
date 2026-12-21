//! Themes. "Adwaita" is libadwaita's own look (following the system's light
//! or dark style and accent). Other themes are CSS files that set
//! libadwaita's CSS variables (`--window-bg-color`, `--accent-bg-color`…) and
//! may style Rusted's own classes (`.capsule`, `.game-hero`, `.chat-bubble`…).
//!
//! User themes live in `<config>/themes/<id>.css` and start with a header:
//!
//! ```css
//! /* @name My Theme
//!    @scheme dark */
//! :root { --window-bg-color: #101418; }
//! ```

use crate::settings::{ColorScheme, Settings};
use std::cell::RefCell;
use std::path::PathBuf;

/// Always loaded: Rusted's own widgets, on top of any theme.
const BASE_CSS: &str = r#"
.capsule { border-radius: 8px; }
.capsule-card { border-radius: 8px; background: alpha(currentColor, 0.06); }
.capsule-fallback { font-weight: bold; padding: 12px; }
.capsule-badge { margin: 6px; padding: 2px 8px; border-radius: 999px; font-size: 0.8em; font-weight: bold;
  background: var(--accent-bg-color); color: var(--accent-fg-color); }
.game-hero { min-height: 260px; }
.game-hero-shade { background: linear-gradient(to top, alpha(black, 0.75), alpha(black, 0.0) 70%); }
.game-hero-title { color: white; font-size: 2em; font-weight: 800; text-shadow: 0 1px 4px alpha(black, 0.6); }
.chat-bubble { padding: 6px 12px; border-radius: 14px; background: alpha(currentColor, 0.08); }
.chat-bubble.mine { background: var(--accent-bg-color); color: var(--accent-fg-color); }
.persona-ingame { color: #8bc34a; }
.persona-online { color: #57b8ff; }
.persona-offline { opacity: 0.6; }
.store-price { font-weight: bold; }
.store-discount { padding: 2px 6px; border-radius: 4px; background: #4c6b22; color: #d2efa9; font-weight: bold; }
.store-original { text-decoration: line-through; opacity: 0.6; }
.item-tile { border-radius: 6px; background: alpha(currentColor, 0.06); padding: 6px; }
"#;

const MIDNIGHT: &str = r#"/* @name Midnight
   @scheme dark */
:root {
  --window-bg-color: #171d25; --window-fg-color: #dcdedf;
  --view-bg-color: #1b2838; --view-fg-color: #dcdedf;
  --headerbar-bg-color: #171a21; --headerbar-fg-color: #dcdedf; --headerbar-backdrop-color: #171a21;
  --sidebar-bg-color: #12161c; --sidebar-fg-color: #c7d5e0;
  --card-bg-color: rgba(42, 71, 94, 0.45); --card-fg-color: #dcdedf;
  --dialog-bg-color: #1b2838; --popover-bg-color: #212c3a;
  --accent-bg-color: #1a9fff; --accent-fg-color: #ffffff; --accent-color: #66c0f4;
}
.capsule-badge { background: #5c7e10; color: #d2e885; }
"#;

const NORD: &str = r#"/* @name Nord
   @scheme dark */
:root {
  --window-bg-color: #2e3440; --window-fg-color: #eceff4;
  --view-bg-color: #3b4252; --view-fg-color: #eceff4;
  --headerbar-bg-color: #2e3440; --headerbar-fg-color: #eceff4; --headerbar-backdrop-color: #2e3440;
  --sidebar-bg-color: #272c36; --sidebar-fg-color: #e5e9f0;
  --card-bg-color: rgba(76, 86, 106, 0.45); --card-fg-color: #eceff4;
  --dialog-bg-color: #3b4252; --popover-bg-color: #3b4252;
  --accent-bg-color: #5e81ac; --accent-fg-color: #eceff4; --accent-color: #88c0d0;
  --destructive-bg-color: #bf616a; --success-bg-color: #a3be8c; --warning-bg-color: #ebcb8b;
}
"#;

const PAPER: &str = r#"/* @name Paper
   @scheme light */
:root {
  --window-bg-color: #f6f5f0; --window-fg-color: #2b2a27;
  --view-bg-color: #fffefa; --view-fg-color: #2b2a27;
  --headerbar-bg-color: #ecebe4; --headerbar-fg-color: #2b2a27; --headerbar-backdrop-color: #f6f5f0;
  --sidebar-bg-color: #ecebe4; --sidebar-fg-color: #2b2a27;
  --card-bg-color: #fffefa; --dialog-bg-color: #fffefa; --popover-bg-color: #fffefa;
  --accent-bg-color: #b5542a; --accent-fg-color: #ffffff; --accent-color: #9a4220;
}
"#;

/// Written next to user themes as a starting point.
const EXAMPLE: &str = r#"/* @name Example (copy me)
   @scheme dark

   Copy this file to <name>.css in this folder, change the colors, then pick
   it in Settings > Appearance. Every libadwaita variable works here:
   https://gnome.pages.gitlab.gnome.org/libadwaita/doc/main/css-variables.html
   Rusted's own classes: .capsule .capsule-card .capsule-badge .game-hero
   .game-hero-title .chat-bubble .chat-bubble.mine .store-price .item-tile */
:root {
  --window-bg-color: #1e1e2e;
  --view-bg-color: #181825;
  --headerbar-bg-color: #11111b;
  --accent-bg-color: #cba6f7;
  --accent-fg-color: #11111b;
  --accent-color: #cba6f7;
}
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Any,
    Light,
    Dark,
}

#[derive(Debug, Clone)]
pub struct ThemeInfo {
    pub id: String,
    pub name: String,
    pub scheme: Scheme,
    /// `None` for built-in themes.
    pub path: Option<PathBuf>,
}

pub fn themes_dir() -> PathBuf {
    client::store::config_dir().join("themes")
}

fn builtin_css(id: &str) -> Option<&'static str> {
    match id {
        "adwaita" => Some(""),
        "midnight" => Some(MIDNIGHT),
        "nord" => Some(NORD),
        "paper" => Some(PAPER),
        _ => None,
    }
}

/// `@name` and `@scheme` from a theme's header comment.
fn header(css: &str) -> (Option<String>, Scheme) {
    let head = css.split("*/").next().unwrap_or("");
    let tag = |t: &str| head.lines().find_map(|l| l.split_once(t).map(|(_, v)| v.trim().trim_end_matches("*/").trim().to_string()));
    let scheme = match tag("@scheme").as_deref() {
        Some("dark") => Scheme::Dark,
        Some("light") => Scheme::Light,
        _ => Scheme::Any,
    };
    (tag("@name").filter(|n| !n.is_empty()), scheme)
}

/// Every theme: built-in first, then the user's files (by name).
pub fn all() -> Vec<ThemeInfo> {
    let mut out = vec![ThemeInfo { id: "adwaita".into(), name: "Adwaita".into(), scheme: Scheme::Any, path: None }];
    for id in ["midnight", "nord", "paper"] {
        let (name, scheme) = header(builtin_css(id).unwrap_or(""));
        out.push(ThemeInfo { id: id.into(), name: name.unwrap_or_else(|| id.into()), scheme, path: None });
    }
    let mut user = Vec::new();
    if let Ok(rd) = std::fs::read_dir(themes_dir()) {
        for e in rd.flatten() {
            let p = e.path();
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else { continue };
            if p.extension().is_none_or(|x| x != "css") || stem == "example" {
                continue;
            }
            let id = format!("file:{stem}");
            let css = std::fs::read_to_string(&p).unwrap_or_default();
            let (name, scheme) = header(&css);
            user.push(ThemeInfo { id, name: name.unwrap_or_else(|| stem.to_string()), scheme, path: Some(p) });
        }
    }
    user.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out.extend(user);
    out
}

thread_local! {
    static PROVIDERS: RefCell<Option<(gtk::CssProvider, gtk::CssProvider)>> = const { RefCell::new(None) };
}

/// Load the base styles and the saved theme. Call once at startup.
pub fn init() {
    let display = gtk::gdk::Display::default().expect("a display");
    let base = gtk::CssProvider::new();
    base.load_from_string(BASE_CSS);
    gtk::style_context_add_provider_for_display(&display, &base, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    let theme = gtk::CssProvider::new();
    theme.connect_parsing_error(|_, section, err| tracing::warn!("theme CSS {}: {err}", section.to_str()));
    // Above the base styles, below the user's own gtk.css.
    gtk::style_context_add_provider_for_display(&display, &theme, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
    PROVIDERS.with(|p| *p.borrow_mut() = Some((base, theme)));
    let dir = themes_dir();
    if std::fs::create_dir_all(&dir).is_ok() && !dir.join("example.css").exists() {
        let _ = std::fs::write(dir.join("example.css"), EXAMPLE);
    }
    apply(&Settings::load());
}

/// Apply a theme, light/dark choice and accent color now.
pub fn apply(s: &Settings) {
    let info = all().into_iter().find(|t| t.id == s.theme).unwrap_or_else(|| all().remove(0));
    let mut css = match &info.path {
        Some(p) => std::fs::read_to_string(p).unwrap_or_else(|e| {
            tracing::warn!("theme {}: {e}", p.display());
            String::new()
        }),
        None => builtin_css(&info.id).unwrap_or("").to_string(),
    };
    if let Some(accent) = s.accent.as_deref().filter(|a| valid_hex(a)) {
        css.push_str(&format!("\n:root {{ --accent-bg-color: {accent}; --accent-color: {accent}; --accent-fg-color: white; }}\n"));
    }
    PROVIDERS.with(|p| {
        if let Some((_, theme)) = p.borrow().as_ref() {
            theme.load_from_string(&css);
        }
    });
    let manager = adw::StyleManager::default();
    manager.set_color_scheme(match (s.color_scheme, info.scheme) {
        // A theme made for one style keeps it unless the user picked one.
        (ColorScheme::System, Scheme::Dark) => adw::ColorScheme::ForceDark,
        (ColorScheme::System, Scheme::Light) => adw::ColorScheme::ForceLight,
        (ColorScheme::System, Scheme::Any) => adw::ColorScheme::Default,
        (ColorScheme::Light, _) => adw::ColorScheme::ForceLight,
        (ColorScheme::Dark, _) => adw::ColorScheme::ForceDark,
    });
}

pub fn valid_hex(s: &str) -> bool {
    let h = s.strip_prefix('#').unwrap_or("");
    matches!(h.len(), 3 | 6) && h.chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_theme_headers() {
        let (name, scheme) = header(MIDNIGHT);
        assert_eq!(name.as_deref(), Some("Midnight"));
        assert_eq!(scheme, Scheme::Dark);
        assert_eq!(header(":root {}"), (None, Scheme::Any));
    }

    #[test]
    fn accent_must_be_a_color() {
        assert!(valid_hex("#3584e4") && valid_hex("#fff"));
        assert!(!valid_hex("red; } * { color: red") && !valid_hex("3584e4"));
    }
}
