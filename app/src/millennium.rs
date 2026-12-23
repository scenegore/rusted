//! Millennium (the Steam client modding framework) themes and settings,
//! read from the official client's folders.
//!
//! Millennium themes are CSS for Steam's web-based interface, so their files
//! can't style Rusted's native one as they are. What carries over:
//! - color themes written with variables (Adwaita for Steam's `--adw-*`,
//!   which mirror libadwaita's own), translated to libadwaita's variables,
//!   with `light-dark()` and `var()` worked out here;
//! - the theme's chosen color theme, color scheme, accent color and tweaks
//!   (see [`crate::theme::TWEAKS`]), imported from Millennium's config.

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Theme {
    /// The theme's folder name: Millennium's id for it.
    pub folder: String,
    /// Shown name ("Adwaita for Steam").
    pub name: String,
    /// Files with the theme's own colors (`_colors/*.css`, `RootColors`).
    pub base: Vec<PathBuf>,
    /// Its color themes: name and file (`None`: the theme's own colors).
    pub colors: Vec<(String, Option<PathBuf>)>,
    /// Whether any of its colors are variables Rusted can translate.
    pub usable: bool,
}

/// Millennium's choices for the active theme.
#[derive(Debug, Clone, Default)]
pub struct Config {
    pub active: Option<String>,
    pub conditions: BTreeMap<String, String>,
}

/// Where Millennium keeps themes (it has moved between versions).
pub fn theme_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(root) = local::find_steam_root().or_else(local::default_steam_root) {
        dirs.push(root.join("millennium").join("themes"));
        dirs.push(root.join("steamui").join("skins"));
    }
    if let Some(b) = directories::BaseDirs::new() {
        dirs.push(b.data_dir().join("millennium").join("themes"));
    }
    dirs
}

fn config_path() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|b| b.config_dir().join("millennium").join("config.json"))
}

/// Is Millennium set up here at all?
pub fn installed() -> bool {
    config_path().is_some_and(|p| p.is_file()) || theme_dirs().iter().any(|d| d.is_dir())
}

/// A path inside the theme's folder, as skin.json names it.
fn inside(dir: &Path, rel: &str) -> Option<PathBuf> {
    let rel = Path::new(rel);
    rel.components().all(|c| matches!(c, Component::Normal(_))).then(|| dir.join(rel))
}

/// CSS files under `dir` (a few levels deep) in a folder called `_colors`.
fn color_files(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() && depth > 0 && !p.is_symlink() {
            color_files(&p, depth - 1, out);
        } else if p.extension().is_some_and(|x| x == "css") && p.parent().and_then(Path::file_name).is_some_and(|n| n == "_colors") {
            out.push(p);
        }
    }
}

/// Every installed Millennium theme.
pub fn themes() -> Vec<Theme> {
    let mut out: Vec<Theme> = Vec::new();
    for root in theme_dirs() {
        let Ok(rd) = std::fs::read_dir(&root) else { continue };
        let mut dirs: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.join("skin.json").is_file()).collect();
        dirs.sort();
        for dir in dirs {
            let Some(folder) = dir.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
            if out.iter().any(|t| t.folder == folder) {
                continue;
            }
            let Ok(skin) = std::fs::read_to_string(dir.join("skin.json")).map_err(|_| ()).and_then(|s| serde_json::from_str::<Value>(&s).map_err(|_| ())) else {
                continue;
            };
            let mut base = Vec::new();
            color_files(&dir, 4, &mut base);
            if let Some(p) = skin.get("RootColors").and_then(Value::as_str).and_then(|r| inside(&dir, r)) {
                base.push(p);
            }
            let mut colors = Vec::new();
            if let Some(values) = skin.pointer("/Conditions/Color theme/values").and_then(Value::as_object) {
                for (name, v) in values {
                    let file = v.pointer("/TargetCss/src").and_then(Value::as_str).and_then(|s| inside(&dir, s));
                    colors.push((name.clone(), file));
                }
            }
            if colors.is_empty() {
                colors.push((String::new(), None));
            }
            let defines = |p: &Path| std::fs::read_to_string(p).is_ok_and(|css| !root_vars(&css).is_empty());
            let usable = base.iter().any(|p| defines(p)) || colors.iter().filter_map(|(_, f)| f.as_deref()).any(defines);
            out.push(Theme { name: folder.replace(['-', '_'], " "), folder, base, colors, usable });
        }
    }
    out
}

