//! One game's library page: art, Play / Install / Update / Stop, download
//! progress, how it runs on this system (native, Proton, official Steam),
//! achievements, and Properties (launch options, compatibility tool,
//! installed files).

use crate::ctx::{Rcx, Route};
use crate::{images, proton, protondb, rt, util};
use adw::prelude::*;
use client::compat::{self, Plan};
use client::{Command, Event, LaunchArgs};
use gtk::glib;
use model::{AppId, DownloadPhase, InstallState};
use std::rc::Rc;

struct Ui {
    play: gtk::Button,
    pause: gtk::Button,
    cancel: gtk::Button,
    progress: gtk::ProgressBar,
    status: gtk::Label,
    runs_with: gtk::Label,
    /// ProtonDB's pick, and a button to get that version when it isn't here.
    pdb: gtk::Box,
    pdb_text: gtk::Label,
    pdb_get: gtk::Button,
    /// That version is downloading: its progress is in `pdb_text`.
    pdb_busy: std::cell::Cell<bool>,
    playtime: gtk::Label,
    last: gtk::Label,
    size: gtk::Label,
    achv: gtk::Label,
    achv_list: gtk::ListBox,
    achv_group: adw::PreferencesGroup,
    menu: gtk::MenuButton,
}

pub fn build(ctx: &Rcx, id: AppId) -> adw::NavigationPage {
    let name = ctx.state.borrow().app_name(id).unwrap_or("Game").to_string();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);

    // ---- hero
    // Height comes from the theme (`.game-hero`, the "Game page header" tweak).
    let hero = gtk::Picture::builder().content_fit(gtk::ContentFit::Cover).can_shrink(true).css_classes(["game-hero"]).build();
    images::set_picture(&hero, vec![model::art::hero(id), model::art::header(id)]);
    let shade = gtk::Box::builder().css_classes(["game-hero-shade"]).build();
    let logo = gtk::Picture::builder().content_fit(gtk::ContentFit::ScaleDown).width_request(320).height_request(110).halign(gtk::Align::Start).can_shrink(true).build();
    let title = gtk::Label::builder().label(&name).css_classes(["game-hero-title"]).xalign(0.0).wrap(true).build();
    let title_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::End).halign(gtk::Align::Start).margin_start(24).margin_bottom(18).build();
    title_box.append(&logo);
    title_box.append(&title);
    {
        let (wl, wt) = (logo.downgrade(), title.downgrade());
        images::load(&model::art::logo(id), move |t| {
            if let (Some(l), Some(ti)) = (wl.upgrade(), wt.upgrade()) {
                l.add_css_class("fade-in");
                l.set_visible(t.is_some());
                ti.set_visible(t.is_none());
                l.set_paintable(t.as_ref());
            }
        });
    }
    let hero_overlay = gtk::Overlay::builder().child(&hero).build();
    hero_overlay.add_overlay(&shade);
    // "Game page layout" tweak: the artwork with the title on it first, or
    // the title and Play bar first with the artwork under them.
    let header_first = crate::theme::tweak(&ctx.settings.borrow(), "Game details layout") == "Header first";
    if header_first {
        title.remove_css_class("game-hero-title");
        title.add_css_class("title-1");
        title_box.set_margin_start(0);
        title_box.set_margin_bottom(0);
        title_box.set_margin_top(18);
        shade.set_visible(false);
    } else {
        hero_overlay.add_overlay(&title_box);
        root.append(&hero_overlay);
    }

    // ---- action bar
    let play = gtk::Button::builder().label("Play").css_classes(["pill", "suggested-action"]).width_request(140).build();
    let pause = gtk::Button::builder().icon_name("media-playback-pause-symbolic").tooltip_text("Pause").visible(false).css_classes(["circular"]).build();
    let cancel = gtk::Button::builder().icon_name("process-stop-symbolic").tooltip_text("Cancel download").visible(false).css_classes(["circular"]).build();
    let status = gtk::Label::builder().xalign(0.0).css_classes(["dim-label"]).ellipsize(gtk::pango::EllipsizeMode::End).build();
    let progress = gtk::ProgressBar::builder().visible(false).valign(gtk::Align::Center).hexpand(true).build();
    let store_btn = gtk::Button::builder().label("Store page").css_classes(["flat"]).build();
    let menu = gtk::MenuButton::builder().icon_name("emblem-system-symbolic").tooltip_text("Manage").css_classes(["flat"]).build();
    let status_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).hexpand(true).valign(gtk::Align::Center).build();
    status_box.append(&status);
    status_box.append(&progress);
    let bar = gtk::Box::builder().spacing(12).margin_top(12).margin_bottom(12).build();
    bar.append(&play);
    bar.append(&pause);
    bar.append(&cancel);
    bar.append(&status_box);
    bar.append(&store_btn);
    bar.append(&menu);

    // ---- stats
    let stat = |caption: &str| {
        let v = gtk::Label::builder().xalign(0.0).css_classes(["heading"]).build();
        let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).css_classes(["card"]).hexpand(true).build();
        b.set_margin_top(0);
        let inner = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).margin_top(10).margin_bottom(10).margin_start(14).margin_end(14).build();
        inner.append(&gtk::Label::builder().label(caption).xalign(0.0).css_classes(["caption", "dim-label"]).build());
        inner.append(&v);
        b.append(&inner);
        (b, v)
    };
    let (playtime_card, playtime) = stat("Play time");
    let (last_card, last) = stat("Last played");
    let (size_card, size) = stat("Size on disk");
    let (achv_card, achv) = stat("Achievements");
    let stats = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).min_children_per_line(2).max_children_per_line(4).column_spacing(8).row_spacing(8).homogeneous(true).build();
    for c in [&playtime_card, &last_card, &size_card, &achv_card] {
        stats.append(c);
    }
    let runs_with = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["dim-label"]).margin_top(12).build();
    let pdb = gtk::Box::builder().spacing(12).margin_top(4).visible(false).build();
    let pdb_text = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["dim-label"]).build();
    let pdb_get = gtk::Button::builder().valign(gtk::Align::Center).build();
    pdb.append(&pdb_text);
    pdb.append(&pdb_get);

    let achv_group = adw::PreferencesGroup::builder().title("Achievements").margin_top(18).visible(false).build();
    let achv_list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    achv_group.add(&achv_list);

    let body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["rise-in"]).build();
    if header_first {
        let top = gtk::Box::new(gtk::Orientation::Vertical, 0);
        top.append(&title_box);
        top.append(&bar);
        root.append(&util::clamp(&top, 1000));
        root.append(&hero_overlay);
        stats.set_margin_top(12);
    } else {
        body.append(&bar);
    }
    body.append(&stats);
    body.append(&runs_with);
    body.append(&pdb);
    body.append(&achv_group);
    root.append(&util::clamp(&body, 1000));

    let page = super::nav_page(&name, &util::scrolled(&root));
    page.set_tag(Some(&format!("game-{id}")));

    let ui = std::rc::Rc::new(Ui { play, pause, cancel, progress, status, runs_with, playtime, last, size, achv, achv_list, achv_group, menu, pdb, pdb_text, pdb_get, pdb_busy: Default::default() });
    build_menu(ctx, id, &ui, &page);
    refresh(ctx, id, &ui);

    {
        let (c, ui) = (ctx.clone(), ui.clone());
        let p = page.clone();
        ui.clone().play.connect_clicked(move |_| primary(&c, id, &p, &ui));
    }
    {
        let c = ctx.clone();
        ui.pause.connect_clicked(move |_| {
            let paused = c.state.borrow().downloads.get(&id).is_some_and(|d| d.paused);
            c.send(if paused { Command::ResumeDownload { app_id: id } } else { Command::PauseDownload { app_id: id } });
        });
    }
    {
        let c = ctx.clone();
        ui.cancel.connect_clicked(move |_| c.send(Command::CancelDownload { app_id: id }));
    }
    {
        let (c, wui) = (ctx.clone(), Rc::downgrade(&ui));
        ui.pdb_get.connect_clicked(move |_| {
            if let (Some(ui), Some(p)) = (wui.upgrade(), protondb::pick(id)) {
                get_proton(&c, id, &p.version, &ui);
            }
        });
    }
    {
        let c = ctx.clone();
        store_btn.connect_clicked(move |_| c.go(Route::StoreApp(id)));
    }

    // Achievements and playtime.
    if ctx.state.borrow().phase == client::state::Phase::LoggedIn {
        let lang = ctx.settings.borrow().language.clone();
        ctx.send(Command::LoadAchievements { app_id: id, language: lang });
        let me = ctx.state.borrow().steam_id;
        if !ctx.state.borrow().player_games.contains_key(&me) {
            ctx.send(Command::LoadPlayerGames { steam_id: me, language: ctx.settings.borrow().language.clone() });
        }
    }

    {
        let c = ctx.clone();
        let ui = ui.clone();
        ctx.listen_for(&page, move |_, e| {
            let mine = match e {
                Event::Download(d) => d.app_id == id,
                Event::DownloadFinished { app_id, .. } | Event::GameStarted { app_id } | Event::GameStopped { app_id } | Event::LaunchMode { app_id, .. } | Event::FirstTimeSetup { app_id, .. } | Event::VerifyFinished { app_id, .. } | Event::CloudSyncing { app_id } | Event::DownloadStopped { app_id } => *app_id == id,
                Event::Achievements { app_id, .. } => *app_id == id,
                Event::CloudReport { report, .. } => report.app_id == id,
                Event::DownloadQueue(_) | Event::PlayerGames { .. } | Event::Apps(_) => true,
                _ => false,
            };
            if mine {
                refresh(&c, id, &ui);
            }
        });
    }
    page
}

