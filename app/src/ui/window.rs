//! The main window: the sign-in screen until signed in, then the shell.

use crate::ctx::{Ctx, Rcx};
use adw::prelude::*;
use client::{Command, Event};

pub fn build(app: &adw::Application) -> Rcx {
    let ctx = Ctx::start();
    let window = adw::ApplicationWindow::builder().application(app).title("Rusted").default_width(1280).default_height(820).width_request(360).height_request(400).build();
    let toasts = adw::ToastOverlay::new();
    ctx.set_toast_overlay(&toasts);

    let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).build();
    let login = super::login::build(&ctx, &window);
    stack.add_named(&login, Some("login"));
    let shell = super::shell::build(&ctx, &window);
    stack.add_named(&shell, Some("main"));
    stack.set_visible_child_name("login");
    toasts.set_child(Some(&stack));
    // The engine crashed: say so instead of a window that silently stops working.
    {
        let w = window.downgrade();
        gtk::glib::spawn_future_local(async move {
            while let Some(msg) = crate::rt::next_crash().await {
                let Some(w) = w.upgrade() else { break };
                let d = adw::AlertDialog::builder()
                    .heading("Rusted's connection to Steam crashed")
                    .body(format!("Signing in, downloads and chat will stop working until you restart Rusted. Please report this:\n\n{msg}"))
                    .build();
                d.add_responses(&[("ok", "Keep open"), ("quit", "Quit Rusted")]);
                d.set_response_appearance("quit", adw::ResponseAppearance::Destructive);
                let ww = w.clone();
                d.connect_response(None, move |_, r| {
                    if r == "quit" {
                        ww.close();
                    }
                });
                d.present(Some(&w));
            }
        });
    }
    window.set_content(Some(&toasts));

    let st = stack.clone();
    ctx.listen(move |e| match e {
        Event::LoggedIn { .. } => st.set_visible_child_name("main"),
        Event::LoggedOut { .. } | Event::LoginFailed(_) => st.set_visible_child_name("login"),
        _ => {}
    });

    crate::shortcut::init(&ctx);

    // Steam Cloud's answers, whichever page the game was started from.
    {
        let (weak, w) = (std::rc::Rc::downgrade(&ctx), window.downgrade());
        ctx.listen(move |e| {
            if let (Event::CloudReport { report, held_launch }, Some(c), Some(w)) = (e, weak.upgrade(), w.upgrade()) {
                super::game::cloud_report(&c, &w, report, held_launch.clone());
            }
        });
    }

    // Sign in again by itself to the account used last time.
    let (auto, ask) = {
        let s = ctx.settings.borrow();
        (s.auto_login.clone(), s.ask_account)
    };
    if let Some(acc) = auto.filter(|_| !ask) {
        if client::store::load().iter().any(|s| s.account_name == acc) {
            ctx.send(Command::LoginSaved { account: acc });
        }
    }
    window.present();
    ctx
}
