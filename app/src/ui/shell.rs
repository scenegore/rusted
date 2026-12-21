//! The signed-in window: Library, Store, Community, Friends and Downloads
//! as tabs in the header, one back button, and the account menu.

use crate::ctx::{Rcx, Route};
use crate::images;
use adw::prelude::*;
use client::{Command, Event};
use gtk::{gio, glib};
use model::PersonaState;

pub fn build(ctx: &Rcx, window: &adw::ApplicationWindow) -> gtk::Widget {
    let library = super::library::build(ctx);
    let store = super::store::build(ctx);
    let community = super::community::build(ctx);
    let friends = super::friends::build(ctx);
    let downloads = super::downloads::build(ctx);

    let stack = adw::ViewStack::new();
    stack.add_titled_with_icon(&library.nav, Some("library"), "Library", "view-grid-symbolic");
    stack.add_titled_with_icon(&store.nav, Some("store"), "Store", "emblem-shared-symbolic");
    stack.add_titled_with_icon(&community.nav, Some("community"), "Community", "system-users-symbolic");
    let friends_page = stack.add_titled_with_icon(&friends.widget, Some("friends"), "Friends", "user-available-symbolic");
    let downloads_page = stack.add_titled_with_icon(&downloads.widget, Some("downloads"), "Downloads", "folder-download-symbolic");

    let header = adw::HeaderBar::new();
    let switcher = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).build();
    header.set_title_widget(Some(&switcher));
    let back = gtk::Button::builder().icon_name("go-previous-symbolic").tooltip_text("Back").visible(false).build();
    header.pack_start(&back);

    // Account menu.
    let avatar = adw::Avatar::new(28, None, true);
    let account_btn = gtk::MenuButton::builder().child(&avatar).tooltip_text("Account").menu_model(&account_menu()).css_classes(["flat", "circular"]).build();
    header.pack_end(&account_btn);

    let bottom = adw::ViewSwitcherBar::builder().stack(&stack).build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&stack));
    toolbar.add_bottom_bar(&bottom);

    // Narrow windows: tabs move to the bottom.
    let bp = adw::Breakpoint::new(adw::BreakpointCondition::parse("max-width: 720sp").expect("condition"));
    bp.add_setter(&switcher, "visible", Some(&false.to_value()));
    bp.add_setter(&bottom, "reveal", Some(&true.to_value()));
    window.add_breakpoint(bp);

    // The back button follows whichever section shows.
    let navs = [("library", library.nav.clone()), ("store", store.nav.clone()), ("community", community.nav.clone())];
    let update_back = {
        let (stack, back, navs) = (stack.clone(), back.clone(), navs.clone());
        move || {
            let name = stack.visible_child_name().unwrap_or_default();
            let depth = navs.iter().find(|(n, _)| *n == name.as_str()).map(|(_, v)| v.navigation_stack().n_items()).unwrap_or(0);
            back.set_visible(depth > 1);
        }
    };
    for (_, nav) in &navs {
        let u = update_back.clone();
        nav.connect_visible_page_notify(move |_| u());
    }
    {
        let u = update_back.clone();
        stack.connect_visible_child_name_notify(move |_| u());
    }
    {
        let (stack, navs) = (stack.clone(), navs.clone());
        back.connect_clicked(move |_| {
            let name = stack.visible_child_name().unwrap_or_default();
            if let Some((_, nav)) = navs.iter().find(|(n, _)| *n == name.as_str()) {
                nav.pop();
            }
        });
    }

    // Window actions for the account menu.
    let status = gio::SimpleAction::new_stateful("status", Some(glib::VariantTy::STRING), &"online".to_variant());
    {
        let c = ctx.clone();
        status.connect_activate(move |a, v| {
            let Some(v) = v.and_then(|v| v.get::<String>()) else { return };
            a.set_state(&v.to_variant());
            c.send(Command::SetPersonaState(match v.as_str() {
                "away" => PersonaState::Away,
                "busy" => PersonaState::Busy,
                "invisible" => PersonaState::Invisible,
                "offline" => PersonaState::Offline,
                _ => PersonaState::Online,
            }));
        });
    }
    window.add_action(&status);
    add_action(window, "preferences", {
        let (c, w) = (ctx.clone(), window.clone());
        move || super::prefs::show(&c, &w)
    });
    add_action(window, "activate-key", {
        let (c, w) = (ctx.clone(), window.clone());
        move || activate_key(&c, &w)
    });
    add_action(window, "my-profile", {
        let c = ctx.clone();
        move || {
            let me = c.state.borrow().steam_id;
            c.go(Route::Profile(me));
        }
    });
    add_action(window, "go-offline", {
        let c = ctx.clone();
        move || {
            let online = c.state.borrow().online();
            c.send(if online { Command::GoOffline } else { Command::GoOnline });
        }
    });
    add_action(window, "logout", {
        let c = ctx.clone();
        move || c.send(Command::LogOut)
    });
    add_action(window, "about", {
        let w = window.clone();
        move || about(&w)
    });

    // Product key results (the dialog is gone by then).
    {
        let c = ctx.clone();
        ctx.listen(move |e| {
            if let Event::KeyActivated(r) = e {
                match r {
                    Ok(items) => c.toast(&format!("Activated: {}", items.join(", "))),
                    Err(e) => c.toast(&format!("Activation failed: {e}")),
                }
            }
        });
    }

    // Routes from any screen.
    {
        let (stack, library, store, community, friends) = (stack.clone(), library.clone(), store.clone(), community.clone(), friends.clone());
        ctx.set_router(move |r| match r {
            Route::Game(id) => {
                stack.set_visible_child_name("library");
                library.open_game(id);
            }
            Route::StoreApp(id) => {
                stack.set_visible_child_name("store");
                store.open_app(id);
            }
            Route::Profile(id) => {
                stack.set_visible_child_name("community");
                community.open_profile(id);
            }
            Route::Chat(id) => {
                stack.set_visible_child_name("friends");
                friends.open_chat(id);
            }
            Route::Downloads => stack.set_visible_child_name("downloads"),
        });
    }

    // Badges and the avatar.
    {
        let c = ctx.clone();
        let refresh = crate::ctx::Debounce::default();
        ctx.listen(move |e| {
            if !matches!(e, Event::Personas(_) | Event::LoggedIn { .. } | Event::Message(_) | Event::Friends(_) | Event::Download(_) | Event::DownloadQueue(_) | Event::DownloadFinished { .. } | Event::Link(_) | Event::AccountInfo { .. }) {
                return;
            }
            let (c, avatar, friends_page, downloads_page, account_btn) = (c.clone(), avatar.clone(), friends_page.clone(), downloads_page.clone(), account_btn.clone());
            refresh.run(200, move || {
                let st = c.state.borrow();
                let me = st.me().cloned().unwrap_or_default();
                let name = if me.name.is_empty() { st.persona_name.clone() } else { me.name.clone() };
                avatar.set_text(Some(&name));
                images::set_avatar(&avatar, model::art::avatar(me.avatar_hash.as_deref()));
                let link = match st.link {
                    client::Link::Online => String::new(),
                    client::Link::Offline => " (offline mode)".into(),
                    client::Link::Reconnecting { .. } => " (reconnecting…)".into(),
                };
                account_btn.set_tooltip_text(Some(&format!("{name}{link}")));
                let unread = st.total_unread() + st.pending_requests();
                friends_page.set_badge_number(unread as u32);
                friends_page.set_needs_attention(unread > 0);
                let active = st.download_queue.len() + st.downloads.values().filter(|d| !matches!(d.phase, model::DownloadPhase::Done | model::DownloadPhase::Failed)).count().min(1);
                downloads_page.set_badge_number(active as u32);
            });
        });
    }
    toolbar.upcast()
}

