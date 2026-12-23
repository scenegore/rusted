//! Rusted: a native Steam client with a GTK4 + libadwaita interface.

mod ctx;
mod images;
mod millennium;
mod proton;
mod protondb;
mod rt;
mod settings;
mod theme;
mod ui;
mod util;

use adw::prelude::*;

pub const APP_ID: &str = "io.github.scenegore.Rusted";

fn main() -> gtk::glib::ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_env("RUSTED_LOG").unwrap_or_else(|_| "warn,rusted=info,client=info".into()))
        .init();
    rt::init();
    rt::watch_crashes();

    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        theme::init();
    });
    app.connect_activate(|app| {
        // A second launch just raises the window that's there.
        if let Some(w) = app.active_window() {
            w.present();
            return;
        }
        ui::window::build(app);
    });
    app.run()
}
