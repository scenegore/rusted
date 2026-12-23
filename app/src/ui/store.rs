//! The store: front page sections, search, wishlist, cart, discovery queue,
//! and game pages (screenshots, description, requirements, reviews, price,
//! wishlist and cart). Checkout itself opens Steam's website, like the
//! official client's web checkout.

use crate::ctx::{Rcx, Route};
use crate::{images, rt, util};
use adw::prelude::*;
use client::{Command, Event};
use gtk::glib;
use model::AppId;
use std::rc::Rc;

pub struct StorePage {
    pub nav: adw::NavigationView,
    ctx: Rcx,
}

impl StorePage {
    pub fn open_app(&self, id: AppId) {
        self.nav.pop_to_tag("store");
        self.nav.push(&app_page(&self.ctx, &self.nav, id));
    }
}

pub fn build(ctx: &Rcx) -> Rc<StorePage> {
    let nav = adw::NavigationView::new();
    let page = Rc::new(StorePage { nav: nav.clone(), ctx: ctx.clone() });

    let search = gtk::SearchEntry::builder().placeholder_text("Search the store").hexpand(true).build();
    let wishlist_btn = gtk::Button::builder().label("Wishlist").css_classes(["flat"]).build();
    let queue_btn = gtk::Button::builder().label("Discovery queue").css_classes(["flat"]).build();
    let cart_btn = gtk::Button::builder().label("Cart").css_classes(["flat"]).build();
    let bar = gtk::Box::builder().spacing(8).margin_start(12).margin_end(12).margin_top(8).margin_bottom(8).build();
    bar.append(&search);
    bar.append(&queue_btn);
    bar.append(&wishlist_btn);
    bar.append(&cart_btn);

    let front = gtk::Box::new(gtk::Orientation::Vertical, 24);
    let results = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).vexpand(true).build();
    stack.add_named(&util::loading("Loading the store…"), Some("loading"));
    stack.add_named(&util::scrolled(&util::clamp(&front, 1200)), Some("front"));
    stack.add_named(&util::scrolled(&util::clamp(&results, 900)), Some("results"));
    let failed = adw::StatusPage::builder().icon_name("network-offline-symbolic").title("The store didn't load").build();
    let retry = gtk::Button::builder().label("Try again").halign(gtk::Align::Center).css_classes(["pill"]).build();
    failed.set_child(Some(&retry));
    stack.add_named(&failed, Some("failed"));

    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&bar);
    root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    root.append(&stack);
    let home = super::nav_page("Store", &root);
    home.set_tag(Some("store"));
    nav.add(&home);

    let load_front = {
        let (ctx, front, stack, nav) = (ctx.clone(), front.clone(), stack.clone(), nav.clone());
        move || {
            stack.set_visible_child_name("loading");
            let client = ctx.store.borrow().clone();
            let (ctx, front, stack, nav) = (ctx.clone(), front.clone(), stack.clone(), nav.clone());
            rt::spawn(async move { client.front().await }, move |r| match r {
                Ok((featured, sections)) => {
                    fill_front(&ctx, &nav, &front, &featured, &sections);
                    stack.set_visible_child_name("front");
                }
                Err(e) => {
                    tracing::warn!("store front: {e}");
                    stack.set_visible_child_name("failed");
                }
            });
        }
    };
    let load_front = Rc::new(load_front);
    {
        let l = load_front.clone();
        retry.connect_clicked(move |_| l());
    }
    // Load once the store tab is first shown (or signed in).
    {
        let l = load_front.clone();
        let loaded = std::cell::Cell::new(false);
        home.connect_map(move |_| {
            if !loaded.replace(true) {
                l();
            }
        });
    }

    {
        let (ctx, results, stack, nav) = (ctx.clone(), results.clone(), stack.clone(), nav.clone());
        let generation = Rc::new(std::cell::Cell::new(0u64));
        search.connect_search_changed(move |s| {
            let term = s.text().trim().to_string();
            if term.is_empty() {
                stack.set_visible_child_name("front");
                return;
            }
            let my = generation.get() + 1;
            generation.set(my);
            let client = ctx.store.borrow().clone();
            let (ctx, results, stack, nav, generation) = (ctx.clone(), results.clone(), stack.clone(), nav.clone(), generation.clone());
            rt::spawn(async move { client.search(&term).await }, move |r| {
                if generation.get() != my {
                    return; // a newer search is on its way
                }
                results.remove_all();
                match r {
                    Ok(items) if !items.is_empty() => {
                        for it in items {
                            results.append(&item_row(&ctx, &nav, &it));
                        }
                    }
                    Ok(_) => results.append(&adw::ActionRow::builder().title("No results").build()),
                    Err(e) => results.append(&adw::ActionRow::builder().title("Search failed").subtitle(glib::markup_escape_text(&e.to_string())).build()),
                }
                stack.set_visible_child_name("results");
            });
        });
    }
    {
        let (c, n) = (ctx.clone(), nav.clone());
        wishlist_btn.connect_clicked(move |_| {
            c.send(Command::LoadWishlist);
            n.push(&id_list_page(&c, &n, "Wishlist", IdList::Wishlist));
        });
    }
    {
        let (c, n) = (ctx.clone(), nav.clone());
        queue_btn.connect_clicked(move |_| {
            c.send(Command::LoadDiscoveryQueue { rebuild: false });
            n.push(&id_list_page(&c, &n, "Discovery queue", IdList::Discovery));
        });
    }
    {
        let (c, n) = (ctx.clone(), nav.clone());
        cart_btn.connect_clicked(move |_| {
            c.send(Command::LoadCart);
            n.push(&cart_page(&c));
        });
    }
    {
        let cart_btn = cart_btn.clone();
        let c = ctx.clone();
        ctx.listen(move |e| match e {
            Event::Cart(lines) => cart_btn.set_label(&if lines.is_empty() { "Cart".into() } else { format!("Cart ({})", lines.len()) }),
            Event::LoggedIn { .. } => c.send(Command::LoadCart),
            _ => {}
        });
    }
    page
}

