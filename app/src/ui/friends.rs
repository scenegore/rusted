//! Friends and chat: the friends list (requests, in-game, online, offline),
//! one-to-one chat with history and typing notices, group chats, adding
//! people, and the usual friend actions.

use crate::ctx::{Debounce, Rcx, Route};
use crate::{images, util};
use adw::prelude::*;
use client::{ChatTarget, Command, Event};
use gtk::glib;
use model::{PersonaState, Relationship, SteamId};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub struct Friends {
    pub widget: gtk::Widget,
    open: RefCell<Option<Rc<dyn Fn(ChatTarget)>>>,
}

impl Friends {
    pub fn open_chat(&self, id: SteamId) {
        let f = self.open.borrow().clone();
        if let Some(f) = f {
            f(ChatTarget::Friend(id));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Section {
    Requests,
    InGame,
    Online,
    Groups,
    Offline,
}

impl Section {
    fn title(self) -> &'static str {
        match self {
            Section::Requests => "Friend requests",
            Section::InGame => "In game",
            Section::Online => "Online",
            Section::Groups => "Group chats",
            Section::Offline => "Offline",
        }
    }
}

pub fn build(ctx: &Rcx) -> Rc<Friends> {
    // ---------------- sidebar
    let search = gtk::SearchEntry::builder().placeholder_text("Search friends").hexpand(true).build();
    let add = gtk::Button::builder().icon_name("list-add-symbolic").tooltip_text("Add a friend").css_classes(["flat"]).build();
    let top = gtk::Box::builder().spacing(6).margin_start(8).margin_end(8).margin_top(8).margin_bottom(8).build();
    top.append(&search);
    top.append(&add);
    let list = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).build();
    list.set_header_func(|row, before| {
        let part = |r: &gtk::ListBoxRow, i: usize| r.widget_name().split('|').nth(i).unwrap_or("").to_string();
        if before.is_none_or(|b| part(b, 0) != part(row, 0)) {
            let title = part(row, 2);
            row.set_header(Some(&gtk::Label::builder().label(title).xalign(0.0).margin_start(12).margin_top(12).margin_bottom(4).css_classes(["heading", "dim-label"]).build()));
        } else {
            row.set_header(None::<&gtk::Widget>);
        }
    });
    let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 0);
    sidebar.append(&top);
    sidebar.append(&util::scrolled(&list));
    sidebar.set_width_request(280);

