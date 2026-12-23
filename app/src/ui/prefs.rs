//! Settings: appearance and themes, Steam Play (Proton), downloads and
//! library folders, Steam Cloud, and the account.

use crate::ctx::Rcx;
use crate::settings::ColorScheme;
use crate::theme;
use adw::prelude::*;
use client::compat;
use gtk::glib;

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

    // "Theme default", "System", then libadwaita's colors; or a custom one.
    let mut accent_names = vec!["Theme default", "System"];
    accent_names.extend(theme::ACCENTS.iter().map(|(n, _)| *n));
    let accent = adw::ComboRow::builder().title("Accent color").subtitle("Theme default uses the theme's own, or your desktop's").model(&gtk::StringList::new(&accent_names)).build();
    let custom = adw::EntryRow::builder().title("Custom accent (#rrggbb)").show_apply_button(true).build();
    let cur = ctx.settings.borrow().accent.clone();
    match cur.as_deref() {
        None => accent.set_selected(0),
        Some("system") => accent.set_selected(1),
        Some(hex) => match theme::ACCENTS.iter().position(|(_, h)| *h == hex) {
            Some(i) => accent.set_selected(i as u32 + 2),
            None => {
                accent.set_selected(0);
                custom.set_text(hex);
            }
        },
    }
    {
        let (c, custom) = (ctx.clone(), custom.clone());
        accent.connect_selected_notify(move |r| {
            let v = match r.selected() {
                0 => None,
                1 => Some("system".to_string()),
                i => theme::ACCENTS.get(i as usize - 2).map(|(_, h)| h.to_string()),
            };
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

    page.add(&tweaks_group(ctx));
    page.add(&millennium_group(ctx));

    let files = adw::PreferencesGroup::builder()
        .title("Your themes")
        .description("Themes are CSS files in the themes folder that set libadwaita's colors. Copy example.css there to start one, then reopen Settings to pick it.")
        .build();
    let open = adw::ActionRow::builder().title("Open the themes folder").activatable(true).build();
    open.add_suffix(&gtk::Image::from_icon_name("folder-open-symbolic"));
    open.connect_activated(|_| {
        let dir = theme::themes_dir();
        let _ = std::fs::create_dir_all(&dir);
        crate::util::open_folder(&dir);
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

/// Millennium-style tweaks: on/off ones as switches, the rest as choices.
fn tweaks_group(ctx: &Rcx) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title("Tweaks").description("The same tweaks as Millennium's Adwaita theme, where Rusted has something they apply to").build();
    for t in theme::TWEAKS {
        let cur = theme::tweak(&ctx.settings.borrow(), t.key).to_string();
        let key = t.key;
        let set = {
            let c = ctx.clone();
            move |v: &str| {
                let v = v.to_string();
                save_and_apply(&c, |s| {
                    s.tweaks.insert(key.to_string(), v);
                })
            }
        };
        if t.options.len() == 2 && t.options.contains(&"yes") && t.options.contains(&"no") {
            let row = adw::SwitchRow::builder().title(t.title).active(cur == "yes").build();
            if !t.subtitle.is_empty() {
                row.set_subtitle(t.subtitle);
            }
            row.connect_active_notify(move |r| set(if r.is_active() { "yes" } else { "no" }));
            group.add(&row);
        } else {
            let row = adw::ComboRow::builder().title(t.title).model(&gtk::StringList::new(t.options)).build();
            if !t.subtitle.is_empty() {
                row.set_subtitle(t.subtitle);
            }
            row.set_selected(t.options.iter().position(|o| *o == cur).unwrap_or(0) as u32);
            let opts = t.options;
            row.connect_selected_notify(move |r| {
                if let Some(v) = opts.get(r.selected() as usize) {
                    set(v);
                }
            });
            group.add(&row);
        }
    }
    group
}

/// Millennium: what's installed, what Rusted can use, and copying its settings.
fn millennium_group(ctx: &Rcx) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Millennium")
        .description("Millennium themes are made for the official client's web pages. Their color themes show up in the Theme list above, and their tweaks match the ones here; other styling can't carry over to Rusted's native interface.")
        .build();
    let themes = crate::millennium::themes();
    if themes.is_empty() {
        group.add(&adw::ActionRow::builder().title("No Millennium themes found").subtitle("Looked in the official Steam client's millennium/themes folder").build());
        return group;
    }
    for t in &themes {
        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&t.name)).build();
        if t.usable {
            let n = t.colors.len();
            row.set_subtitle(&format!("{n} color theme{} in the Theme list", if n == 1 { "" } else { "s" }));
            row.add_suffix(&gtk::Image::from_icon_name("object-select-symbolic"));
        } else {
            row.set_subtitle("Only styles Steam's web pages: nothing Rusted can use");
        }
        group.add(&row);
    }
    let import = adw::ButtonRow::builder().title("Use Millennium's current look").start_icon_name("document-import-symbolic").build();
    {
        let c = ctx.clone();
        import.connect_activated(move |b| {
            let mut s = c.settings.borrow().clone();
            match theme::import_millennium(&mut s) {
                Ok(what) => {
                    s.save();
                    theme::apply(&s);
                    *c.settings.borrow_mut() = s;
                    c.toast(&format!("Took Millennium's {what}. Reopen Settings to see them here."));
                    if let Some(d) = b.ancestor(adw::PreferencesDialog::static_type()).and_downcast::<adw::PreferencesDialog>() {
                        d.close();
                    }
                }
                Err(e) => c.toast(&e),
            }
        });
    }
    group.add(&import);
    group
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

    let pdb = adw::SwitchRow::builder()
        .title("Use ProtonDB's most used version")
        .subtitle("Looks a game up on protondb.com when you open its page, and prefers what most players there use over the default. A tool you force in a game's Properties always wins.")
        .active(cfg.protondb)
        .build();
    {
        let c = ctx.clone();
        pdb.connect_active_notify(move |r| {
            let mut cfg = compat::load();
            cfg.protondb = r.is_active();
            if let Err(e) = compat::save(&cfg) {
                c.toast(&format!("Couldn't save: {e}"));
            }
            for id in cfg.suggested.keys() {
                client::forget_launch_mode(*id);
            }
        });
    }
    group.add(&pdb);
    page.add(&group);

    let found = adw::PreferencesGroup::builder().title("Found on this computer").build();
    let umu = adw::ActionRow::builder().title("umu-launcher").build();
    if compat::linux_umu() {
        umu.set_subtitle("Installed: games run in the Steam Linux Runtime");
        umu.add_suffix(&gtk::Image::from_icon_name("object-select-symbolic"));
    } else {
        umu.set_subtitle("Optional, not installed: Proton runs directly. umu-launcher adds the Steam Linux Runtime; get it from github.com/Open-Wine-Components/umu-launcher.");
        umu.set_subtitle_lines(4);
        umu.add_suffix(&gtk::Image::from_icon_name("dialog-warning-symbolic"));
    }
    found.add(&umu);
    found.add(&ge_proton_row(ctx));
    let dll = adw::ActionRow::builder().title("Steam features in Windows games").subtitle_lines(4).build();
    match compat::windows_dll() {
        Some(_) => {
            dll.set_subtitle("Rusted's Windows steamclient is built: games get your account, achievements and cloud saves");
            dll.add_suffix(&gtk::Image::from_icon_name("object-select-symbolic"));
        }
        None => {
            dll.set_subtitle("Not built yet, so Windows games start without Steam features and many refuse to run. Build it with scripts/steamclient-win.sh.");
            dll.add_suffix(&gtk::Image::from_icon_name("dialog-warning-symbolic"));
        }
    }
    found.add(&dll);
    for r in &runners {
        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&r.name)).subtitle(glib::markup_escape_text(&r.wine.to_string_lossy())).build();
        found.add(&row);
    }
    if runners.is_empty() {
        found.add(&adw::ActionRow::builder().title("No Proton builds found").subtitle("Download GE-Proton above, or put a Proton build in ~/.local/share/Steam/compatibilitytools.d").subtitle_lines(3).build());
    }
    page.add(&found);
    page
}