fn price_widget(p: &store::Price) -> gtk::Box {
    let b = gtk::Box::builder().spacing(6).build();
    if p.discount > 0 {
        b.append(&gtk::Label::builder().label(format!("-{}%", p.discount)).css_classes(["store-discount"]).build());
        if let Some(orig) = p.original_label() {
            b.append(&gtk::Label::builder().label(orig).css_classes(["store-original"]).build());
        }
    }
    b.append(&gtk::Label::builder().label(p.label()).css_classes(["store-price"]).build());
    b
}

fn card(ctx: &Rcx, nav: &adw::NavigationView, it: &store::Item, width: i32) -> gtk::Button {
    let pic = gtk::Picture::builder().width_request(width).height_request(width * 215 / 460).content_fit(gtk::ContentFit::Cover).css_classes(["capsule"]).build();
    let url = it.large.clone().filter(|_| width > 300).unwrap_or_else(|| it.header.clone());
    images::set_picture(&pic, vec![url, model::art::header(it.app_id)]);
    let name = gtk::Label::builder().label(&it.name).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).max_width_chars(1).hexpand(true).build();
    let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).width_request(width).build();
    col.append(&pic);
    let row = gtk::Box::builder().spacing(6).build();
    row.append(&name);
    row.append(&price_widget(&it.price));
    col.append(&row);
    let b = gtk::Button::builder().child(&col).css_classes(["flat", "lift"]).tooltip_text(&it.name).build();
    let (c, n, id) = (ctx.clone(), nav.clone(), it.app_id);
    b.connect_clicked(move |_| n.push(&app_page(&c, &n, id)));
    b
}

fn item_row(ctx: &Rcx, nav: &adw::NavigationView, it: &store::Item) -> adw::ActionRow {
    let row = adw::ActionRow::builder().title(glib::markup_escape_text(&it.name)).activatable(true).build();
    let pic = gtk::Picture::builder().width_request(120).height_request(56).content_fit(gtk::ContentFit::Cover).css_classes(["capsule"]).build();
    images::set_picture(&pic, vec![it.header.clone(), model::art::header(it.app_id)]);
    row.add_prefix(&pic);
    let p = price_widget(&it.price);
    p.set_valign(gtk::Align::Center);
    row.add_suffix(&p);
    let (c, n, id) = (ctx.clone(), nav.clone(), it.app_id);
    row.connect_activated(move |_| n.push(&app_page(&c, &n, id)));
    row
}