fn add_action(window: &adw::ApplicationWindow, name: &str, f: impl Fn() + 'static) {
    let a = gio::SimpleAction::new(name, None);
    a.connect_activate(move |_, _| f());
    window.add_action(&a);
}

fn account_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let status = gio::Menu::new();
    for (label, id) in [("Online", "online"), ("Away", "away"), ("Busy", "busy"), ("Invisible", "invisible"), ("Offline", "offline")] {
        status.append(Some(label), Some(&format!("win.status::{id}")));
    }
    menu.append_section(Some("Status"), &status);
    let account = gio::Menu::new();
    account.append(Some("My profile"), Some("win.my-profile"));
    account.append(Some("Activate a product key…"), Some("win.activate-key"));
    account.append(Some("Go offline / online"), Some("win.go-offline"));
    menu.append_section(None, &account);
    let app = gio::Menu::new();
    app.append(Some("Settings"), Some("win.preferences"));
    app.append(Some("About Rusted"), Some("win.about"));
    app.append(Some("Sign out"), Some("win.logout"));
    menu.append_section(None, &app);
    menu
}

fn activate_key(ctx: &Rcx, window: &adw::ApplicationWindow) {
    let dialog = adw::AlertDialog::new(Some("Activate a product"), Some("Enter a Steam product key (like AAAAA-BBBBB-CCCCC)."));
    let entry = gtk::Entry::builder().placeholder_text("Product key").build();
    dialog.set_extra_child(Some(&entry));
    dialog.add_responses(&[("cancel", "Cancel"), ("activate", "Activate")]);
    dialog.set_response_appearance("activate", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("activate"));
    let c = ctx.clone();
    dialog.connect_response(Some("activate"), move |_, _| {
        let key = entry.text().trim().to_string();
        if !key.is_empty() {
            c.send(Command::ActivateKey { key });
        }
    });
    dialog.present(Some(window));
}

fn about(window: &adw::ApplicationWindow) {
    let d = adw::AboutDialog::builder()
        .application_name("Rusted")
        .application_icon("input-gaming-symbolic")
        .version(env!("CARGO_PKG_VERSION"))
        .developer_name("Rusted contributors")
        .license_type(gtk::License::MitX11)
        .website("https://github.com/scenegore/rusted")
        .issue_url("https://github.com/scenegore/rusted/issues")
        .comments("An unofficial Steam client. Not affiliated with or endorsed by Valve. Steam is a trademark of Valve Corporation.\n\nSteam backend from SteamInRust (MIT).")
        .build();
    d.add_credit_section(Some("Steam backend"), &["SteamInRust https://github.com/madonchik123/SteamInRust"]);
    d.present(Some(window));
}
