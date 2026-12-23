//! Sign in: saved accounts, account name + password, or a QR code for the
//! Steam Mobile app; Steam Guard prompts; offline mode when Steam is down.

use crate::ctx::Rcx;
use crate::images;
use adw::prelude::*;
use client::{Command, Event, Guard};
use gtk::{gdk, glib};
use std::cell::RefCell;
use std::rc::Rc;

pub fn build(ctx: &Rcx, window: &adw::ApplicationWindow) -> gtk::Widget {
    let root = adw::ToolbarView::new();
    let header = adw::HeaderBar::builder().title_widget(&adw::WindowTitle::new("Rusted", "Sign in to Steam")).build();
    root.add_top_bar(&header);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 18);
    let intro = adw::StatusPage::builder().icon_name("input-gaming-symbolic").title("Rusted").description("An unofficial Steam client. Not affiliated with Valve.").build();
    intro.add_css_class("compact");
    content.append(&intro);

    // Saved accounts.
    let saved = adw::PreferencesGroup::builder().title("Saved accounts").build();
    let saved_list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    saved.add(&saved_list);
    content.append(&saved);

    // Password / QR switcher.
    let modes = gtk::Stack::builder().transition_type(gtk::StackTransitionType::SlideLeftRight).vhomogeneous(false).build();
    let switcher = gtk::StackSwitcher::builder().stack(&modes).halign(gtk::Align::Center).build();
    content.append(&switcher);

    let pw_box = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let pw_group = adw::PreferencesGroup::new();
    let account = adw::EntryRow::builder().title("Account name").build();
    let password = adw::PasswordEntryRow::builder().title("Password").build();
    pw_group.add(&account);
    pw_group.add(&password);
    pw_box.append(&pw_group);
    let sign_in = gtk::Button::builder().label("Sign in").halign(gtk::Align::Center).css_classes(["pill", "suggested-action"]).build();
    pw_box.append(&sign_in);
    modes.add_titled(&pw_box, Some("password"), "Password");

    let qr_box = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let qr_pic = gtk::Picture::builder().width_request(240).height_request(240).halign(gtk::Align::Center).can_shrink(false).build();
    qr_pic.add_css_class("card");
    let qr_hint = crate::util::text("Open the Steam Mobile app, tap the shield, and scan this code.", &["dim-label"]);
    qr_hint.set_justify(gtk::Justification::Center);
    qr_hint.set_xalign(0.5);
    qr_box.append(&qr_pic);
    qr_box.append(&qr_hint);
    let qr_page = modes.add_titled(&qr_box, Some("qr"), "QR code");
    // "Sign-in QR code" tweak: blurred until the pointer is over it, or no QR tab.
    match crate::theme::tweak(&ctx.settings.borrow(), "Login QR code") {
        "Show on Hover" => {
            qr_pic.add_css_class("qr-hover");
            qr_hint.set_label("Open the Steam Mobile app, tap the shield, and scan this code. Point at it to reveal it.");
        }
        "Hide" => {
            qr_page.set_visible(false);
            switcher.set_visible(false);
        }
        _ => {}
    }
    content.append(&modes);

    let error = crate::util::text("", &["error"]);
    error.set_visible(false);
    error.set_xalign(0.5);
    content.append(&error);
    let offline = gtk::Button::builder().label("Start in offline mode").halign(gtk::Align::Center).visible(false).css_classes(["pill"]).build();
    content.append(&offline);

    // "Signing in…" over everything.
    let busy = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).valign(gtk::Align::Center).halign(gtk::Align::Center).build();
    busy.append(&adw::Spinner::builder().width_request(48).height_request(48).build());
    busy.append(&gtk::Label::builder().label("Signing in…").css_classes(["title-3"]).build());
    let cancel = gtk::Button::builder().label("Cancel").halign(gtk::Align::Center).css_classes(["pill"]).build();
    busy.append(&cancel);

    let pages = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).build();
    pages.add_named(&crate::util::scrolled(&crate::util::clamp(&content, 440)), Some("form"));
    pages.add_named(&busy, Some("busy"));
    root.set_content(Some(&pages));

    let offline_account: Rc<RefCell<Option<String>>> = Rc::default();
    let guard_dialog: Rc<RefCell<Option<adw::AlertDialog>>> = Rc::default();

    let refresh_saved = {
        let (ctx, list) = (ctx.clone(), saved_list.clone());
        let saved = saved.clone();
        move || fill_saved(&ctx, &list, &saved)
    };
    refresh_saved();

    {
        let pw_entry = password.clone();
        let (ctx, account, password) = (ctx.clone(), account.clone(), password.clone());
        let go = move || {
            let (a, p) = (account.text().trim().to_string(), password.text().to_string());
            if a.is_empty() || p.is_empty() {
                return;
            }
            password.set_text("");
            ctx.send(Command::LoginPassword { account: a, password: p });
        };
        let go = Rc::new(go);
        let g = go.clone();
        sign_in.connect_clicked(move |_| g());
        pw_entry.connect_entry_activated(move |_| go());
    }
    {
        // The QR code is asked for while its tab shows.
        let ctx = ctx.clone();
        modes.connect_visible_child_name_notify(move |m| {
            // Only while signing in: never cancel a session that's already up.
            let phase = ctx.state.borrow().phase.clone();
            if matches!(phase, client::state::Phase::LoggedIn) {
                return;
            }
            match m.visible_child_name().as_deref() {
                Some("qr") => ctx.send(Command::LoginQr),
                _ if matches!(phase, client::state::Phase::Qr(_)) => ctx.send(Command::CancelLogin),
                _ => {}
            }
        });
    }
    {
        let (ctx, modes) = (ctx.clone(), modes.clone());
        cancel.connect_clicked(move |_| {
            ctx.send(Command::CancelLogin);
            modes.set_visible_child_name("password");
        });
    }
    {
        let (ctx, acc) = (ctx.clone(), offline_account.clone());
        offline.connect_clicked(move |_| {
            if let Some(a) = acc.borrow().clone() {
                ctx.send(Command::StartOffline { account: a });
            }
        });
    }

    let ctx2 = ctx.clone();
    let window = window.clone();
    ctx.listen(move |e| {
        let show_error = |msg: &str| {
            error.set_label(msg);
            error.set_visible(!msg.is_empty());
        };
        match e {
            Event::Connecting => {
                show_error("");
                offline.set_visible(false);
                if modes.visible_child_name().as_deref() != Some("qr") {
                    pages.set_visible_child_name("busy");
                }
            }
            Event::QrChallenge { url } => {
                pages.set_visible_child_name("form");
                qr_pic.set_paintable(qr_texture(url).as_ref());
            }
            Event::GuardRequired { guards } => {
                pages.set_visible_child_name("busy");
                show_guard(&ctx2, &window, guards, None, &guard_dialog);
            }
            Event::GuardCodeRejected(msg) => {
                let guards = match &ctx2.state.borrow().phase {
                    client::state::Phase::Guard(g) => g.clone(),
                    _ => vec![Guard::DeviceCode],
                };
                show_guard(&ctx2, &window, &guards, Some(msg), &guard_dialog);
            }
            Event::LoginFailed(msg) => {
                close_guard(&guard_dialog);
                pages.set_visible_child_name("form");
                show_error(msg);
                refresh_saved();
            }
            Event::ConnectionError { account, message, offline_ready } => {
                close_guard(&guard_dialog);
                pages.set_visible_child_name("form");
                show_error(&format!("Couldn't reach Steam: {message}"));
                *offline_account.borrow_mut() = Some(account.clone());
                offline.set_visible(*offline_ready);
            }
            Event::LoggedIn { .. } => {
                close_guard(&guard_dialog);
                pages.set_visible_child_name("form");
                show_error("");
                offline.set_visible(false);
                qr_pic.set_paintable(None::<&gdk::Paintable>);
                if modes.visible_child_name().as_deref() == Some("qr") {
                    modes.set_visible_child_name("password");
                }
            }
            Event::LoggedOut { reason } => {
                pages.set_visible_child_name("form");
                show_error(if reason == "Logged out" { "" } else { reason });
                refresh_saved();
            }
            Event::AccountInfo { .. } => refresh_saved(),
            _ => {}
        }
    });
    root.upcast()
}