fn fill_front(ctx: &Rcx, nav: &adw::NavigationView, front: &gtk::Box, featured: &[store::Item], sections: &[store::Section]) {
    while let Some(c) = front.first_child() {
        front.remove(&c);
    }
    if !featured.is_empty() {
        let carousel = adw::Carousel::builder().allow_scroll_wheel(false).spacing(12).build();
        for it in featured.iter().take(12) {
            carousel.append(&card(ctx, nav, it, 616));
        }
        let dots = adw::CarouselIndicatorDots::builder().carousel(&carousel).build();
        let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).css_classes(["rise-in"]).build();
        b.append(&gtk::Label::builder().label("Featured").xalign(0.0).css_classes(["title-2"]).build());
        b.append(&carousel);
        b.append(&dots);
        // Turn the page every 6 seconds while it's on screen.
        let weak = carousel.downgrade();
        glib::timeout_add_seconds_local(6, move || {
            let Some(c) = weak.upgrade() else { return glib::ControlFlow::Break };
            if c.is_mapped() && c.n_pages() > 1 {
                let next = (c.position().round() as u32 + 1) % c.n_pages();
                c.scroll_to(&c.nth_page(next), true);
            }
            glib::ControlFlow::Continue
        });
        front.append(&b);
    }
    for s in sections.iter().filter(|s| !s.items.is_empty()) {
        let row = gtk::Box::builder().spacing(12).build();
        for it in &s.items {
            row.append(&card(ctx, nav, it, 230));
        }
        let scroll = gtk::ScrolledWindow::builder().child(&row).vscrollbar_policy(gtk::PolicyType::Never).build();
        let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).css_classes(["rise-in"]).build();
        b.append(&gtk::Label::builder().label(&s.title).xalign(0.0).css_classes(["title-3"]).build());
        b.append(&scroll);
        front.append(&b);
    }
}

enum IdList {
    Wishlist,
    Discovery,
}

/// Wishlist / discovery queue: app ids from the engine, names and prices from the store.
fn id_list_page(ctx: &Rcx, nav: &adw::NavigationView, title: &str, kind: IdList) -> adw::NavigationPage {
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).build();
    stack.add_named(&util::loading("Loading…"), Some("loading"));
    stack.add_named(&util::scrolled(&util::clamp(&list, 900)), Some("list"));
    let page = super::nav_page(title, &stack);
    let show = {
        let (ctx, nav, list, stack) = (ctx.clone(), nav.clone(), list.clone(), stack.clone());
        move |ids: Vec<AppId>| {
            let client = ctx.store.borrow().clone();
            let (ctx, nav, list, stack) = (ctx.clone(), nav.clone(), list.clone(), stack.clone());
            let wanted = ids.clone();
            rt::spawn(async move { client.items(&ids).await }, move |r| {
                list.remove_all();
                match r {
                    Ok(items) => {
                        // Keep the engine's order (wishlist rank, queue order).
                        for id in &wanted {
                            if let Some(it) = items.iter().find(|i| i.app_id == *id) {
                                let row = adw::ActionRow::builder().title(glib::markup_escape_text(&it.name)).activatable(true).build();
                                let pic = gtk::Picture::builder().width_request(120).height_request(56).content_fit(gtk::ContentFit::Cover).css_classes(["capsule"]).build();
                                images::set_picture(&pic, vec![model::art::header(*id)]);
                                row.add_prefix(&pic);
                                let w = price_widget(&it.price);
                                w.set_valign(gtk::Align::Center);
                                row.add_suffix(&w);
                                let (c, n, id) = (ctx.clone(), nav.clone(), *id);
                                row.connect_activated(move |_| n.push(&app_page(&c, &n, id)));
                                list.append(&row);
                            }
                        }
                        if list.first_child().is_none() {
                            list.append(&adw::ActionRow::builder().title("Nothing here yet").build());
                        }
                    }
                    Err(e) => list.append(&adw::ActionRow::builder().title("Couldn't load").subtitle(glib::markup_escape_text(&e.to_string())).build()),
                }
                stack.set_visible_child_name("list");
            });
        }
    };
    // Already loaded?
    let now = match kind {
        IdList::Wishlist => ctx.state.borrow().wishlist.clone().map(|w| w.into_iter().map(|(a, _)| a).collect::<Vec<_>>()),
        IdList::Discovery => None,
    };
    if let Some(ids) = now {
        show(ids);
    }
    let is_wishlist = matches!(kind, IdList::Wishlist);
    ctx.listen_for(&page, move |_, e| match e {
        Event::Wishlist(w) if is_wishlist => show(w.iter().map(|(a, _)| *a).collect()),
        Event::DiscoveryQueue(Ok(ids)) if !is_wishlist => show(ids.clone()),
        Event::DiscoveryQueue(Err(err)) if !is_wishlist => tracing::warn!("discovery queue: {err}"),
        _ => {}
    });
    page
}

