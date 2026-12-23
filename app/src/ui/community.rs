//! Community: profiles (yours and others'), inventory, the Community Market
//! (search, your listings, selling), trade offers and notifications.
//! Anything that moves items or money is confirmed here first, and Steam
//! asks for a second confirmation in the Steam Mobile app.

use crate::ctx::{Rcx, Route};
use crate::{images, util};
use adw::prelude::*;
use client::{Command, Event};
use gtk::glib;
use model::{AppId, Relationship, SteamId, TradeAction, TradeState};
use std::cell::RefCell;
use std::rc::Rc;

pub struct Community {
    pub nav: adw::NavigationView,
    ctx: Rcx,
}

impl Community {
    pub fn open_profile(&self, id: SteamId) {
        self.nav.pop_to_tag("community");
        let name = self.ctx.state.borrow().persona(id).display_name();
        self.nav.push(&super::nav_page(&name, &profile_view(&self.ctx, id)));
    }
}

fn group_list() -> gtk::ListBox {
    gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build()
}

fn language(ctx: &Rcx) -> String {
    ctx.settings.borrow().language.clone()
}

fn money(ctx: &Rcx, cents: u64) -> String {
    let code = ctx.state.borrow().wallet.map(|(_, c)| c).unwrap_or(1);
    model::format_price(cents as i64, model::currency(code).0)
}

pub fn build(ctx: &Rcx) -> Rc<Community> {
    let nav = adw::NavigationView::new();
    let stack = adw::ViewStack::new();
    util::fade_tabs(&stack);
    let switcher = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).halign(gtk::Align::Center).margin_top(6).margin_bottom(6).build();

    let me_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    stack.add_titled_with_icon(&me_box, Some("profile"), "Profile", "avatar-default-symbolic");
    let inv = inventory_view(ctx);
    stack.add_titled_with_icon(&inv, Some("inventory"), "Inventory", "view-app-grid-symbolic");
    let market = market_view(ctx);
    stack.add_titled_with_icon(&market, Some("market"), "Market", "emblem-documents-symbolic");
    let trades = trades_view(ctx);
    stack.add_titled_with_icon(&trades, Some("trades"), "Trades", "view-refresh-symbolic");
    let notes = notifications_view(ctx);
    let notes_page = stack.add_titled_with_icon(&notes, Some("notifications"), "Notifications", "preferences-system-notifications-symbolic");

    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&switcher);
    root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    root.append(&stack);
    stack.set_vexpand(true);
    let home = super::nav_page("Community", &root);
    home.set_tag(Some("community"));
    nav.add(&home);

    // Your own profile appears once signed in.
    {
        let c = ctx.clone();
        ctx.listen(move |e| match e {
            Event::LoggedIn { steam_id, .. } => {
                while let Some(ch) = me_box.first_child() {
                    me_box.remove(&ch);
                }
                me_box.append(&profile_view(&c, *steam_id));
                c.send(Command::LoadNotifications);
            }
            Event::Notifications(n) => notes_page.set_badge_number(n.unread),
            _ => {}
        });
    }
    // Load each tab the first time it's shown.
    {
        let c = ctx.clone();
        let seen: RefCell<std::collections::HashSet<String>> = RefCell::default();
        stack.connect_visible_child_name_notify(move |s| {
            let name = s.visible_child_name().unwrap_or_default().to_string();
            if !seen.borrow_mut().insert(name.clone()) {
                return;
            }
            let me = c.state.borrow().steam_id;
            match name.as_str() {
                "inventory" => c.send(Command::LoadInventoryApps { steam_id: me }),
                "market" => c.send(Command::LoadMyListings),
                "trades" => c.send(Command::LoadTradeOffers { language: language(&c) }),
                "notifications" => c.send(Command::LoadNotifications),
                _ => {}
            }
        });
    }
    Rc::new(Community { nav, ctx: ctx.clone() })
}

// ------------------------------------------------------------- profiles