    // ---------------- chat pane
    let chat_avatar = adw::Avatar::new(40, None, true);
    let chat_name = gtk::Label::builder().xalign(0.0).css_classes(["heading"]).build();
    let chat_status = gtk::Label::builder().xalign(0.0).css_classes(["dim-label", "caption"]).ellipsize(gtk::pango::EllipsizeMode::End).build();
    let names = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).valign(gtk::Align::Center).build();
    names.append(&chat_name);
    names.append(&chat_status);
    let join = gtk::Button::builder().label("Join game").visible(false).css_classes(["pill", "suggested-action"]).valign(gtk::Align::Center).build();
    let profile = gtk::Button::builder().icon_name("avatar-default-symbolic").tooltip_text("View profile").css_classes(["flat"]).valign(gtk::Align::Center).build();
    let more = gtk::MenuButton::builder().icon_name("view-more-symbolic").tooltip_text("More").css_classes(["flat"]).valign(gtk::Align::Center).build();
    let head = gtk::Box::builder().spacing(12).margin_start(12).margin_end(12).margin_top(8).margin_bottom(8).build();
    head.append(&chat_avatar);
    head.append(&names);
    head.append(&join);
    head.append(&profile);
    head.append(&more);

    let messages = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).margin_start(12).margin_end(12).margin_top(12).margin_bottom(12).valign(gtk::Align::End).build();
    let scroller = gtk::ScrolledWindow::builder().child(&messages).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build();
    util::smooth_wheel(&scroller);
    let typing = gtk::Label::builder().xalign(0.0).css_classes(["dim-label", "caption"]).margin_start(14).build();
    let entry = gtk::Entry::builder().placeholder_text("Message").hexpand(true).build();
    let send = gtk::Button::builder().icon_name("document-send-symbolic").tooltip_text("Send").css_classes(["suggested-action", "circular"]).build();
    let compose = gtk::Box::builder().spacing(8).margin_start(12).margin_end(12).margin_top(6).margin_bottom(12).build();
    compose.append(&entry);
    compose.append(&send);

    let chat = gtk::Box::new(gtk::Orientation::Vertical, 0);
    chat.append(&head);
    chat.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    chat.append(&scroller);
    chat.append(&typing);
    chat.append(&compose);
    let pane = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).build();
    pane.add_named(&adw::StatusPage::builder().icon_name("user-available-symbolic").title("Pick a friend to chat").build(), Some("none"));
    pane.add_named(&chat, Some("chat"));

    let paned = gtk::Paned::builder().start_child(&sidebar).end_child(&pane).shrink_start_child(false).resize_start_child(false).position(300).build();
    let friends = Rc::new(Friends { widget: paned.clone().upcast(), open: RefCell::new(None) });

    let current: Rc<Cell<Option<ChatTarget>>> = Rc::default();
    let filter: Rc<RefCell<String>> = Rc::default();
    let groups: Rc<RefCell<Vec<model::ChatGroup>>> = Rc::default();

    // ---------------- sidebar contents
    let fill_list = {
        let (ctx, list, filter, groups, current) = (ctx.clone(), list.clone(), filter.clone(), groups.clone(), current.clone());
        move || {
            let st = ctx.state.borrow();
            let text = filter.borrow().to_lowercase();
            let mut rows: Vec<(Section, String, gtk::ListBoxRow)> = Vec::new();
            for (id, rel) in &st.friends {
                let p = st.persona(*id);
                let name = p.display_name();
                if !text.is_empty() && !name.to_lowercase().contains(&text) {
                    continue;
                }
                let section = match rel {
                    Relationship::RequestRecipient => Section::Requests,
                    Relationship::Friend if p.in_game() => Section::InGame,
                    Relationship::Friend if p.state != PersonaState::Offline => Section::Online,
                    Relationship::Friend => Section::Offline,
                    _ => continue,
                };
                let status = match section {
                    Section::Requests => "Wants to be your friend".to_string(),
                    Section::InGame => format!("Playing {}", p.game_name.clone().or_else(|| p.game_app_id.and_then(|a| st.app_name(a).map(str::to_string))).unwrap_or_else(|| "a game".into())),
                    Section::Online => match p.state {
                        PersonaState::Away | PersonaState::Snooze => "Away".into(),
                        PersonaState::Busy => "Busy".into(),
                        _ => "Online".into(),
                    },
                    _ => p.last_logoff.map(|t| format!("Last online {}", util::ago(t))).unwrap_or_else(|| "Offline".into()),
                };
                let unread = st.unread.get(id).copied().unwrap_or(0);
                let row = person_row(&ctx, *id, &name, &status, section, p.avatar_hash.as_deref(), unread);
                rows.push((section, name.to_lowercase(), row));
            }
            for g in groups.borrow().iter() {
                if !text.is_empty() && !g.name.to_lowercase().contains(&text) {
                    continue;
                }
                let row = adw::ActionRow::builder().title(glib::markup_escape_text(&g.name)).subtitle(glib::markup_escape_text(&format!("{} online", g.active_members))).activatable(true).build();
                let av = adw::Avatar::new(32, Some(&g.name), true);
                if !g.avatar.is_empty() {
                    images::set_avatar(&av, g.avatar.clone());
                }
                row.add_prefix(&av);
                if g.unread {
                    row.add_suffix(&gtk::Image::from_icon_name("mail-unread-symbolic"));
                }
                let r: gtk::ListBoxRow = row.upcast();
                r.set_widget_name(&format!("{}|g{}|{}", Section::Groups as u8, g.id, Section::Groups.title()));
                rows.push((Section::Groups, g.name.to_lowercase(), r));
            }
            rows.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
            list.remove_all();
            for (_, _, r) in rows {
                list.append(&r);
            }
            // Keep the open chat selected.
            let _ = current.get();
        }
    };
    let fill_list = Rc::new(fill_list);
    {
        let (f, fl) = (filter.clone(), fill_list.clone());
        search.connect_search_changed(move |s| {
            *f.borrow_mut() = s.text().to_string();
            fl();
        });
    }

    // ---------------- showing a conversation
    let render = {
        let (ctx, messages, scroller, chat_name, chat_status, chat_avatar, join, typing, current, groups) =
            (ctx.clone(), messages.clone(), scroller.clone(), chat_name.clone(), chat_status.clone(), chat_avatar.clone(), join.clone(), typing.clone(), current.clone(), groups.clone());
        let shown = Cell::new((None, 0));
        move || {
            let Some(target) = current.get() else { return };
            while let Some(c) = messages.first_child() {
                messages.remove(&c);
            }
            let st = ctx.state.borrow();
            let me = st.steam_id;
            match target {
                ChatTarget::Friend(id) => {
                    let p = st.persona(id);
                    chat_name.set_label(&p.display_name());
                    chat_avatar.set_text(Some(&p.display_name()));
                    images::set_avatar(&chat_avatar, model::art::avatar(p.avatar_hash.as_deref()));
                    chat_status.set_label(&if p.in_game() { format!("Playing {}", p.game_name.clone().unwrap_or_default()) } else { format!("{:?}", p.state) });
                    join.set_visible(p.join_args().is_some() && p.game_app_id.is_some());
                    typing.set_label(if st.is_typing(id) { &"is typing…" } else { "" });
                    for m in st.chats.get(&id).map(|v| v.as_slice()).unwrap_or(&[]) {
                        let text = if m.text.is_empty() && m.invite.is_some() { "Sent a game invite".to_string() } else { m.text.clone() };
                        messages.append(&bubble(&text, m.from == me, m.time));
                    }
                }
                ChatTarget::Group { group, room } => {
                    let g = groups.borrow().iter().find(|g| g.id == group).cloned();
                    let gname = g.as_ref().map(|g| g.name.clone()).unwrap_or_default();
                    let rname = g.as_ref().and_then(|g| g.rooms.iter().find(|r| r.id == room)).map(|r| r.name.clone()).unwrap_or_default();
                    chat_name.set_label(&gname);
                    chat_avatar.set_text(Some(&gname));
                    chat_status.set_label(&format!("#{rname}"));
                    join.set_visible(false);
                    typing.set_label("");
                    for m in st.group_messages.get(&(group, room)).map(|v| v.as_slice()).unwrap_or(&[]) {
                        let who = st.persona(m.sender).display_name();
                        let text = if m.sender == me { m.text.clone() } else { format!("{who}: {}", m.text) };
                        messages.append(&bubble(&text, m.sender == me, m.time as u64));
                    }
                }
            }
            if messages.first_child().is_none() {
                messages.append(&gtk::Label::builder().label("No messages yet. Say hi!").css_classes(["dim-label"]).build());
            }
            // One more message in the same chat: it pops in.
            let n = messages.observe_children().n_items();
            let before = shown.replace((Some(target), n));
            if before.0 == Some(target) && n == before.1 + 1 {
                messages.last_child().inspect(|m| m.add_css_class("rise-in"));
            }
            // Scroll to the newest after layout.
            let s = scroller.clone();
            glib::idle_add_local_once(move || {
                let adj = s.vadjustment();
                adj.set_value(adj.upper());
            });
        }
    };
    let render = Rc::new(render);

    let open = {
        let (ctx, current, pane, render, fill_list, more) = (ctx.clone(), current.clone(), pane.clone(), render.clone(), fill_list.clone(), more.clone());
        move |t: ChatTarget| {
            current.set(Some(t));
            pane.set_visible_child_name("chat");
            match t {
                ChatTarget::Friend(id) => {
                    ctx.state.borrow_mut().unread.remove(&id);
                    ctx.send(Command::LoadHistory { friend: id });
                    more.set_menu_model(Some(&friend_menu()));
                    more.set_visible(true);
                }
                ChatTarget::Group { group, room } => {
                    ctx.send(Command::LoadGroupHistory { group, room, before: None });
                    more.set_visible(false);
                }
            }
            render();
            fill_list();
        }
    };
    let open: Rc<dyn Fn(ChatTarget)> = Rc::new(open);
    *friends.open.borrow_mut() = Some(open.clone());
    {
        let (o, groups) = (open.clone(), groups.clone());
        list.connect_row_activated(move |_, row| {
            let name = row.widget_name().split('|').nth(1).unwrap_or("").to_string();
            if let Some(g) = name.strip_prefix('g').and_then(|s| s.parse::<u64>().ok()) {
                let room = groups.borrow().iter().find(|x| x.id == g).map(|x| x.default_room).unwrap_or(0);
                o(ChatTarget::Group { group: g, room });
            } else if let Ok(id) = name.parse::<SteamId>() {
                o(ChatTarget::Friend(id));
            }
        });
    }

    // ---------------- sending
    let last_typing = Rc::new(Cell::new(0u64));
    let do_send = {
        let (ctx, entry, current) = (ctx.clone(), entry.clone(), current.clone());
        move || {
            let text = entry.text().trim().to_string();
            let Some(t) = current.get() else { return };
            if text.is_empty() {
                return;
            }
            entry.set_text("");
            match t {
                ChatTarget::Friend(_) => ctx.send(Command::SendChat { to: t, text }),
                ChatTarget::Group { group, room } => ctx.send(Command::SendGroupMessage { group, room, text }),
            }
        }
    };
    let do_send = Rc::new(do_send);
    {
        let s = do_send.clone();
        send.connect_clicked(move |_| s());
        entry.connect_activate(move |_| do_send());
    }
    {
        let (ctx, current, last) = (ctx.clone(), current.clone(), last_typing.clone());
        entry.connect_changed(move |e| {
            if let (Some(ChatTarget::Friend(id)), false) = (current.get(), e.text().is_empty()) {
                let now = util::now();
                if now.saturating_sub(last.get()) >= 5 {
                    last.set(now);
                    ctx.send(Command::Typing { to: id });
                }
            }
        });
    }

    // ---------------- header actions
    {
        let (c, cur) = (ctx.clone(), current.clone());
        profile.connect_clicked(move |_| {
            if let Some(ChatTarget::Friend(id)) = cur.get() {
                c.go(Route::Profile(id));
            }
        });
    }
    {
        let (c, cur) = (ctx.clone(), current.clone());
        join.connect_clicked(move |_| {
            let Some(ChatTarget::Friend(id)) = cur.get() else { return };
            let p = c.state.borrow().persona(id);
            let (Some(app_id), Some(connect)) = (p.game_app_id, p.join_args()) else { return };
            let game = c.local.borrow().games.iter().find(|g| g.app_id == app_id).cloned();
            match game {
                Some(g) => c.send(Command::Launch { app_id, install_dir: g.install_dir, args: client::LaunchArgs { connect, ..Default::default() } }),
                None => {
                    c.toast("Install the game first");
                    c.go(Route::Game(app_id));
                }
            }
        });
    }
    friend_actions(ctx, &paned, &current);
    {
        let (c, p) = (ctx.clone(), paned.clone());
        add.connect_clicked(move |_| add_friend(&c, &p));
    }

    // ---------------- events
    let deb_list = Debounce::default();
    {
        let (c, current, render, fill_list, groups) = (ctx.clone(), current.clone(), render.clone(), fill_list.clone(), groups.clone());
        ctx.listen(move |e| {
            match e {
                Event::LoggedIn { .. } => c.send(Command::LoadChatGroups),
                Event::ChatGroups(Ok(g)) => {
                    *groups.borrow_mut() = g.clone();
                }
                _ => {}
            }
            let relevant_list = matches!(e, Event::Friends(_) | Event::Personas(_) | Event::Message(_) | Event::ChatGroups(_) | Event::GroupMessage(_) | Event::AppNames(_));
            if relevant_list {
                let f = fill_list.clone();
                deb_list.run(300, move || f());
            }
            let chat_changed = match (current.get(), e) {
                (Some(ChatTarget::Friend(id)), Event::Message(m)) => m.friend == id,
                (Some(ChatTarget::Friend(id)), Event::History { friend, .. }) => *friend == id,
                (Some(ChatTarget::Friend(id)), Event::Typing { from }) => *from == id,
                (Some(ChatTarget::Friend(id)), Event::Personas(ps)) => ps.iter().any(|p| p.steam_id == id),
                (Some(ChatTarget::Group { group, room }), Event::GroupMessage(m)) => m.group == group && m.room == room,
                (Some(ChatTarget::Group { group, room: r }), Event::GroupHistory { group: g, room, .. }) => *g == group && *room == r,
                _ => false,
            };
            if chat_changed {
                if let (Some(ChatTarget::Friend(id)), Event::Message(_)) = (current.get(), e) {
                    c.state.borrow_mut().unread.remove(&id);
                }
                render();
            }
        });
    }
    // The typing notice fades after a few seconds.
    {
        let (c, typing, current) = (ctx.clone(), typing.clone(), current.clone());
        glib::timeout_add_seconds_local(2, move || {
            if let Some(ChatTarget::Friend(id)) = current.get() {
                if !c.state.borrow().is_typing(id) {
                    typing.set_label("");
                }
            }
            glib::ControlFlow::Continue
        });
    }
    friends
}