fn cart_page(ctx: &Rcx) -> adw::NavigationPage {
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    let checkout = gtk::Button::builder().label("Continue to checkout on Steam").halign(gtk::Align::End).css_classes(["pill", "suggested-action"]).build();
    checkout.connect_clicked(|_| util::open_url("https://store.steampowered.com/cart/"));
    let note = util::text("Payment happens on Steam's own website, in your browser. Rusted never sees card details.", &["dim-label", "caption"]);
    let b = gtk::Box::new(gtk::Orientation::Vertical, 12);
    b.append(&list);
    b.append(&checkout);
    b.append(&note);
    let page = super::nav_page("Cart", &util::scrolled(&util::clamp(&b, 800)));
    let fill = {
        let (ctx, list) = (ctx.clone(), list.clone());
        move |lines: &[model::CartLine]| {
            list.remove_all();
            if lines.is_empty() {
                list.append(&adw::ActionRow::builder().title("Your cart is empty").build());
            }
            for l in lines {
                let title = if l.bundle_id != 0 { format!("Bundle {}", l.bundle_id) } else { format!("Package {}", l.package_id) };
                let row = adw::ActionRow::builder().title(title).subtitle(glib::markup_escape_text(&format!("{}{}", l.price, if l.is_gift { " · gift" } else { "" }))).build();
                let rm = gtk::Button::builder().icon_name("user-trash-symbolic").valign(gtk::Align::Center).tooltip_text("Remove").css_classes(["flat"]).build();
                let (c, id) = (ctx.clone(), l.line_item_id);
                rm.connect_clicked(move |_| c.send(Command::CartRemove { line_item_id: id }));
                row.add_suffix(&rm);
                list.append(&row);
            }
        }
    };
    if let Some(lines) = ctx.state.borrow().cart.clone() {
        fill(&lines);
    }
    ctx.listen_for(&page, move |_, e| {
        if let Event::Cart(lines) = e {
            fill(lines);
        }
    });
    page
}

/// A game's store page.
fn app_page(ctx: &Rcx, nav: &adw::NavigationView, id: AppId) -> adw::NavigationPage {
    let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).build();
    stack.add_named(&util::loading("Loading…"), Some("loading"));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 18);
    stack.add_named(&util::scrolled(&util::clamp(&body, 1000)), Some("page"));
    if let Some(url) = util::address_bar(ctx, &format!("https://store.steampowered.com/app/{id}/")) {
        body.append(&url);
    }
    let title = ctx.state.borrow().app_name(id).unwrap_or("Store").to_string();
    let page = super::nav_page(&title, &stack);
    page.set_tag(Some(&format!("store-{id}")));
    let client = ctx.store.borrow().clone();
    let (c, n, st, b, p) = (ctx.clone(), nav.clone(), stack.clone(), body.clone(), page.clone());
    rt::spawn(async move { client.details(id).await }, move |r| match r {
        Ok(d) => {
            p.set_title(&d.name);
            fill_app(&c, &n, &b, &d);
            st.set_visible_child_name("page");
        }
        Err(e) => {
            let s = adw::StatusPage::builder().icon_name("dialog-warning-symbolic").title("This store page didn't load").description(glib::markup_escape_text(&e.to_string())).build();
            st.add_named(&s, Some("err"));
            st.set_visible_child_name("err");
        }
    });
    page
}

