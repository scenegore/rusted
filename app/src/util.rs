//! Small helpers shared by the screens.

use adw::prelude::*;
use gtk::glib;

pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{n} B") } else { format!("{v:.1} {}", UNITS[i]) }
}

pub fn playtime(minutes: u64) -> String {
    match minutes {
        0 => "Never played".into(),
        m if m < 60 => format!("{m} minutes"),
        m => format!("{:.1} hours", m as f64 / 60.0),
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn ago(unix: u64) -> String {
    if unix == 0 {
        return "never".into();
    }
    let d = now().saturating_sub(unix);
    match d {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", d / 60),
        3600..86400 => format!("{} h ago", d / 3600),
        86400..2_592_000 => format!("{} days ago", d / 86400),
        _ => glib::DateTime::from_unix_local(unix as i64).ok().and_then(|t| t.format("%e %b %Y").ok()).map(|s| s.trim().to_string()).unwrap_or_default(),
    }
}

pub fn clock(unix: u64) -> String {
    glib::DateTime::from_unix_local(unix as i64).ok().and_then(|t| t.format("%H:%M").ok()).map(|s| s.to_string()).unwrap_or_default()
}

/// A label that wraps, selectable when asked.
pub fn text(s: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::builder().label(s).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).xalign(0.0).build();
    for c in classes {
        l.add_css_class(c);
    }
    l
}

/// A centered status page with a spinner (loading).
pub fn loading(title: &str) -> adw::StatusPage {
    let s = adw::StatusPage::builder().title(title).build();
    s.set_child(Some(&adw::Spinner::builder().width_request(32).height_request(32).build()));
    s
}

/// Open a web page in the user's browser (only Steam's https pages).
pub fn open_url(url: &str) {
    if url.starts_with("https://") {
        if let Err(e) = open::that_detached(url) {
            tracing::warn!("couldn't open {url}: {e}");
        }
    }
}

/// Store description blocks as widgets.
pub fn render_blocks(blocks: &[store::html::Block], into: &gtk::Box) {
    use store::html::Block;
    for b in blocks {
        match b {
            Block::Heading(t) => {
                into.append(&text(t, &["title-4"]));
            }
            Block::Paragraph(runs) | Block::Bullet(runs) => {
                let mut markup = String::new();
                if matches!(b, Block::Bullet(_)) {
                    markup.push_str("•  ");
                }
                for (t, bold) in runs {
                    let esc = glib::markup_escape_text(t);
                    if *bold {
                        markup.push_str(&format!("<b>{esc}</b>"));
                    } else {
                        markup.push_str(&esc);
                    }
                }
                let l = text("", &[]);
                l.set_markup(&markup);
                l.set_selectable(true);
                into.append(&l);
            }
            Block::Image(url) => {
                let p = gtk::Picture::builder().can_shrink(true).content_fit(gtk::ContentFit::ScaleDown).height_request(120).build();
                crate::images::set_picture(&p, vec![url.clone()]);
                into.append(&p);
            }
            Block::Video(id) => {
                let b = gtk::Button::builder().label("Watch video on YouTube").halign(gtk::Align::Start).build();
                let url = format!("https://www.youtube.com/watch?v={id}");
                b.connect_clicked(move |_| open_url(&url));
                into.append(&b);
            }
        }
    }
}

pub fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let s = gtk::ScrolledWindow::builder().child(child).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build();
    smooth_wheel(&s);
    s
}

/// The part of the way left that a wheel scroll covers in `dt` seconds: quick
/// at first, then easing out, the same at any frame rate.
fn glide(left: f64, dt: f64) -> f64 {
    if left.abs() < 0.5 { left } else { left * (1.0 - (-dt / 0.07).exp()) }
}