fn person_row(ctx: &Rcx, id: SteamId, name: &str, status: &str, section: Section, avatar_hash: Option<&str>, unread: usize) -> gtk::ListBoxRow {
    let row = adw::ActionRow::builder().title(glib::markup_escape_text(name)).subtitle(glib::markup_escape_text(status)).activatable(true).build();
    let av = adw::Avatar::new(32, Some(name), true);
    images::set_avatar(&av, model::art::avatar(avatar_hash));
    row.add_prefix(&av);
    match section {
        Section::InGame => row.add_css_class("persona-ingame"),
        Section::Online => row.add_css_class("persona-online"),
        Section::Offline => row.add_css_class("persona-offline"),
        _ => {}
    }
    if section == Section::Requests {
        let accept = gtk::Button::builder().icon_name("object-select-symbolic").tooltip_text("Accept").valign(gtk::Align::Center).css_classes(["flat", "success"]).build();
        let ignore = gtk::Button::builder().icon_name("window-close-symbolic").tooltip_text("Ignore").valign(gtk::Align::Center).css_classes(["flat", "error"]).build();
        let c = ctx.clone();
        accept.connect_clicked(move |_| c.send(Command::AddFriend { steam_id: id }));
        let c = ctx.clone();
        ignore.connect_clicked(move |_| c.send(Command::RemoveFriend { steam_id: id }));
        row.add_suffix(&accept);
        row.add_suffix(&ignore);
    }
    if unread > 0 {
        row.add_suffix(&gtk::Label::builder().label(unread.to_string()).css_classes(["capsule-badge"]).valign(gtk::Align::Center).build());
    }
    let r: gtk::ListBoxRow = row.upcast();
    r.set_widget_name(&format!("{}|{id}|{}", section as u8, section.title()));
    r
}