fn profile_view(ctx: &Rcx, id: SteamId) -> gtk::Widget {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 18);
    if let Some(url) = util::address_bar(ctx, &format!("https://steamcommunity.com/profiles/{id}")) {
        body.append(&url);
    }
    let avatar = adw::Avatar::new(96, None, true);
    let name = gtk::Label::builder().xalign(0.0).css_classes(["title-1"]).wrap(true).build();
    let sub = gtk::Label::builder().xalign(0.0).css_classes(["dim-label"]).wrap(true).build();
    let summary = util::text("", &[]);
    summary.set_selectable(true);
    let actions = gtk::Box::builder().spacing(8).build();
    let names = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).hexpand(true).valign(gtk::Align::Center).build();
    names.append(&name);
    names.append(&sub);
    names.append(&actions);
    let head = gtk::Box::builder().spacing(18).build();
    head.append(&avatar);
    head.append(&names);
    body.append(&head);
    body.append(&summary);

    let games_group = adw::PreferencesGroup::builder().title("Most played").build();
    let games = group_list();
    games_group.add(&games);
    body.append(&games_group);
    let comments_group = adw::PreferencesGroup::builder().title("Comments").build();
    let comments = group_list();
    comments_group.add(&comments);
    let post = adw::EntryRow::builder().title("Write a comment").show_apply_button(true).build();
    let post_list = group_list();
    post_list.append(&post);
    comments_group.add(&post_list);
    body.append(&comments_group);
    let root = util::scrolled(&util::clamp(&body, 900));

    {
        let c = ctx.clone();
        post.connect_apply(move |e| {
            let text = e.text().trim().to_string();
            if !text.is_empty() {
                c.send(Command::PostComment { steam_id: id, text });
                e.set_text("");
            }
        });
    }

    let fill = {
        let ctx = ctx.clone();
        move || {
            let st = ctx.state.borrow();
            let p = st.persona(id);
            let display = if id == st.steam_id && p.name.is_empty() { st.persona_name.clone() } else { p.display_name() };
            name.set_label(&display);
            avatar.set_text(Some(&display));
            images::set_avatar(&avatar, model::art::avatar_full(p.avatar_hash.as_deref()));
            let info = st.profiles.get(&id);
            let mut parts = Vec::new();
            if id == st.steam_id {
                if let Some(l) = st.level {
                    parts.push(format!("Level {l}"));
                }
            }
            if let Some(i) = info {
                if !i.real_name.is_empty() {
                    parts.push(i.real_name.clone());
                }
                if !i.location.is_empty() {
                    parts.push(i.location.clone());
                }
                if let Some(t) = i.member_since {
                    parts.push(format!("Member since {}", util::ago(t)));
                }
                summary.set_label(&i.summary);
            }
            if p.in_game() {
                parts.push(format!("Playing {}", p.game_name.clone().unwrap_or_default()));
            }
            sub.set_label(&parts.join(" · "));

            while let Some(ch) = actions.first_child() {
                actions.remove(&ch);
            }
            if id != st.steam_id {
                match st.friends.get(&id) {
                    Some(Relationship::Friend) => {
                        let b = gtk::Button::builder().label("Message").css_classes(["pill", "suggested-action"]).build();
                        let c = ctx.clone();
                        b.connect_clicked(move |_| c.go(Route::Chat(id)));
                        actions.append(&b);
                    }
                    Some(Relationship::RequestInitiator) => actions.append(&gtk::Label::builder().label("Friend request sent").css_classes(["dim-label"]).build()),
                    _ => {
                        let b = gtk::Button::builder().label("Add friend").css_classes(["pill"]).build();
                        let c = ctx.clone();
                        b.connect_clicked(move |btn| {
                            c.send(Command::AddFriend { steam_id: id });
                            btn.set_sensitive(false);
                        });
                        actions.append(&b);
                    }
                }
            }
            let web = gtk::Button::builder().label("Open in browser").css_classes(["pill", "flat"]).build();
            web.connect_clicked(move |_| util::open_url(&format!("https://steamcommunity.com/profiles/{id}")));
            actions.append(&web);

            games.remove_all();
            match st.player_games.get(&id) {
                Some(Ok(list)) => {
                    let mut list = list.clone();
                    list.sort_by_key(|g| std::cmp::Reverse(g.playtime_minutes));
                    for g in list.iter().take(8) {
                        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&g.name)).subtitle(util::playtime(g.playtime_minutes)).activatable(true).build();
                        let pic = gtk::Picture::builder().width_request(92).height_request(43).content_fit(gtk::ContentFit::Cover).css_classes(["capsule"]).build();
                        images::set_picture(&pic, vec![model::art::header(g.app_id)]);
                        row.add_prefix(&pic);
                        let (c, app) = (ctx.clone(), g.app_id);
                        row.connect_activated(move |_| c.go(Route::StoreApp(app)));
                        games.append(&row);
                    }
                    if list.is_empty() {
                        games.append(&adw::ActionRow::builder().title("No games shown").build());
                    }
                }
                Some(Err(e)) => games.append(&adw::ActionRow::builder().title(glib::markup_escape_text(&format!("Hidden ({e})"))).build()),
                None => games.append(&adw::ActionRow::builder().title("Loading…").build()),
            }
            comments.remove_all();
            match st.comments.get(&id) {
                Some(Ok(cm)) => {
                    for x in cm.items.iter().take(20) {
                        let text = store::html::text(&x.html);
                        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&format!("{} · {}", x.name, util::ago(x.time)))).subtitle(glib::markup_escape_text(&text)).subtitle_lines(6).build();
                        let av = adw::Avatar::new(32, Some(&x.name), true);
                        images::set_avatar(&av, model::art::avatar(x.avatar.as_deref()));
                        row.add_prefix(&av);
                        comments.append(&row);
                    }
                    if cm.items.is_empty() {
                        comments.append(&adw::ActionRow::builder().title("No comments").build());
                    }
                }
                Some(Err(e)) => comments.append(&adw::ActionRow::builder().title(glib::markup_escape_text(e)).build()),
                None => {}
            }
        }
    };
    fill();
    ctx.send(Command::LoadProfile { steam_id: id });
    ctx.send(Command::LoadPersonas { ids: vec![id] });
    ctx.send(Command::LoadPlayerGames { steam_id: id, language: language(ctx) });
    ctx.send(Command::LoadComments { steam_id: id, start: 0 });
    let c = ctx.clone();
    ctx.listen_for(&root, move |_, e| {
        let mine = match e {
            Event::Profile(p) => p.steam_id == id,
            Event::Personas(ps) => ps.iter().any(|p| p.steam_id == id),
            Event::PlayerGames { steam_id, .. } | Event::Comments { steam_id, .. } => *steam_id == id,
            Event::CommentPosted { steam_id, result } if *steam_id == id => {
                match result {
                    Ok(()) => c.send(Command::LoadComments { steam_id: id, start: 0 }),
                    Err(e) => c.toast(&format!("Comment not posted: {e}")),
                }
                false
            }
            Event::Friends(_) | Event::Level(_) => true,
            _ => false,
        };
        if mine {
            fill();
        }
    });
    root.upcast()
}

