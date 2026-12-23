//! The library: every owned game as a capsule grid, with search, filters,
//! Steam collections and sorting. A game opens its own page.

use crate::ctx::{Debounce, Rcx};
use crate::images;
use adw::prelude::*;
use client::{Command, Event};
use gtk::{gio, glib};
use model::{AppId, InstallState};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// The badges of the capsules on screen.
type Badges = Rc<RefCell<HashMap<AppId, glib::WeakRef<gtk::Label>>>>;

pub struct Library {
    pub nav: adw::NavigationView,
    ctx: Rcx,
}

/// What a capsule shows besides its art.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Badge {
    None,
    Installed,
    Update,
    Downloading,
    Playing,
}

impl Library {
    pub fn open_game(&self, id: AppId) {
        // Already showing it: stay.
        if self.nav.visible_page().and_then(|p| p.tag()).as_deref() == Some(&format!("game-{id}")) {
            return;
        }
        self.nav.pop_to_tag("library");
        self.nav.push(&super::game::build(&self.ctx, id));
    }
}

#[derive(Default)]
struct Filters {
    text: String,
    show: u32,
    collection: Option<HashSet<AppId>>,
    sort: u32,
}

pub fn build(ctx: &Rcx) -> Rc<Library> {
    let nav = adw::NavigationView::new();
    let lib = Rc::new(Library { nav: nav.clone(), ctx: ctx.clone() });

    let model = gio::ListStore::new::<glib::BoxedAnyObject>();
    let filters: Rc<RefCell<Filters>> = Rc::new(RefCell::new(Filters { show: if ctx.settings.borrow().installed_only { 1 } else { 0 }, ..Default::default() }));
    let collections: Rc<RefCell<Vec<model::SteamCollection>>> = Rc::default();

    // ------- toolbar
    let search = gtk::SearchEntry::builder().placeholder_text("Search your games").hexpand(true).build();
    let show = gtk::DropDown::from_strings(&["All games", "Installed", "Not installed", "Tools"]);
    show.set_selected(filters.borrow().show);
    show.set_tooltip_text(Some("Show"));
    let collection = gtk::DropDown::from_strings(&["All collections"]);
    collection.set_tooltip_text(Some("Collection"));
    let sort = gtk::DropDown::from_strings(&["Name", "Recently played", "Playtime", "Size on disk"]);
    sort.set_tooltip_text(Some("Sort by"));
    let count = gtk::Label::builder().css_classes(["dim-label", "caption"]).build();
    let bar = gtk::Box::builder().spacing(8).margin_start(12).margin_end(12).margin_top(8).margin_bottom(8).build();
    bar.append(&search);
    bar.append(&show);
    bar.append(&collection);
    bar.append(&sort);
    bar.append(&count);

    // ------- grid
    let filter = gtk::CustomFilter::new({
        let (ctx, filters) = (ctx.clone(), filters.clone());
        move |o| {
            let id = *o.downcast_ref::<glib::BoxedAnyObject>().expect("item").borrow::<AppId>();
            keep(&ctx, &filters.borrow(), id)
        }
    });
    let sorter = gtk::CustomSorter::new({
        let (ctx, filters) = (ctx.clone(), filters.clone());
        move |a, b| {
            let a = *a.downcast_ref::<glib::BoxedAnyObject>().expect("item").borrow::<AppId>();
            let b = *b.downcast_ref::<glib::BoxedAnyObject>().expect("item").borrow::<AppId>();
            order(&ctx, filters.borrow().sort, a, b).into()
        }
    });
    let filtered = gtk::FilterListModel::new(Some(model.clone()), Some(filter.clone()));
    let sorted = gtk::SortListModel::new(Some(filtered.clone()), Some(sorter.clone()));
    let selection = gtk::NoSelection::new(Some(sorted.clone()));

    let width = ctx.settings.borrow().capsule_width.clamp(100, 300);
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().expect("list item");
        let pic = gtk::Picture::builder().content_fit(gtk::ContentFit::Cover).width_request(width).height_request(width * 3 / 2).css_classes(["capsule"]).build();
        let name = gtk::Label::builder().wrap(true).justify(gtk::Justification::Center).valign(gtk::Align::Center).css_classes(["capsule-fallback"]).max_width_chars(14).build();
        let badge = gtk::Label::builder().halign(gtk::Align::End).valign(gtk::Align::Start).css_classes(["capsule-badge"]).visible(false).build();
        let overlay = gtk::Overlay::builder().child(&pic).css_classes(["capsule-card"]).overflow(gtk::Overflow::Hidden).build();
        overlay.add_overlay(&name);
        overlay.add_overlay(&badge);
        item.set_child(Some(&overlay));
    });
    let badges = Badges::default();
    {
        let badges = badges.clone();
        factory.connect_unbind(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("list item");
            if let Some(o) = item.item().and_downcast::<glib::BoxedAnyObject>() {
                badges.borrow_mut().remove(&*o.borrow::<AppId>());
            }
        });
    }
    {
        let (ctx, badges) = (ctx.clone(), badges.clone());
        factory.connect_bind(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("list item");
            let id = *item.item().and_downcast::<glib::BoxedAnyObject>().expect("item").borrow::<AppId>();
            let overlay = item.child().and_downcast::<gtk::Overlay>().expect("overlay");
            let pic = overlay.child().and_downcast::<gtk::Picture>().expect("picture");
            let name_label = overlay.first_child().and_then(|_| overlay.last_child()).and_then(|b| b.prev_sibling()).and_downcast::<gtk::Label>().expect("name");
            let badge_label = overlay.last_child().and_downcast::<gtk::Label>().expect("badge");
            let name = ctx.state.borrow().app_name(id).unwrap_or("").to_string();
            overlay.set_tooltip_text(Some(&name));
            name_label.set_label(&name);
            name_label.set_visible(true);
            show_badge(&badge_label, badge(&ctx, id));
            badges.borrow_mut().insert(id, badge_label.downgrade());
            let wl = name_label.downgrade();
            // Twice the size shown, for HiDPI screens.
            let cover = (width as u32 * 2, width as u32 * 3);
            images::set_picture_cover(&pic, vec![model::art::capsule(id), model::art::header(id)], Some(cover), move |found| {
                if let Some(l) = wl.upgrade() {
                    l.set_visible(!found);
                }
            });
        });
    }
    let grid = gtk::GridView::builder().model(&selection).factory(&factory).min_columns(2).max_columns(40).single_click_activate(true).css_classes(["navigation-sidebar"]).build();
    grid.set_margin_start(6);
    grid.set_margin_end(6);
    {
        let (lib, sorted) = (lib.clone(), sorted.clone());
        grid.connect_activate(move |_, pos| {
            if let Some(o) = sorted.item(pos).and_downcast::<glib::BoxedAnyObject>() {
                let id = *o.borrow::<AppId>();
                lib.open_game(id);
            }
        });
    }

    let empty = crate::util::loading("Loading your library…");
    let content = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).build();
    content.add_named(&empty, Some("loading"));
    let scroller = gtk::ScrolledWindow::builder().child(&grid).vexpand(true).build();
    crate::util::smooth_wheel(&scroller);
    content.add_named(&scroller, Some("grid"));
    let none = adw::StatusPage::builder().icon_name("edit-find-symbolic").title("No games here").description("Try another search or filter.").build();
    content.add_named(&none, Some("none"));

    let page_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page_box.append(&bar);
    page_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    page_box.append(&content);
    let page = super::nav_page("Library", &page_box);
    page.set_tag(Some("library"));
    nav.add(&page);

    // Refilter and show the count / empty state.
    let refilter = {
        let (filter, sorter, filtered, count, content, ctx) = (filter.clone(), sorter.clone(), filtered.clone(), count.clone(), content.clone(), ctx.clone());
        move || {
            filter.changed(gtk::FilterChange::Different);
            sorter.changed(gtk::SorterChange::Different);
            let n = filtered.n_items();
            count.set_label(&format!("{n} games"));
            let loaded = ctx.state.borrow().apps.is_some();
            content.set_visible_child_name(if !loaded { "loading" } else if n == 0 { "none" } else { "grid" });
        }
    };
    let refilter = Rc::new(refilter);
    {
        let (f, r) = (filters.clone(), refilter.clone());
        search.connect_search_changed(move |s| {
            f.borrow_mut().text = s.text().to_lowercase();
            r();
        });
    }
    {
        let (f, r, c) = (filters.clone(), refilter.clone(), ctx.clone());
        show.connect_selected_notify(move |d| {
            f.borrow_mut().show = d.selected();
            let mut s = c.settings.borrow_mut();
            s.installed_only = d.selected() == 1;
            s.save();
            drop(s);
            r();
        });
    }
    {
        let (f, r) = (filters.clone(), refilter.clone());
        sort.connect_selected_notify(move |d| {
            f.borrow_mut().sort = d.selected();
            r();
        });
    }
    {
        let (f, r, cols) = (filters.clone(), refilter.clone(), collections.clone());
        collection.connect_selected_notify(move |d| {
            let i = d.selected() as usize;
            f.borrow_mut().collection = (i > 0).then(|| cols.borrow().get(i - 1).map(|c| c.games.iter().copied().collect()).unwrap_or_default());
            r();
        });
    }

    let redraw = {
        let (ctx, filters, r) = (ctx.clone(), filters.clone(), refilter.clone());
        move || {
            // Only the badges on screen: rebuilding the list would lose the
            // place while scrolling.
            for (id, l) in badges.borrow().iter() {
                if let Some(l) = l.upgrade() {
                    show_badge(&l, badge(&ctx, *id));
                }
            }
            let moves = {
                let f = filters.borrow();
                matches!(f.show, 1 | 2) || f.sort != 0
            };
            if moves {
                r();
            }
        }
    };
    // Fill from state and keep it current.
    let rebuild = Rc::new({
        let (ctx, model, r, redraw) = (ctx.clone(), model.clone(), refilter.clone(), redraw.clone());
        let shown: RefCell<Vec<(AppId, String)>> = RefCell::default();
        move || {
            let ids: Vec<AppId> = {
                let st = ctx.state.borrow();
                let mut ids: Vec<AppId> = st.apps.as_ref().map(|a| a.values().filter(|a| a.listed()).map(|a| a.app_id).collect()).unwrap_or_default();
                // Installed games Steam didn't list (free ones every account has).
                for g in &ctx.local.borrow().games {
                    if !ids.contains(&g.app_id) {
                        ids.push(g.app_id);
                    }
                }
                ids.sort_unstable();
                ids
            };
            // Steam's list is mostly the saved one again: leave it be then.
            let now: Vec<(AppId, String)> = {
                let st = ctx.state.borrow();
                ids.iter().map(|id| (*id, st.app_name(*id).unwrap_or("").to_string())).collect()
            };
            if !now.is_empty() && *shown.borrow() == now {
                redraw();
                return;
            }
            *shown.borrow_mut() = now;
            let items: Vec<glib::BoxedAnyObject> = ids.into_iter().map(glib::BoxedAnyObject::new).collect();
            model.splice(0, model.n_items(), &items);
            r();
        }
    });
    let deb_rebuild = Debounce::default();
    let deb_redraw = Debounce::default();
    {
        let (c, collection, cols) = (ctx.clone(), collection.clone(), collections.clone());
        ctx.listen(move |e| match e {
            Event::Apps(_) | Event::LoggedIn { .. } => {
                if matches!(e, Event::LoggedIn { .. }) {
                    c.send(Command::LoadSteamCollections);
                }
                let r = rebuild.clone();
                deb_rebuild.run(150, move || r());
            }
            Event::SteamCollections(Ok(list)) => {
                *cols.borrow_mut() = list.iter().filter(|c| !c.dynamic && c.id != "hidden").cloned().collect();
                let mut names = vec!["All collections".to_string()];
                names.extend(cols.borrow().iter().map(|c| if c.id == "favorite" { "Favorites".into() } else { c.name.clone() }));
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                collection.set_model(Some(&gtk::StringList::new(&names)));
                collection.set_selected(0);
            }
            Event::DownloadFinished { .. } | Event::GameStarted { .. } | Event::GameStopped { .. } | Event::DownloadQueue(_) | Event::VerifyFinished { .. } => {
                let r = redraw.clone();
                deb_redraw.run(300, r);
            }
            _ => {}
        });
    }
    lib
}