fn installed(ctx: &Rcx, id: AppId) -> Option<model::InstalledGame> {
    ctx.local.borrow().games.iter().find(|g| g.app_id == id).cloned()
}

fn refresh(ctx: &Rcx, id: AppId, ui: &Rc<Ui>) {
    let game = installed(ctx, id);
    let st = ctx.state.borrow();
    let dl = st.downloads.get(&id).filter(|d| !matches!(d.phase, DownloadPhase::Done | DownloadPhase::Failed)).cloned();
    let queued = st.download_queue.contains(&id);
    let playing = st.playing == Some(id);
    let setup = st.first_time_setup.get(&id).cloned();
    let failed = st.downloads.get(&id).filter(|d| d.phase == DownloadPhase::Failed).and_then(|d| d.error.clone());

    ui.play.remove_css_class("destructive-action");
    ui.play.add_css_class("suggested-action");
    ui.play.set_sensitive(true);
    ui.pause.set_visible(false);
    ui.cancel.set_visible(false);
    ui.progress.set_visible(false);
    let mut status = String::new();

    if playing {
        ui.play.set_label("Stop");
        ui.play.remove_css_class("suggested-action");
        ui.play.add_css_class("destructive-action");
        status = "Running".into();
    } else if st.cloud_syncing.contains(&id) {
        ui.play.set_label("Syncing…");
        ui.play.set_sensitive(false);
        status = "Syncing saves with Steam Cloud".into();
    } else if let Some((done, total, what)) = setup.filter(|s| s.1 > 0) {
        ui.play.set_label("Setting up…");
        ui.play.set_sensitive(false);
        status = format!("First-time setup {}/{}: {what}", done + 1, total);
        ui.progress.set_visible(true);
        ui.progress.set_fraction(done as f64 / total.max(1) as f64);
    } else if let Some(d) = dl {
        ui.play.set_label(if d.paused { "Paused" } else { "Downloading" });
        ui.play.set_sensitive(false);
        ui.pause.set_visible(true);
        ui.cancel.set_visible(true);
        ui.pause.set_icon_name(if d.paused { "media-playback-start-symbolic" } else { "media-playback-pause-symbolic" });
        ui.pause.set_tooltip_text(Some(if d.paused { "Resume" } else { "Pause" }));
        ui.progress.set_visible(true);
        let frac = if d.download_total > 0 { d.downloaded as f64 / d.download_total as f64 } else { 0.0 };
        ui.progress.set_fraction(frac.clamp(0.0, 1.0));
        status = match d.phase {
            DownloadPhase::Queued => "Queued".into(),
            DownloadPhase::Preparing => "Preparing…".into(),
            DownloadPhase::Checking => "Checking existing files…".into(),
            DownloadPhase::Verifying => "Verifying files…".into(),
            DownloadPhase::Finishing => "Finishing…".into(),
            _ => format!("{} of {} · {}/s", util::bytes(d.downloaded), util::bytes(d.download_total), util::bytes(d.speed)),
        };
    } else if queued {
        ui.play.set_label("Queued");
        ui.play.set_sensitive(false);
        ui.cancel.set_visible(true);
        status = "Waiting in the download queue".into();
    } else if let Some(g) = &game {
        match g.state {
            InstallState::UpdateRequired => {
                ui.play.set_label("Update");
                status = "An update is available".into();
            }
            _ => ui.play.set_label("Play"),
        }
    } else {
        ui.play.set_label("Install");
        if let Some(e) = failed {
            status = format!("Last download failed: {e}");
        }
    }
    ui.status.set_label(&status);

    // Numbers.
    let me = st.steam_id;
    let pg = st.player_games.get(&me).and_then(|r| r.as_ref().ok()).and_then(|l| l.iter().find(|p| p.app_id == id).cloned());
    let minutes = game.as_ref().and_then(|g| g.playtime_minutes).or(pg.as_ref().map(|p| p.playtime_minutes)).unwrap_or(0);
    ui.playtime.set_label(&util::playtime(minutes));
    let last = game.as_ref().and_then(|g| g.last_played).or(pg.as_ref().and_then(|p| p.last_played)).unwrap_or(0);
    ui.last.set_label(&util::ago(last));
    ui.size.set_label(&game.as_ref().map(|g| util::bytes(g.size_on_disk)).unwrap_or_else(|| "Not installed".into()));
    match st.achievement_list.get(&id) {
        Some(Ok(list)) if !list.is_empty() => {
            let got = list.iter().filter(|a| a.unlocked).count();
            ui.achv.set_label(&format!("{got} / {}", list.len()));
            if ui.achv_list.first_child().is_none() {
                fill_achievements(&ui.achv_list, list);
            }
            ui.achv_group.set_visible(true);
        }
        Some(Ok(_)) => ui.achv.set_label("None"),
        Some(Err(_)) => ui.achv.set_label("Unavailable"),
        None => ui.achv.set_label("…"),
    }

    // How it runs here.
    let app = st.apps.as_ref().and_then(|a| a.get(&id)).cloned();
    drop(st);
    if let Some(app) = &app {
        show_protondb(ctx, id, app, game.as_ref(), ui);
    }
    let runs = match (&app, &game) {
        (Some(app), Some(g)) => match client::launch_mode_cached(app, &g.install_dir) {
            client::LaunchMode::Compat { runner, .. } => format!("Runs with {runner}{}", if compat::linux_umu() { " through umu-launcher" } else { "" }),
            client::LaunchMode::OfficialSteam { anti_cheat } => format!("Runs through the official Steam client ({anti_cheat})"),
            client::LaunchMode::NoSteam { reason } => format!("Native version · {reason}"),
            client::LaunchMode::SteamInRust => "Native version with Steam features".into(),
            client::LaunchMode::Unsupported { reason } | client::LaunchMode::AntiCheatOnMac { anti_cheat: reason } => format!("Can't start here: {reason}"),
        },
        (Some(app), None) => plan_text(app).1,
        _ => String::new(),
    };
    ui.runs_with.set_label(&runs);
}