// ------------------------------------------------------------- inventory

fn inventory_view(ctx: &Rcx) -> gtk::Widget {
    let games = gtk::DropDown::from_strings(&["Loading…"]);
    let count = gtk::Label::builder().css_classes(["dim-label"]).build();
    let bar = gtk::Box::builder().spacing(8).margin_start(12).margin_end(12).margin_top(8).margin_bottom(8).build();
    bar.append(&gtk::Label::new(Some("Game")));
    bar.append(&games);
    bar.append(&count);
    let grid = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).homogeneous(true).max_children_per_line(12).min_children_per_line(2).row_spacing(8).column_spacing(8).valign(gtk::Align::Start).build();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&bar);
    root.append(&util::scrolled(&util::clamp(&grid, 1400)));

    let apps: Rc<RefCell<Vec<model::InventoryApp>>> = Rc::default();
    // (app, context) shown now.
    let shown: Rc<RefCell<Option<(AppId, u64)>>> = Rc::default();
    {
        let (c, apps, shown) = (ctx.clone(), apps.clone(), shown.clone());
        games.connect_selected_notify(move |d| {
            let Some(a) = apps.borrow().get(d.selected() as usize).cloned() else { return };
            let ctxid = a.contexts.first().map(|x| x.0).unwrap_or(2);
            *shown.borrow_mut() = Some((a.app_id, ctxid));
            let me = c.state.borrow().steam_id;
            c.send(Command::LoadInventory { steam_id: me, app_id: a.app_id, context_id: ctxid, language: language(&c) });
        });
    }
    let c = ctx.clone();
    ctx.listen_for(&root, move |_, e| match e {
        Event::InventoryApps { steam_id, result } if *steam_id == c.state.borrow().steam_id => match result {
            Ok(list) => {
                *apps.borrow_mut() = list.clone();
                let names: Vec<String> = list.iter().map(|a| format!("{} ({})", a.name, a.contexts.iter().map(|x| x.2).sum::<u32>())).collect();
                let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                games.set_model(Some(&gtk::StringList::new(&refs)));
                // Pick the Steam inventory (cards, backgrounds) or the first.
                let pick = list.iter().position(|a| a.app_id == 753).unwrap_or(0);
                games.set_selected(u32::MAX);
                games.set_selected(pick as u32);
            }
            Err(e) => count.set_label(&format!("Inventory unavailable: {e}")),
        },
        Event::Inventory(inv) if Some((inv.app_id, inv.context_id)) == *shown.borrow() && inv.steam_id == c.state.borrow().steam_id => {
            while let Some(ch) = grid.first_child() {
                grid.remove(&ch);
            }
            count.set_label(&format!("{} items", inv.total));
            if let Some(err) = &inv.error {
                count.set_label(err);
            }
            for item in &inv.items {
                grid.append(&item_tile(&c, inv.app_id, item));
            }
        }
        _ => {}
    });
    root.upcast()
}