/// "Download GE-Proton": fetch, check and unpack the latest build, with progress.
fn ge_proton_row(ctx: &Rcx) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title("GE-Proton")
        .subtitle(format!("Download the latest build (about 600 MB) into {}", crate::proton::target_dir().display()))
        .subtitle_lines(3)
        .build();
    let progress = gtk::ProgressBar::builder().valign(gtk::Align::Center).width_request(120).visible(false).build();
    let button = gtk::Button::builder().label("Download").valign(gtk::Align::Center).css_classes(["suggested-action"]).sensitive(!crate::proton::running()).build();
    row.add_suffix(&progress);
    row.add_suffix(&button);
    let c = ctx.clone();
    let (wr, wp) = (row.downgrade(), progress.downgrade());
    button.connect_clicked(move |b| {
        b.set_sensitive(false);
        let (tx, rx) = async_channel::unbounded();
        {
            let (wr, wp) = (wr.clone(), wp.clone());
            glib::spawn_future_local(async move {
                while let Ok(p) = rx.recv().await {
                    match p {
                        crate::proton::Progress::Status(s) => {
                            if let Some(r) = wr.upgrade() {
                                r.set_subtitle(&s);
                            }
                        }
                        crate::proton::Progress::Bytes { done, total } => {
                            if let Some(bar) = wp.upgrade() {
                                bar.set_visible(true);
                                bar.set_fraction(if total > 0 { done as f64 / total as f64 } else { 0.0 });
                            }
                            if let Some(r) = wr.upgrade() {
                                r.set_subtitle(&format!("Downloading: {} of {}", crate::util::bytes(done), crate::util::bytes(total)));
                            }
                        }
                    }
                }
            });
        }
        let (c, wr, wp, wb) = (c.clone(), wr.clone(), wp.clone(), b.downgrade());
        crate::rt::spawn(crate::proton::install(None, tx), move |r| {
            if let Some(bar) = wp.upgrade() {
                bar.set_visible(false);
            }
            if let Some(b) = wb.upgrade() {
                b.set_sensitive(true);
            }
            let msg = match &r {
                Ok(tag) => format!("{tag} is installed. Windows games can use it."),
                Err(e) => e.clone(),
            };
            if let Some(row) = wr.upgrade() {
                row.set_subtitle(&msg);
            }
            c.toast(&msg);
        });
    });
    row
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
        row.connect_activated(move |_| crate::util::open_folder(&p));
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