/// ProtonDB's pick: ask for it, use it, and offer to get that version.
fn show_protondb(ctx: &Rcx, id: AppId, app: &model::OwnedApp, game: Option<&model::InstalledGame>, ui: &Rc<Ui>) {
    if ui.pdb_busy.get() {
        return;
    }
    let cfg = compat::load();
    // Only for games Proton runs here, with no tool forced.
    let wanted = compat::SUPPORTED
        && cfg.protondb
        && !cfg.games.contains_key(&id)
        && match game {
            Some(g) => compat::platform_of(app, &g.install_dir).as_deref() == Some("windows") && !matches!(client::launch_mode_cached(app, &g.install_dir), client::LaunchMode::OfficialSteam { .. }),
            None => plan_text(app).0 == "windows",
        };
    let pick = if wanted { protondb::pick(id) } else { None };
    ui.pdb.set_visible(pick.is_some());
    match pick {
        Some(p) => {
            let here = protondb::apply(id, &p);
            ui.pdb_text.set_label(&p.summary());
            ui.pdb_get.set_label(&format!("Get {}", p.version.name()));
            ui.pdb_get.set_visible(!here);
        }
        None if wanted => {
            let (c, wui) = (ctx.clone(), Rc::downgrade(ui));
            protondb::look_up(id, move || {
                if let Some(ui) = wui.upgrade() {
                    refresh(&c, id, &ui);
                }
            });
        }
        None => {}
    }
}