fn item_tile(ctx: &Rcx, app: AppId, item: &model::InventoryItem) -> gtk::Button {
    let pic = gtk::Picture::builder().width_request(96).height_request(96).content_fit(gtk::ContentFit::Contain).build();
    images::set_picture(&pic, vec![model::art::econ(&item.icon, 192)]);
    let name = gtk::Label::builder().label(&item.name).wrap(true).max_width_chars(14).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).justify(gtk::Justification::Center).css_classes(["caption"]).build();
    let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).css_classes(["item-tile"]).build();
    b.append(&pic);
    b.append(&name);
    if item.amount > 1 {
        b.append(&gtk::Label::builder().label(format!("×{}", item.amount)).css_classes(["dim-label", "caption"]).build());
    }
    let btn = gtk::Button::builder().child(&b).css_classes(["flat", "lift"]).tooltip_text(&item.name).build();
    let (c, it) = (ctx.clone(), item.clone());
    btn.connect_clicked(move |w| item_dialog(&c, app, &it, w));
    btn
}

fn item_dialog(ctx: &Rcx, app: AppId, item: &model::InventoryItem, parent: &gtk::Button) {
    let body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).margin_top(12).margin_bottom(18).margin_start(18).margin_end(18).build();
    let pic = gtk::Picture::builder().height_request(200).content_fit(gtk::ContentFit::Contain).build();
    images::set_picture(&pic, vec![model::art::econ(item.icon_large.as_deref().unwrap_or(&item.icon), 330)]);
    body.append(&pic);
    body.append(&gtk::Label::builder().label(&item.name).css_classes(["title-2"]).wrap(true).build());
    body.append(&gtk::Label::builder().label(&item.kind).css_classes(["dim-label"]).wrap(true).build());
    for (line, _) in &item.description {
        if !line.trim().is_empty() {
            body.append(&util::text(line, &[]));
        }
    }
    let flags = format!("{} · {}", if item.tradable { "Tradable" } else { "Not tradable" }, if item.marketable { "Marketable" } else { "Not marketable" });
    body.append(&gtk::Label::builder().label(flags).css_classes(["caption", "dim-label"]).build());
    let price = gtk::Label::builder().css_classes(["heading"]).build();
    body.append(&price);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&util::scrolled(&body)));
    let dialog = adw::Dialog::builder().title(&item.name).content_width(440).content_height(620).child(&tv).build();

    if item.marketable {
        let code = ctx.state.borrow().wallet.map(|(_, c)| c).unwrap_or(1);
        ctx.send(Command::MarketPrice { app_id: app, hash_name: item.market_hash_name.clone(), currency: code, country: ctx.state.borrow().country.clone(), full: false });
        let sell = gtk::Button::builder().label("Sell on the Market…").halign(gtk::Align::Center).css_classes(["pill", "suggested-action"]).build();
        let (c, it, d) = (ctx.clone(), item.clone(), dialog.clone());
        sell.connect_clicked(move |_| sell_dialog(&c, app, &it, &d));
        body.append(&sell);
        let hash = item.market_hash_name.clone();
        ctx.listen_for(&price, move |price, e| {
            if let Event::MarketPrice { app_id, hash_name, result } = e {
                if *app_id == app && *hash_name == hash {
                    price.set_label(&match result {
                        Ok(p) => format!("Starting at {} · median {}", p.lowest.clone().unwrap_or("?".into()), p.median.clone().unwrap_or("?".into())),
                        Err(e) => format!("No price: {e}"),
                    });
                }
            }
        });
    }
    dialog.present(Some(parent));
}

