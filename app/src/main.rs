//! Rusted: a native Steam client with a GTK4 + libadwaita interface.

mod ctx;
mod images;
mod millennium;
mod proton;
mod protondb;
mod rt;
mod settings;
mod shortcut;
mod theme;
mod ui;
mod util;

use adw::prelude::*;

pub const APP_ID: &str = "io.github.scenegore.Rusted";

fn main() -> gtk::glib::ExitCode {
    // Said here, by the one that was given it, not by a Rusted already open.
    if let Err(e) = shortcut::parse(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("{e}");
        return gtk::glib::ExitCode::from(2);
    }
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_env("RUSTED_LOG").unwrap_or_else(|_| "warn,rusted=info,client=info".into()))
        .init();
    rt::init();
    rt::watch_crashes();

    let app = adw::Application::builder().application_id(APP_ID).flags(gtk::gio::ApplicationFlags::HANDLES_COMMAND_LINE).build();
    app.connect_startup(|_| {
        theme::init();
    });
    // Runs in the Rusted that's open, also for a second one's command line:
    // that raises the window that's there.
    let open: std::cell::OnceCell<ctx::Rcx> = Default::default();
    app.connect_command_line(move |app, cmd| {
        let args: Vec<String> = cmd.arguments().iter().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
        let Ok(game) = shortcut::parse(&args) else { return gtk::glib::ExitCode::from(2) };
        let ctx = open.get_or_init(|| ui::window::build(app));
        if let Some(w) = app.active_window() {
            w.present();
        }
        if let Some(id) = game {
            shortcut::play(ctx, id);
        }
        gtk::glib::ExitCode::SUCCESS
    });
    app.run()
}