/// Download the Proton version ProtonDB's players use: GE-Proton from its
/// releases, Valve's as the Steam tool it is.
fn get_proton(ctx: &Rcx, id: AppId, version: &protondb::Version, ui: &Rc<Ui>) {
    let protondb::Version::Ge(tag) = version else {
        let tool = {
            let st = ctx.state.borrow();
            let queued = |t: &AppId| st.download_queue.contains(t) || st.downloads.get(t).is_some_and(|d| !matches!(d.phase, DownloadPhase::Done | DownloadPhase::Failed));
            let tool = st.apps.as_ref().and_then(|a| a.values().find(|a| version.is_app(&a.name)).map(|a| a.app_id));
            tool.map(|t| (t, queued(&t)))
        };
        match tool {
            Some((_, true)) => ctx.toast(&format!("{} is already downloading", version.name())),
            Some((tool, false)) => queue_install(ctx, tool, String::new()),
            None => ctx.toast(&format!("{} isn't in your Steam library's tools", version.name())),
        }
        return;
    };
    if ui.pdb_busy.replace(true) {
        return;
    }
    ui.pdb.set_visible(true);
    ui.pdb_get.set_visible(false);
    let (tx, rx) = async_channel::unbounded();
    let (wui, name) = (Rc::downgrade(ui), tag.clone());
    glib::spawn_future_local(async move {
        while let Ok(p) = rx.recv().await {
            let Some(ui) = wui.upgrade() else { break };
            ui.pdb_text.set_label(&match p {
                proton::Progress::Status(s) => s,
                proton::Progress::Bytes { done, total } => format!("Downloading {name}: {} of {}", util::bytes(done), util::bytes(total)),
            });
        }
    });
    let (c, wui) = (ctx.clone(), Rc::downgrade(ui));
    rt::spawn(proton::install(Some(tag.clone()), tx), move |r| {
        match r {
            Ok(tag) => c.toast(&format!("{tag} is installed")),
            Err(e) => c.toast(&e),
        }
        if let Some(ui) = wui.upgrade() {
            ui.pdb_busy.set(false);
            refresh(&c, id, &ui);
        }
    });
}

