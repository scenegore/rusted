//! Themes. "Adwaita" is libadwaita's own look (following the system's light
//! or dark style and accent). Other themes are CSS files that set
//! libadwaita's CSS variables (`--window-bg-color`, `--accent-bg-color`…) and
//! may style Rusted's own classes (`.capsule`, `.game-hero`, `.chat-bubble`…).
//!
//! Millennium's color themes (Adwaita for Steam's) are translated from the
//! official client's folders, see [`crate::millennium`].
//!
//! User themes live in `<config>/themes/<id>.css` and start with a header:
//!
//! ```css
//! /* @name My Theme
//!    @scheme dark */
//! :root { --window-bg-color: #101418; }
//! ```

use crate::millennium;
use crate::settings::{ColorScheme, Settings};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

/// Always loaded: Rusted's own widgets, on top of any theme.
const BASE_CSS: &str = r#"
.capsule { border-radius: 8px; }
.capsule-card { border-radius: 8px; background: alpha(currentColor, 0.06); }
.capsule-fallback { font-weight: bold; padding: 12px; }
.capsule-badge { margin: 6px; padding: 2px 8px; border-radius: 999px; font-size: 0.8em; font-weight: bold;
  background: var(--accent-bg-color); color: var(--accent-fg-color); }
.game-hero { min-height: 280px; }
.game-hero-shade { background: linear-gradient(to top, alpha(black, 0.75), alpha(black, 0.0) 70%); }
.game-hero-title { color: white; font-size: 2em; font-weight: 800; text-shadow: 0 1px 4px alpha(black, 0.6); }
.chat-bubble { padding: 6px 12px; border-radius: 14px; background: alpha(currentColor, 0.08); }
.chat-bubble.mine { background: var(--accent-bg-color); color: var(--accent-fg-color); }
.persona-ingame { color: var(--rusted-ingame, #8bc34a); }
.persona-online { color: var(--rusted-online, #57b8ff); }
.qr-hover { filter: blur(12px); transition: filter 200ms; }
.qr-hover:hover { filter: none; }
.persona-offline { opacity: 0.6; }
.store-price { font-weight: bold; }
.store-discount { padding: 2px 6px; border-radius: 4px; background: #4c6b22; color: #d2efa9; font-weight: bold; }
.store-original { text-decoration: line-through; opacity: 0.6; }
.item-tile { border-radius: 6px; background: alpha(currentColor, 0.06); padding: 6px; }
/* Motion. GTK skips all of it when the system's animations are off. */
@keyframes rusted-fade { from { opacity: 0; } }
@keyframes rusted-rise { from { opacity: 0; transform: translateY(12px); } }
.fade-in { animation: rusted-fade 220ms ease-out; }
.rise-in { animation: rusted-rise 260ms cubic-bezier(0.2, 0.8, 0.3, 1); }
.capsule-card, .lift { transition: transform 160ms ease-out, box-shadow 160ms ease-out, background-color 160ms ease-out; }
gridview > child:hover .capsule-card { transform: scale(1.04); box-shadow: 0 4px 14px alpha(black, 0.45); }
gridview > child:active .capsule-card { transform: scale(0.98); }
.lift:hover { transform: translateY(-3px); }
.lift:active { transform: scale(0.98); }
"#;

/// Pure black, for OLED screens: black pixels are switched off.
const OLED: &str = r#"/* @name OLED
   @scheme dark */
:root {
  --window-bg-color: #000000; --window-fg-color: #ffffff;
  --view-bg-color: #000000; --view-fg-color: #ffffff;
  --headerbar-bg-color: #000000; --headerbar-fg-color: #ffffff; --headerbar-backdrop-color: #000000;
  --headerbar-shade-color: rgba(255, 255, 255, 0.08); --headerbar-darker-shade-color: rgba(255, 255, 255, 0.12);
  --sidebar-bg-color: #000000; --sidebar-fg-color: #ffffff; --sidebar-backdrop-color: #000000;
  --sidebar-shade-color: rgba(255, 255, 255, 0.08);
  --secondary-sidebar-bg-color: #000000; --secondary-sidebar-fg-color: #ffffff; --secondary-sidebar-backdrop-color: #000000;
  --card-bg-color: rgba(255, 255, 255, 0.06); --card-fg-color: #ffffff; --card-shade-color: rgba(255, 255, 255, 0.08);
  --dialog-bg-color: #0a0a0a; --dialog-fg-color: #ffffff;
  --popover-bg-color: #0a0a0a; --popover-fg-color: #ffffff; --popover-shade-color: rgba(255, 255, 255, 0.08);
  --thumbnail-bg-color: #0a0a0a; --thumbnail-fg-color: #ffffff;
  --shade-color: rgba(255, 255, 255, 0.06);
}
.game-hero-shade { background: linear-gradient(to top, black, alpha(black, 0.0) 70%); }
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
pub enum Source {
    Builtin(&'static str),
    /// A CSS file in the themes folder.
    File(PathBuf),
    /// A Millennium theme's color theme (`None`: the theme's own colors).
    Millennium(Rc<millennium::Theme>, Option<PathBuf>),
}

#[derive(Debug, Clone)]
pub struct ThemeInfo {
    pub id: String,
    pub name: String,
    pub scheme: Scheme,
    pub source: Source,
}

pub fn themes_dir() -> PathBuf {
    client::store::config_dir().join("themes")
}

const BUILTIN: &[(&str, &str)] = &[("adwaita", ""), ("oled", OLED), ("midnight", MIDNIGHT), ("nord", NORD), ("paper", PAPER)];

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

/// Id of a Millennium color theme.
fn millennium_id(folder: &str, color: &str) -> String {
    format!("millennium:{folder}:{color}")
}

/// Every theme: built-in, then Millennium's color themes, then the user's files.
pub fn all() -> Vec<ThemeInfo> {
    let mut out = Vec::new();
    for (id, css) in BUILTIN {
        let (name, scheme) = header(css);
        out.push(ThemeInfo { id: id.to_string(), name: name.unwrap_or_else(|| "Adwaita".into()), scheme, source: Source::Builtin(css) });
    }
    for t in millennium::themes().into_iter().filter(|t| t.usable) {
        let t = Rc::new(t);
        for (color, file) in &t.colors {
            let scheme = match millennium::scheme(&t, file.as_deref()) {
                Some(true) => Scheme::Dark,
                Some(false) => Scheme::Light,
                None => Scheme::Any,
            };
            let name = if color.is_empty() { t.name.clone() } else { format!("{color} ({})", t.name) };
            out.push(ThemeInfo { id: millennium_id(&t.folder, color), name, scheme, source: Source::Millennium(t.clone(), file.clone()) });
        }
    }
    let mut user = Vec::new();
    if let Ok(rd) = std::fs::read_dir(themes_dir()) {
        for e in rd.flatten() {
            let p = e.path();
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else { continue };
            if p.extension().is_none_or(|x| x != "css") || stem == "example" {
                continue;
            }
            let css = std::fs::read_to_string(&p).unwrap_or_default();
            let (name, scheme) = header(&css);
            user.push(ThemeInfo { id: format!("file:{stem}"), name: name.unwrap_or_else(|| stem.to_string()), scheme, source: Source::File(p) });
        }
    }
    user.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out.extend(user);
    out
}

/// libadwaita's accent colors (Millennium's Adwaita theme uses the same).
pub const ACCENTS: &[(&str, &str)] = &[
    ("Blue", "#3584e4"),
    ("Teal", "#2190a4"),
    ("Green", "#3a944a"),
    ("Yellow", "#c88800"),
    ("Orange", "#ed5b00"),
    ("Red", "#e62d42"),
    ("Pink", "#d56199"),
    ("Purple", "#9141ac"),
    ("Slate", "#6f8396"),
];

/// A look tweak. Keys and values are Millennium's (Adwaita for Steam's),
/// so its settings carry over as they are.
pub struct Tweak {
    pub key: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub options: &'static [&'static str],
    pub default: &'static str,
}

pub const TWEAKS: &[Tweak] = &[
    Tweak { key: "Font", title: "Font", subtitle: "System uses your desktop's font", options: &["System", "Adwaita", "Cantarell"], default: "System" },
    Tweak { key: "Rounded corners", title: "Rounded corners", subtitle: "Buttons, cards and lists; not the window's corners", options: &["yes", "no"], default: "yes" },
    Tweak { key: "Pointer cursor", title: "Hand cursor on clickable things", subtitle: "", options: &["no", "yes"], default: "no" },
    Tweak { key: "Window controls theme", title: "Window buttons style", subtitle: "", options: &["Adwaita (GNOME)", "Breeze (KDE)", "macOS", "Windows"], default: "Adwaita (GNOME)" },
    Tweak { key: "Window controls layout", title: "Window buttons layout", subtitle: "System follows your desktop", options: &["System", "Adwaita", "Pantheon", "macOS", "Windows"], default: "System" },
    Tweak { key: "Game details header", title: "Game page header", subtitle: "Compact shows a shorter artwork banner", options: &["Extended", "Compact"], default: "Extended" },
    Tweak { key: "Game details layout", title: "Game page layout", subtitle: "Applies to game pages opened afterwards", options: &["Artwork first", "Header first"], default: "Artwork first" },
    Tweak { key: "Login QR code", title: "Sign-in QR code", subtitle: "Applies next time the sign-in screen opens", options: &["Show", "Show on Hover", "Hide"], default: "Show" },
    Tweak { key: "Show URL", title: "Show page addresses", subtitle: "On Store and Community pages", options: &["no", "yes"], default: "no" },
];

/// A tweak's value: the saved one when it's still a valid choice, else its default.
pub fn tweak<'a>(s: &'a Settings, key: &str) -> &'a str {
    let Some(t) = TWEAKS.iter().find(|t| t.key == key) else { return "" };
    match s.tweaks.get(key) {
        Some(v) if t.options.contains(&v.as_str()) => v,
        _ => t.default,
    }
}

fn tweaks_css(s: &Settings) -> String {
    let mut css = String::new();
    match tweak(s, "Font") {
        "Adwaita" => css.push_str("window { font-family: \"Adwaita Sans\", Cantarell, sans-serif; }\n"),
        "Cantarell" => css.push_str("window { font-family: Cantarell, sans-serif; }\n"),
        _ => {}
    }
    if tweak(s, "Rounded corners") == "no" {
        css.push_str("*:not(window) { border-radius: 0; }\n");
    }
    if tweak(s, "Pointer cursor") == "yes" {
        css.push_str("button, link, switch, checkbutton, dropdown, row.activatable, gridview > child, flowboxchild, tab, scale { cursor: pointer; }\n");
    }
    css.push_str(match tweak(s, "Window controls theme") {
        "Breeze (KDE)" => {
            "windowcontrols > button > image { background: none; }
windowcontrols > button:hover > image { background-color: alpha(currentColor, 0.15); }
windowcontrols > button.close:hover > image { background-color: #da4453; color: white; }\n"
        }
        "macOS" => {
            "windowcontrols > button, windowcontrols > button:hover, windowcontrols > button:active { background: none; padding: 0 3px; min-width: 18px; }
windowcontrols > button > image { min-width: 14px; min-height: 14px; padding: 0; color: transparent; -gtk-icon-size: 10px; border-radius: 999px; }
windowcontrols > button.close > image { background-color: #ff5f57; }
windowcontrols > button.minimize > image { background-color: #febc2e; }
windowcontrols > button.maximize > image { background-color: #28c840; }
windowcontrols:hover > button > image { color: alpha(black, 0.6); }\n"
        }
        "Windows" => {
            "windowcontrols > button { border-radius: 0; min-width: 40px; margin: 0; }
windowcontrols > button > image { background: none; }
windowcontrols > button:hover { background-color: alpha(currentColor, 0.1); }
windowcontrols > button.close:hover { background-color: #c42b1c; color: white; }\n"
        }
        _ => "",
    });
    if tweak(s, "Game details header") == "Compact" {
        css.push_str(".game-hero { min-height: 140px; }\n");
    }
    css
}

/// The window buttons layout for the "Window buttons layout" tweak, in
/// GTK's notation; `None` keeps the desktop's.
fn decoration_layout(s: &Settings) -> Option<&'static str> {
    match tweak(s, "Window controls layout") {
        "Adwaita" => Some("appmenu:close"),
        "Pantheon" => Some("close:maximize"),
        "macOS" => Some("close,minimize,maximize:"),
        "Windows" => Some(":minimize,maximize,close"),
        _ => None,
    }
}

/// Copy Millennium's active theme, color settings and tweaks into `s`.
/// Returns what was taken, for a message.
pub fn import_millennium(s: &mut Settings) -> Result<String, String> {
    let cfg = millennium::config().ok_or("Millennium's settings weren't found (~/.config/millennium/config.json)")?;
    let active = cfg.active.clone().ok_or("Millennium has no theme turned on")?;
    let themes = all();
    let mut took = Vec::new();
    let color = cfg.conditions.get("Color theme").cloned().unwrap_or_default();
    let id = millennium_id(&active, &color);
    let fallback = millennium_id(&active, "");
    if let Some(t) = themes.iter().find(|t| t.id == id || t.id == fallback) {
        s.theme = t.id.clone();
        took.push(t.name.clone());
    } else {
        return Err(format!("Millennium's theme \"{active}\" only styles Steam's own web pages, so Rusted can't use it"));
    }
    match cfg.conditions.get("Color scheme").map(String::as_str) {
        Some("Light") => s.color_scheme = ColorScheme::Light,
        Some("Dark") => s.color_scheme = ColorScheme::Dark,
        Some(_) => s.color_scheme = ColorScheme::System,
        None => {}
    }
    match cfg.conditions.get("Accent color").map(String::as_str) {
        Some("Theme default") => s.accent = None,
        Some("System") => s.accent = Some("system".into()),
        Some(name) => {
            if let Some((_, hex)) = ACCENTS.iter().find(|(n, _)| *n == name) {
                s.accent = Some(hex.to_string());
            }
        }
        None => {}
    }
    let mut n = 0;
    for t in TWEAKS {
        if let Some(v) = cfg.conditions.get(t.key).filter(|v| t.options.contains(&v.as_str())) {
            s.tweaks.insert(t.key.to_string(), v.clone());
            n += 1;
        }
    }
    if n > 0 {
        took.push(format!("{n} tweaks"));
    }
    Ok(took.join(" and "))
}

thread_local! {
    static PROVIDERS: RefCell<Option<(gtk::CssProvider, gtk::CssProvider)>> = const { RefCell::new(None) };
    /// The desktop's window buttons layout, to go back to.
    static DESKTOP_LAYOUT: RefCell<Option<String>> = const { RefCell::new(None) };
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
    if let Some(gs) = gtk::Settings::default() {
        DESKTOP_LAYOUT.with(|d| *d.borrow_mut() = gs.gtk_decoration_layout().map(|s| s.to_string()));
    }
    let dir = themes_dir();
    if std::fs::create_dir_all(&dir).is_ok() && !dir.join("example.css").exists() {
        let _ = std::fs::write(dir.join("example.css"), EXAMPLE);
    }
    let mut s = Settings::load();
    // First start with Millennium around: start from its look.
    if !s.millennium_imported && millennium::installed() {
        s.millennium_imported = true;
        match import_millennium(&mut s) {
            Ok(what) => tracing::info!("took Millennium's {what}"),
            Err(e) => tracing::info!("Millennium: {e}"),
        }
        s.save();
    }
    // Colors that depend on light/dark or the desktop's accent follow them.
    let manager = adw::StyleManager::default();
    manager.connect_dark_notify(|_| apply(&Settings::load()));
    manager.connect_accent_color_notify(|_| apply(&Settings::load()));
    apply(&s);
}

fn hex(c: &gtk::gdk::RGBA) -> String {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", b(c.red()), b(c.green()), b(c.blue()))
}

/// Apply a theme, light/dark choice, accent color and tweaks now.
pub fn apply(s: &Settings) {
    let themes = all();
    let info = themes.iter().find(|t| t.id == s.theme).unwrap_or(&themes[0]).clone();
    let manager = adw::StyleManager::default();
    manager.set_color_scheme(match (s.color_scheme, info.scheme) {
        // A theme made for one style keeps it unless the user picked one.
        (ColorScheme::System, Scheme::Dark) => adw::ColorScheme::ForceDark,
        (ColorScheme::System, Scheme::Light) => adw::ColorScheme::ForceLight,
        (ColorScheme::System, Scheme::Any) => adw::ColorScheme::Default,
        (ColorScheme::Light, _) => adw::ColorScheme::ForceLight,
        (ColorScheme::Dark, _) => adw::ColorScheme::ForceDark,
    });
    let accent = match s.accent.as_deref() {
        Some("system") => Some(hex(&manager.accent_color_rgba())),
        Some(a) if valid_hex(a) => Some(a.to_string()),
        _ => None,
    };
    let mut css = match &info.source {
        Source::Builtin(css) => css.to_string(),
        Source::File(p) => std::fs::read_to_string(p).unwrap_or_else(|e| {
            tracing::warn!("theme {}: {e}", p.display());
            String::new()
        }),
        Source::Millennium(t, file) => {
            let a = accent.as_deref().map_or(millennium::Accent::Theme, millennium::Accent::Color);
            millennium::to_gtk_css(t, file.as_deref(), manager.is_dark(), a)
        }
    };
    if let Some(a) = &accent {
        css.push_str(&format!("\n:root {{ --accent-bg-color: {a}; --accent-color: {a}; --accent-fg-color: white; }}\n"));
    }
    css.push_str(&tweaks_css(s));
    PROVIDERS.with(|p| {
        if let Some((_, theme)) = p.borrow().as_ref() {
            theme.load_from_string(&css);
        }
    });
    if let Some(gs) = gtk::Settings::default() {
        let layout = decoration_layout(s).map(str::to_string).or_else(|| DESKTOP_LAYOUT.with(|d| d.borrow().clone()));
        if gs.gtk_decoration_layout().map(|l| l.to_string()) != layout {
            gs.set_gtk_decoration_layout(layout.as_deref());
        }
    }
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
    fn tweaks_fall_back_to_defaults() {
        let mut s = Settings::default();
        assert_eq!(tweak(&s, "Rounded corners"), "yes");
        s.tweaks.insert("Rounded corners".into(), "no".into());
        s.tweaks.insert("Font".into(), "Comic Sans".into());
        assert_eq!(tweak(&s, "Rounded corners"), "no");
        assert_eq!(tweak(&s, "Font"), "System");
        assert!(tweaks_css(&s).contains("border-radius: 0"));
    }

    #[test]
    fn accent_must_be_a_color() {
        assert!(valid_hex("#3584e4") && valid_hex("#fff"));
        assert!(!valid_hex("red; } * { color: red") && !valid_hex("3584e4"));
    }
}
