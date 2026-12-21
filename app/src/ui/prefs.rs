//! Settings: appearance and themes, Steam Play (Proton), downloads and
//! library folders, Steam Cloud, and the account.

use crate::ctx::Rcx;
use crate::settings::ColorScheme;
use crate::theme;
use adw::prelude::*;
use client::compat;
use gtk::glib;

/// libadwaita's accent colors, then "follow the system".
const ACCENTS: &[(&str, Option<&str>)] = &[
    ("System", None),
    ("Blue", Some("#3584e4")),
    ("Teal", Some("#2190a4")),
    ("Green", Some("#3a944a")),
    ("Yellow", Some("#c88800")),
    ("Orange", Some("#ed5b00")),
    ("Red", Some("#e62d42")),
    ("Pink", Some("#d56199")),
    ("Purple", Some("#9141ac")),
    ("Slate", Some("#6f8396")),
];

const LANGUAGES: &[(&str, &str)] = &[
    ("English", "english"),
    ("Deutsch", "german"),
    ("Français", "french"),
    ("Español", "spanish"),
    ("Italiano", "italian"),
    ("Português (Brasil)", "brazilian"),
    ("Polski", "polish"),
    ("Русский", "russian"),
    ("Українська", "ukrainian"),
    ("Türkçe", "turkish"),
    ("日本語", "japanese"),
    ("한국어", "koreana"),
    ("简体中文", "schinese"),
    ("繁體中文", "tchinese"),
];

pub fn show(ctx: &Rcx, window: &adw::ApplicationWindow) {
    let dialog = adw::PreferencesDialog::builder().title("Settings").search_enabled(true).build();
    dialog.add(&appearance(ctx));
    if compat::SUPPORTED {
        dialog.add(&steam_play(ctx));
    }
    dialog.add(&downloads(ctx));
    dialog.add(&account(ctx, &dialog));
    dialog.present(Some(window));
}

fn save_and_apply(ctx: &Rcx, f: impl FnOnce(&mut crate::settings::Settings)) {
    let mut s = ctx.settings.borrow_mut();
    f(&mut s);
    s.save();
    theme::apply(&s);
}

