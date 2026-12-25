//! Rusted: a native Steam client with a GTK4 + libadwaita interface.

// No console window behind the app; debug builds keep it for the log.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod ctx;
mod images;
#[cfg(windows)]
mod instance;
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

    #[cfg(windows)]
    let Some(later) = instance::only_one(&std::env::args().skip(1).collect::<Vec<_>>()) else { return gtk::glib::ExitCode::SUCCESS };

    let mut flags = gtk::gio::ApplicationFlags::HANDLES_COMMAND_LINE;
    if cfg!(windows) {
        flags |= gtk::gio::ApplicationFlags::NON_UNIQUE; // see `instance`
    }
    let app = adw::Application::builder().application_id(APP_ID).flags(flags).build();
    app.connect_startup(|_| {
        theme::init();
    });
    // Runs in the Rusted that's open, also for a second one's command line:
    // that raises the window that's there.
    let open: std::rc::Rc<std::cell::OnceCell<ctx::Rcx>> = Default::default();
    let start = move |app: &adw::Application, args: &[String]| {
        let Ok(game) = shortcut::parse(args) else { return gtk::glib::ExitCode::from(2) };
        let ctx = open.get_or_init(|| ui::window::build(app));
        if let Some(w) = app.active_window() {
            w.present();
        }
        if let Some(id) = game {
            shortcut::play(ctx, id);
        }
        gtk::glib::ExitCode::SUCCESS
    };
    #[cfg(windows)]
    {
        let (app, start) = (app.downgrade(), start.clone());
        gtk::glib::spawn_future_local(async move {
            while let (Ok(args), Some(app)) = (later.recv().await, app.upgrade()) {
                start(&app, &args);
            }
        });
    }
    app.connect_command_line(move |app, cmd| {
        let args: Vec<String> = cmd.arguments().iter().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
        start(app, &args)
    });
    app.run()
}