/// Glide to where a mouse wheel's clicks lead instead of jumping there.
/// Touchpads and touch screens already scroll smoothly and stay as they are,
/// and so does everything when the system's animations are off.
pub fn smooth_wheel(s: &gtk::ScrolledWindow) {
    use gtk::{gdk, glib::Propagation};
    use std::{cell::Cell, rc::Rc};

    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
    // Pixels still to go, and the last frame's time while gliding.
    let left = Rc::new(Cell::new(0.0f64));
    let last: Rc<Cell<Option<i64>>> = Rc::default();
    let weak = s.downgrade();
    wheel.connect_scroll(move |c, _, dy| {
        let Some(s) = weak.upgrade() else { return Propagation::Proceed };
        if c.unit() != gdk::ScrollUnit::Wheel || !s.settings().is_gtk_enable_animations() {
            left.set(0.0);
            return Propagation::Proceed;
        }
        // Shift scrolls sideways; a menu opened from the page scrolls itself.
        let menu = c.current_event().and_then(|e| e.surface()) != s.native().and_then(|n| n.surface());
        if dy == 0.0 || menu || c.current_event_state().intersects(gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::CONTROL_MASK) {
            return Propagation::Proceed;
        }
        let adj = s.vadjustment();
        let (v, page) = (adj.value(), adj.page_size());
        let before = if left.get() * dy < 0.0 { 0.0 } else { left.get() };
        // One click goes as far as GTK's own.
        let to = (v + before + dy * page.powf(2.0 / 3.0)).clamp(adj.lower(), (adj.upper() - page).max(adj.lower()));
        left.set(to - v);
        if to == v {
            return Propagation::Proceed;
        }
        if last.get().is_none() {
            last.set(Some(0));
            let (left, last) = (left.clone(), last.clone());
            s.add_tick_callback(move |s, clock| {
                let now = clock.frame_time();
                let dt = match last.replace(Some(now)) {
                    Some(t) if t > 0 => (now - t) as f64 / 1e6,
                    _ => 1.0 / 60.0,
                };
                let step = glide(left.get(), dt);
                left.set(left.get() - step);
                let adj = s.vadjustment();
                adj.set_value(adj.value() + step);
                if left.get() == 0.0 {
                    last.set(None);
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
        }
        Propagation::Stop
    });
    s.add_controller(wheel);
}

/// Fade between tabs, where libadwaita can (1.7 and later).
pub fn fade_tabs(stack: &adw::ViewStack) {
    if stack.find_property("enable-transitions").is_some() {
        stack.set_property("enable-transitions", true);
    }
}

/// A clamp with the usual margins, for content pages.
pub fn clamp(child: &impl IsA<gtk::Widget>, width: i32) -> adw::Clamp {
    adw::Clamp::builder().maximum_size(width).child(child).margin_top(18).margin_bottom(18).margin_start(12).margin_end(12).build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_glides_to_the_end_at_any_frame_rate() {
        let run = |dt: f64, time: f64| {
            let mut left = 100.0;
            for _ in 0..(time / dt).round() as u32 {
                left -= glide(left, dt);
            }
            left
        };
        assert!((run(1.0 / 60.0, 0.1) - run(1.0 / 240.0, 0.1)).abs() < 1e-6);
        assert_eq!(run(1.0 / 60.0, 0.5), 0.0);
        assert_eq!(run(1.0 / 144.0, 0.5), 0.0);
    }

    #[test]
    fn formats_sizes_and_playtime() {
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(1536), "1.5 KB");
        assert_eq!(bytes(3 * 1024 * 1024 * 1024), "3.0 GB");
        assert_eq!(playtime(0), "Never played");
        assert_eq!(playtime(90), "1.5 hours");
    }
}

/// The page's web address, for the "Show page addresses" tweak: a
/// selectable line (copyable), or nothing when the tweak is off.
pub fn address_bar(ctx: &crate::ctx::Rcx, url: &str) -> Option<gtk::Widget> {
    if crate::theme::tweak(&ctx.settings.borrow(), "Show URL") != "yes" {
        return None;
    }
    let l = gtk::Label::builder().label(url).selectable(true).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).css_classes(["caption", "dim-label", "monospace"]).build();
    Some(l.upcast())
}

/// Show a folder in the file manager. A Flatpak has to ask the desktop to,
/// which shows it inside the folder it's in.
pub fn open_folder(path: &std::path::Path) {
    if !client::in_flatpak() {
        local::open_folder(path);
        return;
    }
    let p = path.to_path_buf();
    gtk::FileLauncher::new(Some(&gtk::gio::File::for_path(path))).open_containing_folder(None::<&gtk::Window>, None::<&gtk::gio::Cancellable>, move |r| {
        if let Err(e) = r {
            tracing::warn!("couldn't show {}: {e}", p.display());
        }
    });
}