fn appearance(ctx: &Rcx) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder().title("Appearance").icon_name("applications-graphics-symbolic").build();
    let group = adw::PreferencesGroup::builder().title("Theme").build();

    let themes = theme::all();
    let names: Vec<&str> = themes.iter().map(|t| t.name.as_str()).collect();
    let theme_row = adw::ComboRow::builder().title("Theme").subtitle("Adwaita follows your desktop").model(&gtk::StringList::new(&names)).build();
    let cur = ctx.settings.borrow().theme.clone();
    theme_row.set_selected(themes.iter().position(|t| t.id == cur).unwrap_or(0) as u32);
    {
        let c = ctx.clone();
        theme_row.connect_selected_notify(move |r| {
            if let Some(t) = themes.get(r.selected() as usize) {
                let id = t.id.clone();
                save_and_apply(&c, |s| s.theme = id);
            }
        });
    }
    group.add(&theme_row);

    let scheme = adw::ComboRow::builder().title("Style").model(&gtk::StringList::new(&["Follow theme / system", "Light", "Dark"])).build();
    scheme.set_selected(match ctx.settings.borrow().color_scheme {
        ColorScheme::System => 0,
        ColorScheme::Light => 1,
        ColorScheme::Dark => 2,
    });
    {
        let c = ctx.clone();
        scheme.connect_selected_notify(move |r| {
            let v = match r.selected() {
                1 => ColorScheme::Light,
                2 => ColorScheme::Dark,
                _ => ColorScheme::System,
            };
            save_and_apply(&c, |s| s.color_scheme = v);
        });
    }
    group.add(&scheme);

    let accent_names: Vec<&str> = ACCENTS.iter().map(|(n, _)| *n).collect();
    let accent = adw::ComboRow::builder().title("Accent color").model(&gtk::StringList::new(&accent_names)).build();
    let custom = adw::EntryRow::builder().title("Custom accent (#rrggbb)").show_apply_button(true).build();
    let cur = ctx.settings.borrow().accent.clone();
    match ACCENTS.iter().position(|(_, h)| *h == cur.as_deref()) {
        Some(i) => accent.set_selected(i as u32),
        None => {
            accent.set_selected(0);
            custom.set_text(cur.as_deref().unwrap_or(""));
        }
    }
    {
        let (c, custom) = (ctx.clone(), custom.clone());
        accent.connect_selected_notify(move |r| {
            let v = ACCENTS.get(r.selected() as usize).and_then(|(_, h)| h.map(str::to_string));
            custom.set_text("");
            save_and_apply(&c, |s| s.accent = v);
        });
    }
    {
        let c = ctx.clone();
        custom.connect_apply(move |e| {
            let t = e.text().trim().to_string();
            if t.is_empty() || theme::valid_hex(&t) {
                save_and_apply(&c, |s| s.accent = (!t.is_empty()).then_some(t));
                e.remove_css_class("error");
            } else {
                e.add_css_class("error");
            }
        });
    }
    group.add(&accent);
    group.add(&custom);
    page.add(&group);

    let files = adw::PreferencesGroup::builder()
        .title("Your themes")
        .description("Themes are CSS files in the themes folder that set libadwaita's colors. Copy example.css there to start one, then reopen Settings to pick it.")
        .build();
    let open = adw::ActionRow::builder().title("Open the themes folder").activatable(true).build();
    open.add_suffix(&gtk::Image::from_icon_name("folder-open-symbolic"));
    open.connect_activated(|_| {
        let dir = theme::themes_dir();
        let _ = std::fs::create_dir_all(&dir);
        local::open_folder(&dir);
    });
    files.add(&open);
    let reload = adw::ActionRow::builder().title("Reload the current theme").subtitle("After editing its file").activatable(true).build();
    reload.add_suffix(&gtk::Image::from_icon_name("view-refresh-symbolic"));
    {
        let c = ctx.clone();
        reload.connect_activated(move |_| theme::apply(&c.settings.borrow()));
    }
    files.add(&reload);
    page.add(&files);

    let lib = adw::PreferencesGroup::builder().title("Library").build();
    let size = adw::SpinRow::builder().title("Cover size").subtitle("In pixels; applies after a restart").adjustment(&gtk::Adjustment::new(ctx.settings.borrow().capsule_width as f64, 100.0, 300.0, 10.0, 50.0, 0.0)).build();
    {
        let c = ctx.clone();
        size.connect_value_notify(move |r| {
            let mut s = c.settings.borrow_mut();
            s.capsule_width = r.value() as i32;
            s.save();
        });
    }
    lib.add(&size);
    page.add(&lib);
    page
}