/// What would be installed, as (`os` for the request, words for the player).
fn plan_text(app: &model::OwnedApp) -> (String, String) {
    let cfg = compat::load();
    let runners = compat::runners();
    match compat::plan(app, &cfg, &runners) {
        Plan::Windows { runner } => ("windows".into(), format!("Windows version, runs with {}", runner.name)),
        Plan::AntiCheat(n) => (String::new(), format!("Uses {n}: can't run on this system")),
        Plan::NoRunner if app.runs_on("windows") && !app.runs_on_this_os() => (
            "windows".into(),
            "Windows version. Install umu-launcher or a Proton build (GE-Proton, Proton Experimental) to play it.".into(),
        ),
        _ if app.runs_on_this_os() => (String::new(), format!("Native {} version", pretty_os())),
        _ => (String::new(), "No version for this system".into()),
    }
}

fn pretty_os() -> &'static str {
    match model::THIS_OS {
        "linux" => "Linux",
        "macos" => "macOS",
        _ => "Windows",
    }
}

/// Steam Cloud's answer: say what went wrong, and let the player choose when
/// a save changed both here and in the cloud (a launch waits for that).
pub fn cloud_report(ctx: &Rcx, window: &impl IsA<gtk::Widget>, report: &model::CloudReport, held: Option<LaunchArgs>) {
    let id = report.app_id;
    let name = ctx.state.borrow().app_name(id).unwrap_or("The game").to_string();
    if report.conflicts.is_empty() {
        if let Some((_, why)) = report.errors.first() {
            ctx.toast(&format!("{name}: saves couldn't be synced with Steam Cloud: {why}"));
        }
        return;
    }
    let Some(game) = installed(ctx, id) else { return };
    let local = report.conflicts.iter().map(|c| c.local_time).max().unwrap_or(0);
    let cloud = report.conflicts.iter().map(|c| c.cloud_time).max().unwrap_or(0);
    let wait = if held.is_some() { "The game starts once you choose." } else { "Nothing was changed yet." };
    let body = format!(
        "{name} has different saves on this computer and in Steam Cloud.\n\nThis computer: changed {}\nSteam Cloud: changed {}\n\n{wait} The save you don't choose gets replaced.",
        util::ago(local),
        util::ago(cloud)
    );
    let d = adw::AlertDialog::new(Some("Which save do you want?"), Some(&body));
    d.add_responses(&[("cancel", "Decide later"), ("local", "Use this computer's"), ("cloud", "Use Steam Cloud's")]);
    d.set_close_response("cancel");
    let c = ctx.clone();
    let names: Vec<String> = report.conflicts.iter().map(|x| x.name.clone()).collect();
    d.connect_response(None, move |_, r| {
        let (keep_local, keep_cloud) = match r {
            "local" => (names.clone(), Vec::new()),
            "cloud" => (Vec::new(), names.clone()),
            _ => return,
        };
        c.send(Command::CloudSync { app_id: id, install_dir: game.install_dir.clone(), mode: client::cloud::Mode::Sync, keep_local, keep_cloud, then_launch: held.clone() });
    });
    d.present(Some(window));
}