/// Millennium's active theme and its settings.
pub fn config() -> Option<Config> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(config_path()?).ok()?).ok()?;
    let active = v.pointer("/themes/activeTheme").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    let mut conditions = BTreeMap::new();
    if let Some(a) = &active {
        if let Some(map) = v.pointer("/themes/conditions").and_then(|c| c.get(a)).and_then(Value::as_object) {
            for (k, val) in map {
                if let Some(s) = val.as_str() {
                    conditions.insert(k.clone(), s.to_string());
                }
            }
        }
    }
    Some(Config { active, conditions })
}

/// `--adw-*` declarations in the file's `:root` blocks, by name without
/// the dashes ("adw-window-bg"), values as written.
pub fn root_vars(css: &str) -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    let css = strip_comments(css);
    let b = css.as_bytes();
    let (mut i, mut sel_start) = (0, 0);
    while i < b.len() {
        if b[i] == b'{' {
            let selector = css[sel_start..i].trim();
            // The block's end, counting nested blocks.
            let (mut depth, mut j) = (1, i + 1);
            while j < b.len() && depth > 0 {
                match b[j] {
                    b'{' => depth += 1,
                    b'}' => depth -= 1,
                    _ => {}
                }
                j += 1;
            }
            if selector == ":root" {
                for decl in css[i + 1..j.saturating_sub(1)].split(';') {
                    if let Some((k, v)) = decl.split_once(':') {
                        let k = k.trim();
                        if let Some(name) = k.strip_prefix("--").filter(|n| n.starts_with("adw-")) {
                            vars.insert(name.to_string(), v.trim().to_string());
                        }
                    }
                }
            }
            i = j;
            sel_start = j;
            continue;
        }
        if b[i] == b'}' || b[i] == b';' {
            sel_start = i + 1;
        }
        i += 1;
    }
    vars
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = rest[start + 2..].split_once("*/").map_or("", |(_, r)| r);
    }
    out.push_str(rest);
    out
}

/// The argument text of the call starting at `open` (just past its "(").
/// Returns (inner text, index after the closing paren).
fn call_args(s: &str, open: usize) -> Option<(&str, usize)> {
    let mut depth = 1;
    for (k, c) in s[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&s[open..open + k], open + k + 1));
                }
            }
            _ => {}
        }
    }
    None
}

/// Split at top-level commas.
fn split_top(s: &str) -> Vec<&str> {
    let (mut parts, mut depth, mut from) = (Vec::new(), 0, 0);
    for (k, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(s[from..k].trim());
                from = k + 1;
            }
            _ => {}
        }
    }
    parts.push(s[from..].trim());
    parts
}

/// Work out `var()` and `light-dark()` so the value is a plain color.
/// `None` when it can't be (unknown variable without a fallback).
fn resolve(value: &str, vars: &BTreeMap<String, String>, dark: bool, depth: u8) -> Option<String> {
    if depth > 16 {
        return None;
    }
    let mut s = value.replace("!important", "").trim().to_string();
    loop {
        let var_at = s.find("var(");
        let ld_at = s.find("light-dark(");
        let (at, is_var) = match (var_at, ld_at) {
            (Some(v), Some(l)) if l < v => (l, false),
            (Some(v), _) => (v, true),
            (None, Some(l)) => (l, false),
            (None, None) => break,
        };
        let open = at + if is_var { 4 } else { 11 };
        let (inner, end) = call_args(&s, open)?;
        let args = split_top(inner);
        let with = if is_var {
            let name = args.first()?.strip_prefix("--")?;
            match vars.get(name).and_then(|v| resolve(v, vars, dark, depth + 1)) {
                Some(v) => v,
                // `var(--x, fallback)`: everything after the first comma.
                None if args.len() > 1 => resolve(&args[1..].join(", "), vars, dark, depth + 1)?,
                None => return None,
            }
        } else {
            let pick = args.get(usize::from(dark))?;
            resolve(pick, vars, dark, depth + 1)?
        };
        s.replace_range(at..end, &with);
    }
    let ok = !s.is_empty() && s.len() < 200 && !s.contains([';', '{', '}', '@', '\\']);
    ok.then_some(s)
}