fn bubble(text: &str, mine: bool, time: u64) -> gtk::Box {
    let label = gtk::Label::builder().label(text).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).xalign(0.0).selectable(true).max_width_chars(60).build();
    let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["chat-bubble"]).halign(if mine { gtk::Align::End } else { gtk::Align::Start }).build();
    if mine {
        b.add_css_class("mine");
    }
    b.append(&label);
    b.set_tooltip_text(Some(&util::clock(time)));
    b
}

fn friend_menu() -> gtk::gio::Menu {
    let m = gtk::gio::Menu::new();
    m.append(Some("Set nickname…"), Some("friends.nickname"));
    m.append(Some("Remove friend"), Some("friends.remove"));
    m.append(Some("Block all communication"), Some("friends.block"));
    m
}

fn friend_actions(ctx: &Rcx, root: &gtk::Paned, current: &Rc<Cell<Option<ChatTarget>>>) {
    let group = gtk::gio::SimpleActionGroup::new();
    let friend = {
        let current = current.clone();
        move || match current.get() {
            Some(ChatTarget::Friend(id)) => Some(id),
            _ => None,
        }
    };
    let confirm = |root: &gtk::Paned, title: String, body: &str, label: &str, f: Box<dyn Fn()>| {
        let d = adw::AlertDialog::new(Some(&title), Some(body));
        d.add_responses(&[("cancel", "Cancel"), ("ok", label)]);
        d.set_response_appearance("ok", adw::ResponseAppearance::Destructive);
        d.connect_response(Some("ok"), move |_, _| f());
        d.present(Some(root));
    };
    {
        let (c, r, f) = (ctx.clone(), root.clone(), friend.clone());
        let a = gtk::gio::SimpleAction::new("remove", None);
        a.connect_activate(move |_, _| {
            let Some(id) = f() else { return };
            let name = c.state.borrow().persona(id).display_name();
            let c2 = c.clone();
            confirm(&r, format!("Remove {name}?"), "They won't be told.", "Remove", Box::new(move || c2.send(Command::RemoveFriend { steam_id: id })));
        });
        group.add_action(&a);
    }
    {
        let (c, r, f) = (ctx.clone(), root.clone(), friend.clone());
        let a = gtk::gio::SimpleAction::new("block", None);
        a.connect_activate(move |_, _| {
            let Some(id) = f() else { return };
            let name = c.state.borrow().persona(id).display_name();
            let c2 = c.clone();
            confirm(&r, format!("Block {name}?"), "You won't get messages, invites or requests from them.", "Block", Box::new(move || c2.send(Command::BlockFriend { steam_id: id, block: true })));
        });
        group.add_action(&a);
    }
    {
        let (c, r, f) = (ctx.clone(), root.clone(), friend);
        let a = gtk::gio::SimpleAction::new("nickname", None);
        a.connect_activate(move |_, _| {
            let Some(id) = f() else { return };
            let d = adw::AlertDialog::new(Some("Nickname"), Some("Only you see it. Leave empty to remove it."));
            let e = gtk::Entry::builder().text(c.state.borrow().persona(id).nickname.unwrap_or_default()).build();
            d.set_extra_child(Some(&e));
            d.add_responses(&[("cancel", "Cancel"), ("save", "Save")]);
            d.set_response_appearance("save", adw::ResponseAppearance::Suggested);
            let c2 = c.clone();
            d.connect_response(Some("save"), move |_, _| {
                let n = e.text().trim().to_string();
                c2.send(Command::SetNickname { steam_id: id, nickname: (!n.is_empty()).then_some(n) });
            });
            d.present(Some(&r));
        });
        group.add_action(&a);
    }
    root.insert_action_group("friends", Some(&group));
}