fn fill_achievements(list: &gtk::ListBox, items: &[model::Achievement]) {
    let mut items: Vec<&model::Achievement> = items.iter().collect();
    items.sort_by_key(|a| (!a.unlocked, std::cmp::Reverse(a.unlock_time)));
    for a in items {
        let desc = if a.hidden && !a.unlocked && a.description.is_empty() { "Hidden achievement".to_string() } else { a.description.clone() };
        let sub = if a.unlocked { format!("{desc}\nUnlocked {}", util::ago(a.unlock_time)) } else { format!("{desc}\n{:.1}% of players have this", a.global_percent) };
        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&a.name)).subtitle(glib::markup_escape_text(&sub)).subtitle_lines(3).build();
        let pic = gtk::Picture::builder().width_request(48).height_request(48).content_fit(gtk::ContentFit::Contain).build();
        if !a.unlocked {
            pic.set_opacity(0.6);
        }
        let icon = if a.unlocked || a.icon_gray.is_empty() { a.icon.clone() } else { a.icon_gray.clone() };
        images::set_picture(&pic, vec![icon]);
        row.add_prefix(&pic);
        list.append(&row);
    }
}

/// The big button: Play, Stop, Update or Install.
fn primary(ctx: &Rcx, id: AppId, page: &adw::NavigationPage, ui: &Rc<Ui>) {
    let playing = ctx.state.borrow().playing == Some(id);
    if playing {
        ctx.send(Command::StopGame { app_id: id });
        return;
    }
    match installed(ctx, id) {
        Some(g) => {
            if g.state != InstallState::UpdateRequired && !steam_in_the_way(ctx, id, &g) {
                ui.status.set_label("Starting…");
            }
            start(ctx, id);
        }
        None => confirm_install(ctx, id, page, ui),
    }
}

/// Play an installed game, or update it first when it needs that. False when
/// it isn't installed.
pub fn start(ctx: &Rcx, id: AppId) -> bool {
    match installed(ctx, id) {
        Some(g) if g.state == InstallState::UpdateRequired => queue_install(ctx, id, String::new()),
        Some(g) => launch(ctx, &g, LaunchArgs::default()),
        None => return false,
    }
    true
}

/// Is the official client open while this game would run without it?
fn steam_in_the_way(ctx: &Rcx, id: AppId, game: &model::InstalledGame) -> bool {
    let official = ctx.state.borrow().apps.as_ref().and_then(|a| a.get(&id)).is_some_and(|a| matches!(client::launch_mode_cached(a, &game.install_dir), client::LaunchMode::OfficialSteam { .. }));
    !official && client::official_steam_open()
}

/// Start a game. With the official client open, ask to close that first:
/// Steam would sign one of the two out.
pub fn launch(ctx: &Rcx, game: &model::InstalledGame, args: LaunchArgs) {
    let id = game.app_id;
    let go = Command::Launch { app_id: id, install_dir: game.install_dir.clone(), args: args.clone() };
    if !steam_in_the_way(ctx, id, game) {
        ctx.send(go);
        return;
    }
    let d = adw::AlertDialog::new(
        Some("Close Steam first"),
        Some("The official Steam client is open. While a game runs, Steam signs one of the two out if they use the same account, and both could sync the same saves.\n\nExit Steam from its own menu (Steam → Exit; closing its window can leave it running), then play."),
    );
    d.add_responses(&[("cancel", "Cancel"), ("anyway", "Play anyway"), ("retry", "I closed it")]);
    d.set_response_appearance("retry", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("retry"));
    let (c, game) = (ctx.clone(), game.clone());
    d.connect_response(None, move |_, r| match r {
        // Asks again if it's still there.
        "retry" => launch(&c, &game, args.clone()),
        "anyway" => c.send(go.clone()),
        _ => {}
    });
    d.present(ctx.dialog_parent().as_ref());
}

fn confirm_install(ctx: &Rcx, id: AppId, page: &adw::NavigationPage, ui: &Rc<Ui>) {
    let Some(app) = ctx.state.borrow().apps.as_ref().and_then(|a| a.get(&id)).cloned() else {
        ctx.toast("The library is still loading, try again in a moment");
        return;
    };
    let (os, what) = plan_text(&app);
    let (_, library) = ctx.install_target();
    // ProtonDB's pick comes along when it isn't here yet (the row shows only when it applies).
    let missing = protondb::pick(id).filter(|_| ui.pdb.is_visible() && !ui.pdb_busy.get()).map(|p| p.version).filter(|v| v.installed().is_none());
    let extra = missing.as_ref().map(|v| format!("\n\nAlso downloads {}, which most players on ProtonDB use for it.", v.name())).unwrap_or_default();
    let body = format!("{what}{extra}\n\nInstall into {}", library.display());
    let d = adw::AlertDialog::new(Some(&format!("Install {}?", app.name)), Some(&body));
    d.add_responses(&[("cancel", "Cancel"), ("install", "Install")]);
    d.set_response_appearance("install", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("install"));
    let (c, ui) = (ctx.clone(), ui.clone());
    d.connect_response(Some("install"), move |_, _| {
        // First in the queue, so it's there when the game is.
        if let Some(v) = &missing {
            get_proton(&c, id, v, &ui);
        }
        queue_install(&c, id, os.clone());
    });
    d.present(Some(page));
}