fn steam_play(ctx: &Rcx) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder().title("Steam Play").icon_name("applications-games-symbolic").build();
    let group = adw::PreferencesGroup::builder()
        .title("Proton")
        .description("Windows games run with Proton. With umu-launcher installed they run in the Steam Linux Runtime with protonfixes, like in Steam. Games with anti-cheat start through the official Steam client.")
        .build();
    let cfg = compat::load();
    let all = adw::SwitchRow::builder().title("Enable Steam Play for all other titles").subtitle("Install the Windows version of games that have no Linux version").active(cfg.other_titles).build();
    {
        let c = ctx.clone();
        all.connect_active_notify(move |r| {
            let mut cfg = compat::load();
            cfg.other_titles = r.is_active();
            if let Err(e) = compat::save(&cfg) {
                c.toast(&format!("Couldn't save: {e}"));
            }
        });
    }
    group.add(&all);

    let runners = compat::rescan();
    let mut names = vec!["Best available".to_string()];
    names.extend(runners.iter().map(|r| r.name.clone()));
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let default = adw::ComboRow::builder().title("Default compatibility tool").model(&gtk::StringList::new(&refs)).build();
    default.set_selected(runners.iter().position(|r| r.id == cfg.default).map(|i| i as u32 + 1).unwrap_or(0));
    {
        let (c, runners) = (ctx.clone(), runners.clone());
        default.connect_selected_notify(move |r| {
            let mut cfg = compat::load();
            cfg.default = r.selected().checked_sub(1).and_then(|i| runners.get(i as usize)).map(|r| r.id.clone()).unwrap_or_default();
            if let Err(e) = compat::save(&cfg) {
                c.toast(&format!("Couldn't save: {e}"));
            }
        });
    }
    group.add(&default);
    page.add(&group);

    let found = adw::PreferencesGroup::builder().title("Found on this computer").build();
    let umu = adw::ActionRow::builder().title("umu-launcher").build();
    if compat::linux_umu() {
        umu.set_subtitle("Installed: games run in the Steam Linux Runtime");
        umu.add_suffix(&gtk::Image::from_icon_name("object-select-symbolic"));
    } else {
        umu.set_subtitle("Not installed. Recommended: install the umu-launcher package (Fedora: sudo dnf install umu-launcher). Without it Proton runs directly.");
        umu.set_subtitle_lines(4);
        umu.add_suffix(&gtk::Image::from_icon_name("dialog-warning-symbolic"));
    }
    found.add(&umu);
    for r in &runners {
        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&r.name)).subtitle(glib::markup_escape_text(&r.wine.to_string_lossy())).build();
        found.add(&row);
    }
    if runners.is_empty() {
        found.add(&adw::ActionRow::builder().title("No Proton builds found").subtitle("Install umu-launcher (it downloads GE-Proton itself), or put a Proton build in ~/.local/share/Steam/compatibilitytools.d").subtitle_lines(3).build());
    }
    page.add(&found);
    page
}

fn downloads(ctx: &Rcx) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder().title("Downloads").icon_name("folder-download-symbolic").build();
    let group = adw::PreferencesGroup::builder().title("Downloads").build();
    let s = ctx.settings.borrow().clone();
    let limit = adw::SpinRow::builder().title("Speed limit").subtitle("KB/s, 0 for no limit").adjustment(&gtk::Adjustment::new(s.download_limit_kbps as f64, 0.0, 1_000_000.0, 256.0, 1024.0, 0.0)).build();
    let conc = adw::SpinRow::builder().title("Parallel downloads").subtitle("Chunks fetched at once").adjustment(&gtk::Adjustment::new(s.download_concurrency as f64, 1.0, 32.0, 1.0, 4.0, 0.0)).build();
    {
        let c = ctx.clone();
        limit.connect_value_notify(move |r| {
            c.settings.borrow_mut().download_limit_kbps = r.value() as u64;
            c.settings.borrow().save();
            c.send_settings();
        });
    }
    {
        let c = ctx.clone();
        conc.connect_value_notify(move |r| {
            c.settings.borrow_mut().download_concurrency = r.value() as u32;
            c.settings.borrow().save();
            c.send_settings();
        });
    }
    group.add(&limit);
    group.add(&conc);
    let lang_names: Vec<&str> = LANGUAGES.iter().map(|(n, _)| *n).collect();
    let lang = adw::ComboRow::builder().title("Game and store language").model(&gtk::StringList::new(&lang_names)).build();
    lang.set_selected(LANGUAGES.iter().position(|(_, l)| *l == s.language).unwrap_or(0) as u32);
    {
        let c = ctx.clone();
        lang.connect_selected_notify(move |r| {
            let l = LANGUAGES.get(r.selected() as usize).map(|(_, l)| l.to_string()).unwrap_or_else(|| "english".into());
            let country = c.state.borrow().country.clone();
            let fresh = c.store.borrow().with_locale(if country.is_empty() { "US" } else { &country }, &l);
            *c.store.borrow_mut() = fresh;
            let mut s = c.settings.borrow_mut();
            s.language = l;
            s.save();
        });
    }
    group.add(&lang);
    let cloud = adw::SwitchRow::builder().title("Steam Cloud").subtitle("Sync saves before and after playing").active(s.cloud).build();
    {
        let c = ctx.clone();
        cloud.connect_active_notify(move |r| {
            c.settings.borrow_mut().cloud = r.is_active();
            c.settings.borrow().save();
            c.send_settings();
        });
    }
    group.add(&cloud);
    page.add(&group);

    let libs = adw::PreferencesGroup::builder().title("Library folders").description("New games install into the first folder").build();
    for l in ctx.local.borrow().libraries.iter() {
        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&l.to_string_lossy())).activatable(true).build();
        row.add_suffix(&gtk::Image::from_icon_name("folder-open-symbolic"));
        let p = l.clone();
        row.connect_activated(move |_| local::open_folder(&p));
        libs.add(&row);
    }
    let add = adw::ButtonRow::builder().title("Add a library folder…").start_icon_name("list-add-symbolic").build();
    {
        let (c, libs2) = (ctx.clone(), libs.clone());
        add.connect_activated(move |b| {
            let fd = gtk::FileDialog::builder().title("Choose a library folder").build();
            let (c, libs2) = (c.clone(), libs2.clone());
            fd.select_folder(b.root().and_downcast_ref::<gtk::Window>(), gtk::gio::Cancellable::NONE, move |r| {
                let Ok(dir) = r else { return };
                let Some(path) = dir.path() else { return };
                let lib = local::library_root_of(&path);
                if let Err(e) = std::fs::create_dir_all(lib.join("steamapps")) {
                    c.toast(&format!("Can't use that folder: {e}"));
                    return;
                }
                client::store::remember_library(&lib);
                c.reload_local();
                libs2.add(&adw::ActionRow::builder().title(glib::markup_escape_text(&lib.to_string_lossy())).build());
                c.toast("Library folder added");
            });
        });
    }
    libs.add(&add);
    page.add(&libs);
    page
}