/// Adwaita for Steam's names → libadwaita's (and Rusted's own).
const NAMES: &[(&str, &str)] = &[
    ("window-bg", "window-bg-color"),
    ("window-fg", "window-fg-color"),
    ("view-bg", "view-bg-color"),
    ("view-fg", "view-fg-color"),
    ("headerbar-bg", "headerbar-bg-color"),
    ("headerbar-fg", "headerbar-fg-color"),
    ("headerbar-backdrop", "headerbar-backdrop-color"),
    ("headerbar-shade", "headerbar-shade-color"),
    ("headerbar-darker-shade", "headerbar-darker-shade-color"),
    ("headerbar-border", "headerbar-border-color"),
    ("sidebar-bg", "sidebar-bg-color"),
    ("sidebar-fg", "sidebar-fg-color"),
    ("sidebar-backdrop", "sidebar-backdrop-color"),
    ("sidebar-shade", "sidebar-shade-color"),
    ("secondary-sidebar-bg", "secondary-sidebar-bg-color"),
    ("secondary-sidebar-fg", "secondary-sidebar-fg-color"),
    ("secondary-sidebar-backdrop", "secondary-sidebar-backdrop-color"),
    ("secondary-sidebar-shade", "secondary-sidebar-shade-color"),
    ("secondary-sidebar-border", "secondary-sidebar-border-color"),
    ("card-bg", "card-bg-color"),
    ("card-fg", "card-fg-color"),
    ("card-shade", "card-shade-color"),
    ("dialog-bg", "dialog-bg-color"),
    ("dialog-fg", "dialog-fg-color"),
    ("popover-bg", "popover-bg-color"),
    ("popover-fg", "popover-fg-color"),
    ("popover-shade", "popover-shade-color"),
    ("thumbnail-bg", "thumbnail-bg-color"),
    ("thumbnail-fg", "thumbnail-fg-color"),
    ("shade", "shade-color"),
    ("accent-fg", "accent-fg-color"),
    ("destructive-fg", "destructive-fg-color"),
    ("success-fg", "success-fg-color"),
    ("warning-fg", "warning-fg-color"),
    ("error-fg", "error-fg-color"),
    ("user-online", "rusted-online"),
    ("user-ingame", "rusted-ingame"),
    ("user-offline", "rusted-offline"),
];

/// Colors with a light and a dark variant (`--adw-accent-bg-light`…).
const PAIRED: &[(&str, &str)] = &[
    ("accent-bg", "accent-bg-color"),
    ("destructive-bg", "destructive-bg-color"),
    ("success-bg", "success-bg-color"),
    ("warning-bg", "warning-bg-color"),
    ("error-bg", "error-bg-color"),
];

#[derive(Debug, Clone, Copy)]
pub enum Accent<'a> {
    /// The color theme's own accent.
    Theme,
    /// This color (the desktop's, or one the user picked).
    Color(&'a str),
}

/// Every variable the theme and color theme define, in load order.
fn vars_for(theme: &Theme, color: Option<&Path>) -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    for f in theme.base.iter().map(PathBuf::as_path).chain(color) {
        if let Ok(css) = std::fs::read_to_string(f) {
            vars.extend(root_vars(&css));
        }
    }
    vars
}

/// Whether the color theme is made for dark or light (`--adw-color-scheme`).
pub fn scheme(theme: &Theme, color: Option<&Path>) -> Option<bool> {
    match vars_for(theme, color).get("adw-color-scheme").map(|s| s.replace("!important", "")).as_deref().map(str::trim) {
        Some("dark") => Some(true),
        Some("light") => Some(false),
        _ => None,
    }
}

