pub mod community;
pub mod downloads;
pub mod friends;
pub mod game;
pub mod library;
pub mod login;
pub mod prefs;
pub mod shell;
pub mod store;
pub mod window;

use adw::prelude::*;

/// A page pushed onto a section's navigation view (no header of its own:
/// the window's back button and title switcher are shared).
pub fn nav_page(title: &str, child: &impl IsA<gtk::Widget>) -> adw::NavigationPage {
    adw::NavigationPage::builder().title(title).child(child).build()
}