fn account(ctx: &Rcx, dialog: &adw::PreferencesDialog) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder().title("Account").icon_name("avatar-default-symbolic").build();
    let group = adw::PreferencesGroup::builder().title("Signing in").description("Sign-in tokens are kept in your desktop's keyring (Secret Service), never in plain files.").build();
    let auto = adw::SwitchRow::builder().title("Sign in automatically").subtitle("To the account used last").active(!ctx.settings.borrow().ask_account).build();
    {
        let c = ctx.clone();
        auto.connect_active_notify(move |r| {
            let mut s = c.settings.borrow_mut();
            s.ask_account = !r.is_active();
            s.save();
        });
    }
    group.add(&auto);
    let st = ctx.state.borrow();
    if let Some((bal, cur)) = st.wallet {
        group.add(&adw::ActionRow::builder().title("Wallet").subtitle(model::format_price(bal, model::currency(cur).0)).build());
    }
    if let Some((email, ok)) = &st.email {
        group.add(&adw::ActionRow::builder().title("Email").subtitle(glib::markup_escape_text(&format!("{email}{}", if *ok { "" } else { " (not verified)" }))).build());
    }
    drop(st);
    let manage = adw::ActionRow::builder().title("Account details on Steam").subtitle("Password, email, Steam Guard, purchases").activatable(true).build();
    manage.add_suffix(&gtk::Image::from_icon_name("adw-external-link-symbolic"));
    manage.connect_activated(|_| crate::util::open_url("https://store.steampowered.com/account/"));
    group.add(&manage);
    let out = adw::ButtonRow::builder().title("Sign out").css_classes(["destructive-action"]).build();
    {
        let (c, d) = (ctx.clone(), dialog.clone());
        out.connect_activated(move |_| {
            d.close();
            c.send(client::Command::LogOut);
        });
    }
    group.add(&out);
    page.add(&group);
    page
}