fn fill_saved(ctx: &Rcx, list: &gtk::ListBox, group: &adw::PreferencesGroup) {
    list.remove_all();
    let accounts = client::store::load();
    group.set_visible(!accounts.is_empty());
    for acc in accounts {
        let title = if acc.persona_name.is_empty() { acc.account_name.clone() } else { acc.persona_name.clone() };
        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&title)).subtitle(glib::markup_escape_text(&acc.account_name)).activatable(true).build();
        let avatar = adw::Avatar::new(40, Some(&title), true);
        images::set_avatar(&avatar, model::art::avatar(acc.avatar_hash.as_deref()));
        row.add_prefix(&avatar);
        let forget = gtk::Button::builder().icon_name("user-trash-symbolic").valign(gtk::Align::Center).tooltip_text("Forget this account on this computer").css_classes(["flat"]).build();
        row.add_suffix(&forget);
        row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        let name = acc.account_name.clone();
        let c = ctx.clone();
        row.connect_activated(move |_| c.send(Command::LoginSaved { account: name.clone() }));
        let (c, name, list2, group2) = (ctx.clone(), acc.account_name.clone(), list.clone(), group.clone());
        forget.connect_clicked(move |_| {
            c.send(Command::ForgetAccount { account: name.clone() });
            // The engine removes it; show the list without it right away.
            let (c, list2, group2) = (c.clone(), list2.clone(), group2.clone());
            glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || fill_saved(&c, &list2, &group2));
        });
        list.append(&row);
    }
}