fn sell_dialog(ctx: &Rcx, app: AppId, item: &model::InventoryItem, parent: &adw::Dialog) {
    let d = adw::AlertDialog::new(Some(&format!("Sell {}", item.name)), Some("How much do you want to receive, after Steam's fees? Steam then asks you to confirm the listing in the Steam Mobile app."));
    let entry = gtk::Entry::builder().placeholder_text("You receive, e.g. 0.25").input_purpose(gtk::InputPurpose::Number).build();
    let buyer = gtk::Label::builder().css_classes(["dim-label"]).build();
    let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
    b.append(&entry);
    b.append(&buyer);
    d.set_extra_child(Some(&b));
    d.add_responses(&[("cancel", "Cancel"), ("sell", "List it")]);
    d.set_response_appearance("sell", adw::ResponseAppearance::Suggested);
    d.set_response_enabled("sell", false);
    let parse = |t: &str| -> Option<u64> {
        let v: f64 = t.trim().replace(',', ".").parse().ok()?;
        (v > 0.0 && v < 100_000.0).then(|| (v * 100.0).round() as u64)
    };
    {
        let (c, d2, buyer) = (ctx.clone(), d.clone(), buyer.clone());
        entry.connect_changed(move |e| match parse(&e.text()) {
            Some(cents) => {
                let rules = c.state.borrow().fee_rules.clone();
                let pays = model::fees::buyer_pays(cents, model::fees::DEFAULT_GAME, &rules);
                buyer.set_label(&format!("Buyers pay {}", money(&c, pays)));
                d2.set_response_enabled("sell", true);
            }
            None => {
                buyer.set_label("");
                d2.set_response_enabled("sell", false);
            }
        });
    }
    let (c, it) = (ctx.clone(), item.clone());
    d.connect_response(Some("sell"), move |_, _| {
        if let Some(cents) = parse(&entry.text()) {
            c.send(Command::SellItem { app_id: app, context_id: it.context_id, asset_id: it.asset_id, amount: 1, receive: cents });
        }
    });
    let c = ctx.clone();
    let asset = item.asset_id;
    ctx.listen_for(&d, move |_, e| {
        if let Event::ItemListed { asset_id, result } = e {
            if *asset_id == asset {
                match result {
                    Ok(true) => c.toast("Listed. Confirm it in the Steam Mobile app."),
                    Ok(false) => c.toast("Listed on the Market"),
                    Err(e) => c.toast(&format!("Not listed: {e}")),
                }
            }
        }
    });
    d.present(Some(parent));
}

// ------------------------------------------------------------- market