/// Find people by name, or add by SteamID64 / profile link.
fn add_friend(ctx: &Rcx, parent: &gtk::Paned) {
    let dialog = adw::Dialog::builder().title("Add a friend").content_width(480).content_height(560).build();
    let search = gtk::SearchEntry::builder().placeholder_text("Name, SteamID64 or profile link").hexpand(true).build();
    let results = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).margin_top(12).margin_bottom(12).margin_start(12).margin_end(12).build();
    b.append(&search);
    b.append(&util::scrolled(&results));
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&b));
    dialog.set_child(Some(&tv));
    {
        let c = ctx.clone();
        search.connect_activate(move |s| {
            let t = s.text().trim().to_string();
            // A SteamID64, maybe inside a profile link.
            let digits: String = t.rsplit('/').find(|p| !p.is_empty()).unwrap_or("").to_string();
            if let Some(id) = digits.parse::<u64>().ok().filter(|id| *id > 76561197960265728) {
                c.send(Command::AddFriend { steam_id: id });
                c.toast("Friend request sent");
            } else if !t.is_empty() {
                c.send(Command::SearchUsers { text: t, page: 1 });
            }
        });
    }
    let c = ctx.clone();
    ctx.listen_for(&results, move |results, e| {
        if let Event::UserSearch(r) = e {
            results.remove_all();
            match r {
                Ok(found) => {
                    for u in &found.users {
                        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&u.name)).subtitle(glib::markup_escape_text(u.details.lines().next().unwrap_or(""))).build();
                        let av = adw::Avatar::new(36, Some(&u.name), true);
                        images::set_avatar(&av, u.avatar.clone());
                        row.add_prefix(&av);
                        let addb = gtk::Button::builder().label("Add").valign(gtk::Align::Center).css_classes(["pill"]).build();
                        let (c2, id) = (c.clone(), u.steam_id);
                        addb.connect_clicked(move |btn| {
                            c2.send(Command::AddFriend { steam_id: id });
                            btn.set_label("Sent");
                            btn.set_sensitive(false);
                        });
                        row.add_suffix(&addb);
                        results.append(&row);
                    }
                    if found.users.is_empty() {
                        results.append(&adw::ActionRow::builder().title("Nobody found").build());
                    }
                }
                Err(e) => results.append(&adw::ActionRow::builder().title("Search failed").subtitle(glib::markup_escape_text(e)).build()),
            }
        }
    });
    dialog.present(Some(parent));
}