/// Put a game in the download queue (a new install or an update).
pub fn queue_install(ctx: &Rcx, id: AppId, os: String) {
    let (steam_root, library) = ctx.install_target();
    if let Err(e) = std::fs::create_dir_all(library.join("steamapps")) {
        ctx.toast(&format!("Can't use {}: {e}", library.display()));
        return;
    }
    let language = ctx.settings.borrow().language.clone();
    ctx.send(Command::Install(client::download::InstallRequest {
        app_id: id,
        library,
        steam_root,
        branch: "public".into(),
        language,
        skip_dlc: Vec::new(),
        add_dlc: Vec::new(),
        os,
        auto: false,
    }));
    ctx.toast("Added to downloads");
}

fn build_menu(ctx: &Rcx, id: AppId, ui: &std::rc::Rc<Ui>, page: &adw::NavigationPage) {
    let pop = gtk::Popover::new();
    let list = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).build();
    let item = |label: &str| gtk::Button::builder().label(label).css_classes(["flat"]).build();
    let props = item("Properties…");
    let verify = item("Verify game files");
    let folder = item("Browse local files");
    let uninstall = item("Uninstall…");
    uninstall.add_css_class("error");
    for b in [&props, &verify, &folder, &uninstall] {
        b.child().and_downcast::<gtk::Label>().inspect(|l| l.set_xalign(0.0));
        list.append(b);
    }
    pop.set_child(Some(&list));
    ui.menu.set_popover(Some(&pop));
    {
        let (c, p, pop2) = (ctx.clone(), page.clone(), pop.clone());
        props.connect_clicked(move |_| {
            pop2.popdown();
            properties(&c, id, &p);
        });
    }
    {
        let (c, pop2) = (ctx.clone(), pop.clone());
        verify.connect_clicked(move |_| {
            pop2.popdown();
            match installed(&c, id) {
                Some(game) => {
                    let steam_root = c.install_target().0;
                    c.send(Command::VerifyGame { game, steam_root });
                    c.toast("Verifying files: see Downloads");
                }
                None => c.toast("Not installed"),
            }
        });
    }
    {
        let (c, pop2) = (ctx.clone(), pop.clone());
        folder.connect_clicked(move |_| {
            pop2.popdown();
            if let Some(g) = installed(&c, id) {
                crate::util::open_folder(&g.install_dir);
            }
        });
    }
    {
        let (c, p, pop2, ui) = (ctx.clone(), page.clone(), pop.clone(), ui.clone());
        uninstall.connect_clicked(move |_| {
            pop2.popdown();
            let Some(g) = installed(&c, id) else { return };
            let d = adw::AlertDialog::new(Some(&format!("Uninstall {}?", g.name)), Some(&format!("This deletes {} from {}. Your saves in Steam Cloud stay.", util::bytes(g.size_on_disk), g.install_dir.display())));
            d.add_responses(&[("cancel", "Cancel"), ("uninstall", "Uninstall")]);
            d.set_response_appearance("uninstall", adw::ResponseAppearance::Destructive);
            let (c2, ui2) = (c.clone(), ui.clone());
            d.connect_response(Some("uninstall"), move |_, _| {
                let (c3, ui3, g2) = (c2.clone(), ui2.clone(), g.clone());
                rt::blocking(move || local::manage::uninstall(&g2), move |r| {
                    match r {
                        Ok(()) => c3.toast("Uninstalled"),
                        Err(e) => c3.toast(&format!("Couldn't uninstall: {e}")),
                    }
                    c3.reload_local();
                    refresh(&c3, id, &ui3);
                });
            });
            d.present(Some(&p));
        });
    }
}