fn market_view(ctx: &Rcx) -> gtk::Widget {
    let search = gtk::SearchEntry::builder().placeholder_text("Search the Community Market").hexpand(true).build();
    let results = group_list();
    let results_group = adw::PreferencesGroup::builder().title("Results").visible(false).build();
    results_group.add(&results);
    let listings = group_list();
    let listings_group = adw::PreferencesGroup::builder().title("My listings").build();
    listings_group.add(&listings);
    let orders = group_list();
    let orders_group = adw::PreferencesGroup::builder().title("My buy orders").visible(false).build();
    orders_group.add(&orders);
    let wallet = gtk::Label::builder().xalign(0.0).css_classes(["title-4"]).build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 18);
    body.append(&wallet);
    body.append(&search);
    body.append(&results_group);
    body.append(&listings_group);
    body.append(&orders_group);
    let root = util::scrolled(&util::clamp(&body, 900));
    {
        let c = ctx.clone();
        search.connect_activate(move |s| {
            let q = s.text().trim().to_string();
            if !q.is_empty() {
                c.send(Command::MarketSearch { query: q, app: None, start: 0 });
            }
        });
    }
    let c = ctx.clone();
    ctx.listen_for(&root, move |_, e| match e {
        Event::Wallet { balance, currency, pending } => {
            let iso = model::currency(*currency).0;
            let mut t = format!("Wallet: {}", model::format_price(*balance, iso));
            if *pending > 0 {
                t.push_str(&format!(" (+{} pending)", model::format_price(*pending, iso)));
            }
            wallet.set_label(&t);
        }
        Event::MarketSearch { result, .. } => {
            results.remove_all();
            results_group.set_visible(true);
            match result {
                Ok((items, total)) => {
                    results_group.set_description(Some(&format!("{total} matches")));
                    for r in items {
                        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&r.name)).subtitle(glib::markup_escape_text(&format!("{} · {} listed", r.app_name, r.listings))).activatable(true).build();
                        let pic = gtk::Picture::builder().width_request(48).height_request(48).content_fit(gtk::ContentFit::Contain).build();
                        images::set_picture(&pic, vec![model::art::econ(&r.icon, 96)]);
                        row.add_prefix(&pic);
                        row.add_suffix(&gtk::Label::builder().label(&r.price).css_classes(["store-price"]).build());
                        let url = format!("https://steamcommunity.com/market/listings/{}/{}", r.app_id, glib::Uri::escape_string(&r.hash_name, None, false));
                        row.connect_activated(move |_| util::open_url(&url));
                        results.append(&row);
                    }
                }
                Err(e) => results.append(&adw::ActionRow::builder().title(glib::markup_escape_text(e)).build()),
            }
        }
        Event::MyListings(r) => {
            listings.remove_all();
            orders.remove_all();
            match r {
                Ok(l) => {
                    for x in &l.listings {
                        let row = adw::ActionRow::builder()
                            .title(glib::markup_escape_text(&x.name))
                            .subtitle(glib::markup_escape_text(&format!("{} · buyer pays {} · you receive {}", x.game, money(&c, x.buyer_pays), money(&c, x.you_receive))))
                            .build();
                        let rm = gtk::Button::builder().label("Remove").valign(gtk::Align::Center).css_classes(["flat"]).build();
                        let (c2, lid) = (c.clone(), x.listing_id);
                        rm.connect_clicked(move |b| {
                            b.set_sensitive(false);
                            c2.send(Command::CancelListing { listing_id: lid });
                        });
                        row.add_suffix(&rm);
                        listings.append(&row);
                    }
                    if l.listings.is_empty() {
                        listings.append(&adw::ActionRow::builder().title("Nothing listed").build());
                    }
                    orders_group.set_visible(!l.buy_orders.is_empty());
                    for o in &l.buy_orders {
                        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&o.name)).subtitle(format!("{} × {}", o.remaining, money(&c, o.price))).build();
                        let rm = gtk::Button::builder().label("Cancel").valign(gtk::Align::Center).css_classes(["flat"]).build();
                        let (c2, oid) = (c.clone(), o.order_id);
                        rm.connect_clicked(move |b| {
                            b.set_sensitive(false);
                            c2.send(Command::CancelBuyOrder { order_id: oid });
                        });
                        row.add_suffix(&rm);
                        orders.append(&row);
                    }
                }
                Err(e) => listings.append(&adw::ActionRow::builder().title(glib::markup_escape_text(e)).build()),
            }
        }
        Event::ListingCancelled { result, .. } | Event::BuyOrderCancelled { result, .. } => {
            if let Err(e) = result {
                c.toast(&format!("Couldn't cancel: {e}"));
            }
            c.send(Command::LoadMyListings);
        }
        Event::ItemListed { .. } => c.send(Command::LoadMyListings),
        _ => {}
    });
    root.upcast()
}

