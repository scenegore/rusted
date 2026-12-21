//! The main window: the sign-in screen until signed in, then the shell.

use crate::ctx::Ctx;
use adw::prelude::*;
use client::{Command, Event};

pub fn build(app: &adw::Application) {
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
    window.set_content(Some(&toasts));

    let st = stack.clone();
    ctx.listen(move |e| match e {
        Event::LoggedIn { .. } => st.set_visible_child_name("main"),
        Event::LoggedOut { .. } | Event::LoginFailed(_) => st.set_visible_child_name("login"),
        _ => {}
    });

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
}