/// libadwaita CSS for one color theme, worked out for light or dark.
pub fn to_gtk_css(theme: &Theme, color: Option<&Path>, dark: bool, accent: Accent) -> String {
    let mut vars = vars_for(theme, color);
    match accent {
        Accent::Theme => {
            vars.remove("adw-system-accent");
        }
        Accent::Color(c) => {
            vars.insert("adw-system-accent".into(), c.to_string());
        }
    }
    let mut css = String::from(":root {\n");
    let mut put = |gtk: &str, value: Option<&String>| {
        if let Some(v) = value.and_then(|v| resolve(v, &vars, dark, 0)) {
            css.push_str(&format!("  --{gtk}: {v};\n"));
        }
    };
    for (adw, gtk) in NAMES {
        put(gtk, vars.get(&format!("adw-{adw}")));
    }
    for (adw, gtk) in PAIRED {
        let side = if dark { "dark" } else { "light" };
        put(gtk, vars.get(&format!("adw-{adw}-{side}")));
    }
    css.push_str("}\n");
    css
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(css: &str) -> BTreeMap<String, String> {
        root_vars(css)
    }

    #[test]
    fn reads_root_variables_only() {
        let v = vars("/* :root { --adw-x: 1 } */ :root { --adw-window-bg: #000 !important; --other: 1; } .x { --adw-view-bg: red; } :root{--adw-a: rgba(0, 0, 0, 0.8)}");
        assert_eq!(v.get("adw-window-bg").map(String::as_str), Some("#000 !important"));
        assert_eq!(v.get("adw-a").map(String::as_str), Some("rgba(0, 0, 0, 0.8)"));
        assert!(!v.contains_key("adw-view-bg") && !v.contains_key("adw-x"));
    }

    #[test]
    fn resolves_light_dark_and_vars() {
        let v = vars(":root { --adw-blue: #3584e4; --adw-bg: light-dark(rgba(0, 0, 6, 0.8), #000000); --adw-acc: var(--adw-system-accent, var(--adw-blue)); }");
        assert_eq!(resolve("light-dark(rgba(0, 0, 6, 0.8), #000000) !important", &v, true, 0).as_deref(), Some("#000000"));
        assert_eq!(resolve(&v["adw-bg"], &v, false, 0).as_deref(), Some("rgba(0, 0, 6, 0.8)"));
        assert_eq!(resolve(&v["adw-acc"], &v, true, 0).as_deref(), Some("#3584e4"));
        assert_eq!(resolve("var(--adw-missing)", &v, true, 0), None);
    }

    #[test]
    fn keeps_values_from_breaking_out() {
        let v = BTreeMap::new();
        assert_eq!(resolve("red; } window { color: red", &v, true, 0), None);
    }

    #[test]
    fn translates_a_color_theme() {
        let dir = std::env::temp_dir().join(format!("rusted-mill-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("_colors")).unwrap();
        std::fs::write(dir.join("_colors/default.css"), ":root { --adw-accent-blue: #3584e4; --adw-accent-bg-dark: var(--adw-system-accent, var(--adw-accent-blue)); --adw-accent-bg-light: var(--adw-system-accent, var(--adw-accent-blue)); }").unwrap();
        std::fs::write(dir.join("oled.css"), ":root { --adw-color-scheme: dark !important; --adw-window-bg: light-dark(#ffffff, #000000) !important; }").unwrap();
        let theme = Theme { folder: "t".into(), name: "t".into(), base: vec![dir.join("_colors/default.css")], colors: vec![], usable: true };
        let oled = dir.join("oled.css");
        assert_eq!(scheme(&theme, Some(&oled)), Some(true));
        let css = to_gtk_css(&theme, Some(&oled), true, Accent::Theme);
        assert!(css.contains("--window-bg-color: #000000;") && css.contains("--accent-bg-color: #3584e4;"), "{css}");
        let css = to_gtk_css(&theme, Some(&oled), true, Accent::Color("#e62d42"));
        assert!(css.contains("--accent-bg-color: #e62d42;"), "{css}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod installed_theme_check {
    /// Translate every installed color theme: `cargo test -p rusted millennium_installed -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn millennium_installed() {
        for t in super::themes() {
            println!("{} usable={} base={:?}", t.name, t.usable, t.base);
            for (name, file) in &t.colors {
                let css = super::to_gtk_css(&t, file.as_deref(), true, super::Accent::Theme);
                let n = css.lines().filter(|l| l.contains("--")).count();
                println!("  {name:32} scheme={:?} vars={n}", super::scheme(&t, file.as_deref()));
                if name == "OLED" {
                    println!("{css}");
                }
            }
        }
    }
}