// ------------------------------------------------------------- trades

fn trades_view(ctx: &Rcx) -> gtk::Widget {
    let received = group_list();
    let sent = group_list();
    let rg = adw::PreferencesGroup::builder().title("Offers for you").build();
    rg.add(&received);
    let sg = adw::PreferencesGroup::builder().title("Offers you sent").build();
    sg.add(&sent);
    let refresh = gtk::Button::builder().icon_name("view-refresh-symbolic").tooltip_text("Refresh").css_classes(["flat"]).build();
    rg.set_header_suffix(Some(&refresh));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 18);
    body.append(&rg);
    body.append(&sg);
    let root = util::scrolled(&util::clamp(&body, 900));
    {
        let c = ctx.clone();
        refresh.connect_clicked(move |_| c.send(Command::LoadTradeOffers { language: language(&c) }));
    }
    let c = ctx.clone();
    ctx.listen_for(&root, move |_, e| match e {
        Event::TradeOffers(r) => {
            received.remove_all();
            sent.remove_all();
            match r {
                Ok(t) => {
                    for (offers, list, mine) in [(&t.received, &received, false), (&t.sent, &sent, true)] {
                        let active: Vec<_> = offers.iter().filter(|o| matches!(o.state, TradeState::Active | TradeState::NeedsConfirmation | TradeState::InEscrow)).collect();
                        for o in &active {
                            list.append(&offer_row(&c, o, mine));
                        }
                        if active.is_empty() {
                            list.append(&adw::ActionRow::builder().title("No open offers").build());
                        }
                    }
                }
                Err(e) => received.append(&adw::ActionRow::builder().title(glib::markup_escape_text(e)).build()),
            }
        }
        Event::TradeOfferAnswered { result, .. } => {
            match result {
                Ok(true) => c.toast("Now confirm it in the Steam Mobile app"),
                Ok(false) => c.toast("Done"),
                Err(e) => c.toast(&format!("Trade offer: {e}")),
            }
            c.send(Command::LoadTradeOffers { language: language(&c) });
        }
        _ => {}
    });
    root.upcast()
}

fn offer_row(ctx: &Rcx, o: &model::TradeOffer, mine: bool) -> adw::ExpanderRow {
    let partner = ctx.state.borrow().persona(o.partner).display_name();
    let title = if mine { format!("To {partner}") } else { format!("From {partner}") };
    let sub = format!("You give {} item(s), you get {} item(s){}", o.give.len(), o.get.len(), if o.state == TradeState::NeedsConfirmation { " · waiting for mobile confirmation" } else { "" });
    let row = adw::ExpanderRow::builder().title(glib::markup_escape_text(&title)).subtitle(glib::markup_escape_text(&sub)).build();
    if !o.message.is_empty() {
        row.add_row(&adw::ActionRow::builder().title("Message").subtitle(glib::markup_escape_text(&o.message)).build());
    }
    for (label, items) in [("You give", &o.give), ("You get", &o.get)] {
        for it in items {
            let r = adw::ActionRow::builder().title(glib::markup_escape_text(&it.item.name)).subtitle(label).build();
            let pic = gtk::Picture::builder().width_request(40).height_request(40).content_fit(gtk::ContentFit::Contain).build();
            images::set_picture(&pic, vec![model::art::econ(&it.item.icon, 96)]);
            r.add_prefix(&pic);
            row.add_row(&r);
        }
    }
    let buttons = gtk::Box::builder().spacing(8).valign(gtk::Align::Center).build();
    let mut acts = vec![];
    if mine {
        acts.push(("Cancel", TradeAction::Cancel, "destructive-action"));
    } else {
        acts.push(("Decline", TradeAction::Decline, "flat"));
        acts.push(("Accept", TradeAction::Accept, "suggested-action"));
    }
    for (label, action, class) in acts {
        let b = gtk::Button::builder().label(label).css_classes([class]).build();
        let (c, id, partner_id, row2) = (ctx.clone(), o.id, o.partner, row.clone());
        let partner = partner.clone();
        b.connect_clicked(move |_| {
            let verb = label.to_lowercase();
            let d = adw::AlertDialog::new(Some(&format!("{label} this trade offer?")), Some(&format!("The offer with {partner} will be {verb}ed.")));
            d.add_responses(&[("no", "Back"), ("yes", label)]);
            d.set_response_appearance("yes", if action == TradeAction::Accept { adw::ResponseAppearance::Suggested } else { adw::ResponseAppearance::Destructive });
            let c2 = c.clone();
            d.connect_response(Some("yes"), move |_, _| c2.send(Command::RespondTradeOffer { id, partner: partner_id, action }));
            d.present(Some(&row2));
        });
        buttons.append(&b);
    }
    row.add_suffix(&buttons);
    row
}