fn properties(ctx: &Rcx, id: AppId, parent: &adw::NavigationPage) {
    let name = ctx.state.borrow().app_name(id).unwrap_or("Game").to_string();
    let dialog = adw::PreferencesDialog::builder().title(format!("{name} Properties")).build();

    // General: launch options.
    let general = adw::PreferencesPage::builder().title("General").icon_name("emblem-system-symbolic").build();
    let launch = adw::PreferencesGroup::builder()
        .title("Launch options")
        .description("Like Steam: arguments for the game, or VAR=value wrapper %command% -args (for example gamemoderun mangohud %command% -novid).")
        .build();
    let opts = adw::EntryRow::builder().title("Launch options").show_apply_button(true).build();
    opts.set_text(compat::load().launch_options.get(&id).map(String::as_str).unwrap_or(""));
    {
        let c = ctx.clone();
        opts.connect_apply(move |e| {
            let mut cfg = compat::load();
            let v = e.text().trim().to_string();
            if v.is_empty() {
                cfg.launch_options.remove(&id);
            } else {
                cfg.launch_options.insert(id, v);
            }
            match compat::save(&cfg) {
                Ok(()) => c.toast("Launch options saved"),
                Err(err) => c.toast(&format!("Couldn't save: {err}")),
            }
        });
    }
    launch.add(&opts);
    general.add(&launch);
    dialog.add(&general);

    // Compatibility (Steam Play).
    if compat::SUPPORTED {
        let page = adw::PreferencesPage::builder().title("Compatibility").icon_name("applications-games-symbolic").build();
        let group = adw::PreferencesGroup::builder()
            .title("Steam Play")
            .description("Force the Windows version of this game to run with a compatibility tool. Takes effect from the next install or update.")
            .build();
        let runners = compat::runners();
        let force = adw::SwitchRow::builder().title("Force a specific compatibility tool").build();
        let names: Vec<&str> = runners.iter().map(|r| r.name.as_str()).collect();
        let combo = adw::ComboRow::builder().title("Compatibility tool").model(&gtk::StringList::new(&names)).build();
        let cfg = compat::load();
        let current = cfg.games.get(&id).cloned();
        force.set_active(current.is_some());
        combo.set_sensitive(current.is_some());
        if let Some(i) = current.and_then(|cur| runners.iter().position(|r| r.id == cur)) {
            combo.set_selected(i as u32);
        }
        let save = {
            let (force, combo, runners, c) = (force.clone(), combo.clone(), runners.clone(), ctx.clone());
            move || {
                let mut cfg = compat::load();
                combo.set_sensitive(force.is_active());
                match runners.get(combo.selected() as usize).filter(|_| force.is_active()) {
                    Some(r) => cfg.games.insert(id, r.id.clone()),
                    None => cfg.games.remove(&id),
                };
                if let Err(e) = compat::save(&cfg) {
                    c.toast(&format!("Couldn't save: {e}"));
                }
            }
        };
        let s2 = save.clone();
        force.connect_active_notify(move |_| s2());
        combo.connect_selected_notify(move |_| save());
        if runners.is_empty() {
            force.set_sensitive(false);
            force.set_subtitle("No Proton builds or umu-launcher found");
        }
        group.add(&force);
        group.add(&combo);
        page.add(&group);
        dialog.add(&page);
    }

    // Installed files.
    if let Some(g) = installed(ctx, id) {
        let page = adw::PreferencesPage::builder().title("Installed Files").icon_name("folder-symbolic").build();
        let group = adw::PreferencesGroup::new();
        let loc = adw::ActionRow::builder().title("Location").subtitle(glib::markup_escape_text(&g.install_dir.to_string_lossy())).activatable(true).build();
        loc.add_suffix(&gtk::Image::from_icon_name("folder-open-symbolic"));
        let dir = g.install_dir.clone();
        loc.connect_activated(move |_| crate::util::open_folder(&dir));
        group.add(&loc);
        group.add(&adw::ActionRow::builder().title("Size on disk").subtitle(util::bytes(g.size_on_disk)).build());
        let (build, branch) = local::manage::installed_build(&g);
        group.add(&adw::ActionRow::builder().title("Build").subtitle(format!("{build} ({})", if branch.is_empty() { "public" } else { &branch })).build());
        if let Some(prefix) = client::compat::installed_prefix(&ctx.state.borrow().apps.as_ref().and_then(|a| a.get(&id)).cloned().unwrap_or_default(), &g.install_dir) {
            let row = adw::ActionRow::builder().title("Proton prefix").subtitle(glib::markup_escape_text(&prefix.to_string_lossy())).activatable(true).build();
            row.add_suffix(&gtk::Image::from_icon_name("folder-open-symbolic"));
            row.connect_activated(move |_| crate::util::open_folder(&prefix));
            group.add(&row);
        }
        page.add(&group);
        dialog.add(&page);
    }
    dialog.present(Some(parent));
}