fn close_guard(slot: &Rc<RefCell<Option<adw::AlertDialog>>>) {
    if let Some(d) = slot.borrow_mut().take() {
        d.force_close();
    }
}

fn show_guard(ctx: &Rcx, window: &adw::ApplicationWindow, guards: &[Guard], error: Option<&str>, slot: &Rc<RefCell<Option<adw::AlertDialog>>>) {
    close_guard(slot);
    let first = guards.first().cloned().unwrap_or(Guard::DeviceCode);
    let can_code = guards.iter().any(|g| matches!(g, Guard::DeviceCode | Guard::EmailCode { .. }));
    let (heading, body) = match &first {
        Guard::DeviceConfirmation => ("Approve on your phone", "Open the Steam Mobile app and approve this sign-in.".to_string()),
        Guard::EmailConfirmation => ("Check your email", "Click the link in the email Steam just sent you.".to_string()),
        Guard::EmailCode { hint } => ("Steam Guard", format!("Enter the code Steam sent to your email at {hint}.")),
        _ => ("Steam Guard", "Enter the code from the Steam Mobile app.".to_string()),
    };
    let body = match (error, can_code, &first) {
        (Some(e), _, _) => format!("{e}\n\n{body}"),
        (None, true, Guard::DeviceConfirmation) => format!("{body}\nOr type the code from the app instead."),
        _ => body,
    };
    let dialog = adw::AlertDialog::new(Some(heading), Some(&body));
    dialog.add_response("cancel", "Cancel");
    let entry = gtk::Entry::builder().placeholder_text("Code").max_length(10).input_purpose(gtk::InputPurpose::FreeForm).build();
    if can_code {
        dialog.set_extra_child(Some(&entry));
        dialog.add_response("submit", "Continue");
        dialog.set_response_appearance("submit", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("submit"));
        let d = dialog.clone();
        entry.connect_activate(move |_| d.emit_by_name::<()>("response", &[&"submit"]));
    }
    dialog.set_close_response("cancel");
    let c = ctx.clone();
    let slot2 = slot.clone();
    dialog.connect_response(None, move |_, resp| {
        slot2.borrow_mut().take();
        match resp {
            "submit" => {
                let code = entry.text().trim().to_uppercase();
                if !code.is_empty() {
                    c.send(Command::SubmitCode(code));
                }
            }
            _ => c.send(Command::CancelLogin),
        }
    });
    dialog.present(Some(window));
    *slot.borrow_mut() = Some(dialog);
}

/// A QR code as a picture (black on white, with the quiet zone).
fn qr_texture(data: &str) -> Option<gdk::Texture> {
    let code = qrcode::QrCode::new(data.as_bytes()).ok()?;
    let w = code.width();
    let colors = code.to_colors();
    let (scale, quiet) = (6usize, 4usize);
    let side = (w + quiet * 2) * scale;
    let mut px = vec![255u8; side * side * 4];
    for y in 0..w {
        for x in 0..w {
            if colors[y * w + x] == qrcode::Color::Dark {
                for dy in 0..scale {
                    for dx in 0..scale {
                        let (px_x, px_y) = ((x + quiet) * scale + dx, (y + quiet) * scale + dy);
                        let i = (px_y * side + px_x) * 4;
                        px[i..i + 3].copy_from_slice(&[0, 0, 0]);
                    }
                }
            }
        }
    }
    let bytes = glib::Bytes::from_owned(px);
    Some(gdk::MemoryTexture::new(side as i32, side as i32, gdk::MemoryFormat::R8g8b8a8, &bytes, side * 4).upcast())
}