fn show_badge(label: &gtk::Label, b: Badge) {
    label.set_label(match b {
        Badge::None => "",
        Badge::Installed => "Installed",
        Badge::Update => "Update",
        Badge::Downloading => "Downloading",
        Badge::Playing => "Playing",
    });
    label.set_visible(b != Badge::None);
}

fn badge(ctx: &Rcx, id: AppId) -> Badge {
    let st = ctx.state.borrow();
    if st.playing == Some(id) {
        return Badge::Playing;
    }
    if st.download_queue.contains(&id) || st.downloads.get(&id).is_some_and(|d| !matches!(d.phase, model::DownloadPhase::Done | model::DownloadPhase::Failed)) {
        return Badge::Downloading;
    }
    match ctx.local.borrow().games.iter().find(|g| g.app_id == id).map(|g| g.state) {
        Some(InstallState::Installed) => Badge::Installed,
        Some(InstallState::UpdateRequired) => Badge::Update,
        Some(InstallState::Downloading) => Badge::Downloading,
        _ => Badge::None,
    }
}

fn keep(ctx: &Rcx, f: &Filters, id: AppId) -> bool {
    let st = ctx.state.borrow();
    let app = st.apps.as_ref().and_then(|a| a.get(&id));
    let installed = ctx.local.borrow().games.iter().any(|g| g.app_id == id);
    let tool = app.is_some_and(|a| a.is_tool());
    let shown = match f.show {
        1 => installed,
        2 => !installed && !tool,
        3 => tool,
        _ => !tool,
    };
    if !shown {
        return false;
    }
    if let Some(c) = &f.collection {
        if !c.contains(&id) {
            return false;
        }
    }
    f.text.is_empty() || st.app_name(id).is_some_and(|n| n.to_lowercase().contains(&f.text)) || id.to_string() == f.text
}

fn order(ctx: &Rcx, sort: u32, a: AppId, b: AppId) -> std::cmp::Ordering {
    let st = ctx.state.borrow();
    let local = ctx.local.borrow();
    let name = |id| st.app_name(id).unwrap_or("").to_lowercase();
    let game = |id: AppId| local.games.iter().find(|g| g.app_id == id);
    let by_name = name(a).cmp(&name(b));
    let key = |id: AppId| -> u64 {
        match sort {
            1 => game(id).and_then(|g| g.last_played).unwrap_or(0),
            2 => game(id).and_then(|g| g.playtime_minutes).unwrap_or(0),
            3 => game(id).map(|g| g.size_on_disk).unwrap_or(0),
            _ => 0,
        }
    };
    if sort == 0 { by_name } else { key(b).cmp(&key(a)).then(by_name) }
}