// ------------------------------------------------------------- notifications

fn notifications_view(ctx: &Rcx) -> gtk::Widget {
    let list = group_list();
    let group = adw::PreferencesGroup::builder().title("Notifications").build();
    let read = gtk::Button::builder().label("Mark all read").css_classes(["flat"]).build();
    group.set_header_suffix(Some(&read));
    group.add(&list);
    let root = util::scrolled(&util::clamp(&group, 900));
    {
        let c = ctx.clone();
        read.connect_clicked(move |_| c.send(Command::MarkNotificationsRead { ids: Vec::new() }));
    }
    let c = ctx.clone();
    ctx.listen_for(&root, move |_, e| {
        if let Event::Notifications(n) = e {
            list.remove_all();
            let st = c.state.borrow();
            let mut extra = Vec::new();
            if n.pending_friends > 0 {
                extra.push(format!("{} friend request(s)", n.pending_friends));
            }
            if n.pending_gifts > 0 {
                extra.push(format!("{} gift(s) waiting", n.pending_gifts));
            }
            if n.confirmations > 0 {
                extra.push(format!("{} confirmation(s) in the Steam Mobile app", n.confirmations));
            }
            group.set_description((!extra.is_empty()).then(|| extra.join(" · ")).as_deref());
            for x in n.items.iter().take(50) {
                let who = x.from.map(|f| st.persona(f).display_name());
                let game = x.app_id.and_then(|a| st.app_name(a).map(str::to_string));
                let text = x.text.clone().or_else(|| game.clone()).unwrap_or_else(|| notification_kind(x.kind).to_string());
                let title = match &who {
                    Some(w) => format!("{w}: {text}"),
                    None => text,
                };
                let row = adw::ActionRow::builder().title(glib::markup_escape_text(&title)).subtitle(format!("{} · {}", notification_kind(x.kind), util::ago(x.time))).build();
                if !x.read {
                    row.add_prefix(&gtk::Image::from_icon_name("mail-unread-symbolic"));
                }
                list.append(&row);
            }
            if n.items.is_empty() {
                list.append(&adw::ActionRow::builder().title("You're all caught up").build());
            }
        }
    });
    root.upcast()
}

/// Steam's notification types, in words.
fn notification_kind(k: i32) -> &'static str {
    match k {
        1 => "Gift",
        2 => "Comment",
        3 => "Item",
        4 => "Friend invite",
        5 => "Major sale",
        6 => "Pre-load",
        7 => "Wishlist",
        8 => "Trade offer",
        9 => "General",
        10 => "Help request",
        11 => "Asynchronous game",
        12 => "Chat message",
        13 => "Moderator message",
        14 => "Parental",
        15 => "Family invite",
        16 => "Family purchase request",
        _ => "Notification",
    }
}