fn fill_app(ctx: &Rcx, nav: &adw::NavigationView, body: &gtk::Box, d: &store::Details) {
    let id = d.app_id;
    // Header.
    let header = gtk::Picture::builder().content_fit(gtk::ContentFit::Cover).height_request(215).css_classes(["capsule"]).build();
    images::set_picture(&header, vec![d.header.clone(), model::art::header(id)]);
    let info = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).hexpand(true).build();
    info.append(&gtk::Label::builder().label(&d.name).xalign(0.0).wrap(true).css_classes(["title-1"]).build());
    info.append(&util::text(&d.short_description, &[]));
    let facts = [
        ("Release", d.release_date.clone()),
        ("Developer", d.developers.join(", ")),
        ("Publisher", d.publishers.join(", ")),
        ("Genres", d.genres.join(", ")),
    ];
    for (k, v) in facts.iter().filter(|(_, v)| !v.is_empty()) {
        let l = util::text("", &["caption"]);
        l.set_markup(&format!("<b>{k}:</b> {}", glib::markup_escape_text(v)));
        info.append(&l);
    }
    let (win, mac, linux) = d.platforms;
    let plat = match (linux, win) {
        (true, _) => "Runs natively on Linux".to_string(),
        (false, true) if cfg!(target_os = "linux") => "Windows only: runs on Linux with Proton".into(),
        _ => [("Windows", win), ("macOS", mac), ("Linux", linux)].iter().filter(|(_, y)| *y).map(|(n, _)| *n).collect::<Vec<_>>().join(", "),
    };
    info.append(&util::text(&plat, &["dim-label", "caption"]));
    let top = gtk::Box::builder().spacing(18).build();
    top.append(&header);
    top.append(&info);
    let wrap = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).max_children_per_line(2).min_children_per_line(1).build();
    wrap.append(&top);
    body.append(&wrap);

    // Buy box.
    let owned = ctx.state.borrow().apps.as_ref().is_some_and(|a| a.contains_key(&id));
    let wished = ctx.state.borrow().wishlist.as_ref().is_some_and(|w| w.iter().any(|(a, _)| *a == id));
    let buy = gtk::Box::builder().spacing(12).css_classes(["card"]).build();
    let inner = gtk::Box::builder().spacing(12).margin_top(12).margin_bottom(12).margin_start(16).margin_end(16).hexpand(true).build();
    inner.append(&gtk::Label::builder().label(format!("Buy {}", d.name)).xalign(0.0).hexpand(true).wrap(true).css_classes(["heading"]).build());
    if let Some(p) = &d.price {
        inner.append(&price_widget(p));
    } else if let Some(t) = &d.price_text {
        inner.append(&gtk::Label::new(Some(t)));
    }
    if owned {
        let b = gtk::Button::builder().label("In library").css_classes(["pill", "suggested-action"]).build();
        let c = ctx.clone();
        b.connect_clicked(move |_| c.go(Route::Game(id)));
        inner.append(&b);
    } else if d.is_free {
        let b = gtk::Button::builder().label("Add to library").css_classes(["pill", "suggested-action"]).build();
        let c = ctx.clone();
        b.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            c.send(Command::RequestFreeLicense { app_id: id });
        });
        inner.append(&b);
    } else if let Some(pkg) = d.package_id {
        let b = gtk::Button::builder().label("Add to cart").css_classes(["pill", "suggested-action"]).build();
        let c = ctx.clone();
        b.connect_clicked(move |_| {
            c.send(Command::CartAdd { package_id: pkg, gift: false, gift_to: None });
            c.toast("Added to your cart");
        });
        inner.append(&b);
    }
    if !owned {
        let wl = gtk::ToggleButton::builder().label(if wished { "On wishlist" } else { "Add to wishlist" }).active(wished).css_classes(["pill"]).build();
        let c = ctx.clone();
        wl.connect_toggled(move |t| {
            let on = t.is_active();
            t.set_label(if on { "On wishlist" } else { "Add to wishlist" });
            c.send(if on { Command::WishlistAdd { app_id: id } } else { Command::WishlistRemove { app_id: id } });
        });
        inner.append(&wl);
    }
    if let Some(demo) = d.demo {
        let b = gtk::Button::builder().label("Demo").css_classes(["pill"]).build();
        let (c, n) = (ctx.clone(), nav.clone());
        b.connect_clicked(move |_| n.push(&app_page(&c, &n, demo)));
        inner.append(&b);
    }
    buy.append(&inner);
    body.append(&buy);
    {
        let c = ctx.clone();
        ctx.listen_for(&buy, move |_, e| {
            if let Event::FreeLicense { app_id, result } = e {
                if *app_id == id {
                    match result {
                        Ok(()) => c.toast("Added to your library"),
                        Err(e) => c.toast(&format!("Couldn't add it: {e}")),
                    }
                }
            }
        });
    }

    // Screenshots.
    if !d.screenshots.is_empty() {
        let carousel = adw::Carousel::builder().spacing(12).height_request(360).build();
        for s in &d.screenshots {
            let pic = gtk::Picture::builder().content_fit(gtk::ContentFit::Contain).hexpand(true).build();
            images::set_picture(&pic, vec![s.full.clone(), s.thumb.clone()]);
            carousel.append(&pic);
        }
        body.append(&carousel);
        body.append(&adw::CarouselIndicatorLines::builder().carousel(&carousel).build());
    }

    // About.
    let about = gtk::Box::new(gtk::Orientation::Vertical, 8);
    about.append(&gtk::Label::builder().label("About this game").xalign(0.0).css_classes(["title-3"]).build());
    util::render_blocks(&d.about, &about);
    body.append(&about);

    // Requirements for this system (or Windows, for Proton).
    let os = if linux { "linux" } else if cfg!(target_os = "macos") && mac { "macos" } else { "windows" };
    if let Some((_, min, rec)) = d.requirements.iter().find(|(o, _, _)| *o == os) {
        let req = gtk::Box::new(gtk::Orientation::Vertical, 8);
        req.append(&gtk::Label::builder().label(format!("System requirements ({os})")).xalign(0.0).css_classes(["title-3"]).build());
        let cols = gtk::Box::builder().spacing(24).homogeneous(true).build();
        for (label, blocks) in [("Minimum", min), ("Recommended", rec)] {
            if blocks.is_empty() {
                continue;
            }
            let col = gtk::Box::new(gtk::Orientation::Vertical, 4);
            col.append(&gtk::Label::builder().label(label).xalign(0.0).css_classes(["heading"]).build());
            util::render_blocks(blocks, &col);
            cols.append(&col);
        }
        req.append(&cols);
        body.append(&req);
    }

    // Reviews.
    let reviews = gtk::Box::new(gtk::Orientation::Vertical, 8);
    reviews.append(&gtk::Label::builder().label("Reviews").xalign(0.0).css_classes(["title-3"]).build());
    let summary = gtk::Label::builder().xalign(0.0).css_classes(["dim-label"]).build();
    reviews.append(&summary);
    let rlist = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    reviews.append(&rlist);
    body.append(&reviews);
    let client = ctx.store.borrow().clone();
    let c2 = client.clone();
    rt::spawn(async move { c2.recent_votes(id).await }, {
        let summary = summary.clone();
        move |r| {
            if let Ok((up, down)) = r {
                let total = up + down;
                if total > 0 {
                    summary.set_label(&format!("Recent: {}% positive of {total} reviews", up * 100 / total));
                }
            }
        }
    });
    rt::spawn(async move { client.reviews(id, store::reviews::Order::Helpful, Default::default(), 1).await }, move |r| match r {
        Ok(page) => {
            for rv in page.reviews.iter().take(8) {
                let head = format!("{} {} · {}", if rv.voted_up { "👍" } else { "👎" }, rv.author, rv.hours);
                let exp = adw::ExpanderRow::builder().title(glib::markup_escape_text(&head)).subtitle(glib::markup_escape_text(&rv.text.chars().take(140).collect::<String>())).build();
                let full = util::text(&rv.text, &[]);
                full.set_margin_top(8);
                full.set_margin_bottom(8);
                full.set_margin_start(12);
                full.set_margin_end(12);
                full.set_selectable(true);
                exp.add_row(&full);
                rlist.append(&exp);
            }
            if page.reviews.is_empty() {
                rlist.append(&adw::ActionRow::builder().title("No reviews yet").build());
            }
        }
        Err(e) => rlist.append(&adw::ActionRow::builder().title("Reviews didn't load").subtitle(glib::markup_escape_text(&e.to_string())).build()),
    });

    let open = gtk::Button::builder().label("Open in browser").halign(gtk::Align::Start).css_classes(["flat"]).build();
    open.connect_clicked(move |_| util::open_url(&format!("https://store.steampowered.com/app/{id}/")));
    body.append(&open);
}
