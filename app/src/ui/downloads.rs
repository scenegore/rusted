//! Downloads: the running download, the queue, verifications, and what
//! finished this session. Rows update in place as progress comes in.

use crate::ctx::{Debounce, Rcx, Route};
use crate::{images, util};
use adw::prelude::*;
use client::{Command, Event};
use gtk::glib;
use model::{AppId, DownloadPhase};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub struct Downloads {
    pub widget: gtk::Widget,
}

struct Row {
    row: gtk::ListBoxRow,
    status: gtk::Label,
    progress: gtk::ProgressBar,
    pause: gtk::Button,
    now: gtk::Button,
}

pub fn build(ctx: &Rcx) -> Rc<Downloads> {
    let active = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    let done = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    let active_group = adw::PreferencesGroup::builder().title("Downloads").build();
    active_group.add(&active);
    let done_group = adw::PreferencesGroup::builder().title("Finished").visible(false).build();
    done_group.add(&done);
    let clear = gtk::Button::builder().label("Clear").css_classes(["flat"]).build();
    done_group.set_header_suffix(Some(&clear));
    {
        let d = done.clone();
        let g = done_group.clone();
        clear.connect_clicked(move |_| {
            d.remove_all();
            g.set_visible(false);
        });
    }
    let speed = gtk::Label::builder().css_classes(["dim-label"]).build();
    active_group.set_header_suffix(Some(&speed));

    let empty = adw::StatusPage::builder().icon_name("folder-download-symbolic").title("Nothing downloading").description("Games you install or update show here.").build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 24);
    body.append(&active_group);
    body.append(&done_group);
    let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).build();
    stack.add_named(&empty, Some("empty"));
    stack.add_named(&util::scrolled(&util::clamp(&body, 900)), Some("list"));

    let rows: Rc<RefCell<HashMap<AppId, Row>>> = Rc::default();
    let deb = Debounce::default();
    let update = {
        let (ctx, active, rows, stack, speed, done_group) = (ctx.clone(), active.clone(), rows.clone(), stack.clone(), speed.clone(), done_group.clone());
        move || {
            let st = ctx.state.borrow();
            // Order: running ones first, then the queue in its order.
            let mut ids: Vec<AppId> = st.downloads.iter().filter(|(_, d)| !matches!(d.phase, DownloadPhase::Done | DownloadPhase::Failed | DownloadPhase::Queued)).map(|(id, _)| *id).collect();
            ids.sort();
            for q in &st.download_queue {
                if !ids.contains(q) {
                    ids.push(*q);
                }
            }
            let mut rows = rows.borrow_mut();
            rows.retain(|id, r| {
                let keep = ids.contains(id);
                if !keep {
                    active.remove(&r.row);
                }
                keep
            });
            for (pos, id) in ids.iter().enumerate() {
                if !rows.contains_key(id) {
                    let name = st.app_name(*id).unwrap_or("Game").to_string();
                    let r = make_row(&ctx, *id, &name);
                    active.insert(&r.row, pos as i32);
                    rows.insert(*id, r);
                }
                let r = &rows[id];
                let d = st.downloads.get(id);
                let queued = d.is_none_or(|d| d.phase == DownloadPhase::Queued);
                r.now.set_visible(queued);
                r.pause.set_visible(!queued);
                match d {
                    Some(d) if !queued => {
                        let frac = if d.download_total > 0 { d.downloaded as f64 / d.download_total as f64 } else if d.disk_total > 0 { d.disk_done as f64 / d.disk_total as f64 } else { 0.0 };
                        r.progress.set_fraction(frac.clamp(0.0, 1.0));
                        r.pause.set_icon_name(if d.paused { "media-playback-start-symbolic" } else { "media-playback-pause-symbolic" });
                        r.pause.set_tooltip_text(Some(if d.paused { "Resume" } else { "Pause" }));
                        let what = match d.phase {
                            DownloadPhase::Preparing => "Preparing…".to_string(),
                            DownloadPhase::Checking => "Checking existing files…".into(),
                            DownloadPhase::Verifying => format!("Verifying · {} of {}", util::bytes(d.disk_done), util::bytes(d.disk_total)),
                            DownloadPhase::Finishing => "Finishing…".into(),
                            _ if d.paused => format!("Paused · {} of {}", util::bytes(d.downloaded), util::bytes(d.download_total)),
                            _ => {
                                let left = d.download_total.saturating_sub(d.downloaded);
                                let eta = if d.speed > 0 { format!(" · {} left", eta(left / d.speed)) } else { String::new() };
                                format!("{} of {} · {}/s{eta}", util::bytes(d.downloaded), util::bytes(d.download_total), util::bytes(d.speed))
                            }
                        };
                        r.status.set_label(&what);
                    }
                    _ => {
                        r.progress.set_fraction(0.0);
                        let place = st.download_queue.iter().position(|q| q == id).map(|p| p + 1).unwrap_or(0);
                        r.status.set_label(&format!("Queued · #{place}"));
                    }
                }
            }
            let total: u64 = st.downloads.values().filter(|d| d.phase == DownloadPhase::Downloading && !d.paused).map(|d| d.speed).sum();
            speed.set_label(&if total > 0 { format!("{}/s", util::bytes(total)) } else { String::new() });
            stack.set_visible_child_name(if ids.is_empty() && !done_group.is_visible() { "empty" } else { "list" });
        }
    };
    {
        let (ctx, done, done_group, stack) = (ctx.clone(), done.clone(), done_group.clone(), stack.clone());
        ctx.clone().listen(move |e| match e {
            Event::Download(_) | Event::DownloadQueue(_) | Event::DownloadStopped { .. } => {
                let u = update.clone();
                deb.run(250, u);
            }
            Event::DownloadFinished { app_id, result } => {
                let u = update.clone();
                deb.run(50, u);
                let name = ctx.state.borrow().app_name(*app_id).unwrap_or("Game").to_string();
                let (title, sub) = match result {
                    Ok(msg) => (format!("{name} is ready"), msg.clone()),
                    Err(e) => (format!("{name} failed"), e.clone()),
                };
                ctx.toast(&title);
                let row = adw::ActionRow::builder().title(glib::markup_escape_text(&title)).subtitle(glib::markup_escape_text(&sub)).activatable(true).build();
                row.add_prefix(&thumb(*app_id));
                let (c, id) = (ctx.clone(), *app_id);
                row.connect_activated(move |_| c.go(Route::Game(id)));
                done.prepend(&row);
                done_group.set_visible(true);
                stack.set_visible_child_name("list");
            }
            Event::VerifyFinished { app_id, result } => {
                let name = ctx.state.borrow().app_name(*app_id).unwrap_or("Game").to_string();
                match result {
                    Ok(r) if r.cancelled => ctx.toast(&format!("{name}: verification cancelled")),
                    Ok(r) if r.healthy() => ctx.toast(&format!("{name}: all {} files are fine", r.files)),
                    Ok(r) => {
                        // Like Steam: fetch what's missing or damaged (the downloader
                        // checks what's on disk and only gets what differs).
                        ctx.toast(&format!("{name}: {} missing and {} damaged files, downloading them again", r.missing.len(), r.corrupt.len()));
                        super::game::queue_install(&ctx, *app_id, String::new());
                    }
                    Err(e) => ctx.toast(&format!("{name}: verification failed: {e}")),
                }
            }
            _ => {}
        });
    }
    Rc::new(Downloads { widget: stack.upcast() })
}

fn thumb(id: AppId) -> gtk::Picture {
    let pic = gtk::Picture::builder().width_request(120).height_request(56).content_fit(gtk::ContentFit::Cover).css_classes(["capsule"]).build();
    images::set_picture(&pic, vec![model::art::header(id)]);
    pic
}

fn eta(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs}s"),
        60..3600 => format!("{}m", secs / 60),
        _ => format!("{}h {}m", secs / 3600, secs % 3600 / 60),
    }
}

fn make_row(ctx: &Rcx, id: AppId, name: &str) -> Row {
    let title = gtk::Label::builder().label(name).xalign(0.0).css_classes(["heading"]).ellipsize(gtk::pango::EllipsizeMode::End).build();
    let status = gtk::Label::builder().xalign(0.0).css_classes(["dim-label", "caption"]).build();
    let progress = gtk::ProgressBar::new();
    let text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).hexpand(true).valign(gtk::Align::Center).build();
    text.append(&title);
    text.append(&progress);
    text.append(&status);
    let pause = gtk::Button::builder().icon_name("media-playback-pause-symbolic").valign(gtk::Align::Center).css_classes(["circular", "flat"]).build();
    let now = gtk::Button::builder().icon_name("go-top-symbolic").tooltip_text("Download now").valign(gtk::Align::Center).css_classes(["circular", "flat"]).build();
    let cancel = gtk::Button::builder().icon_name("process-stop-symbolic").tooltip_text("Cancel").valign(gtk::Align::Center).css_classes(["circular", "flat"]).build();
    let open = gtk::Button::builder().icon_name("go-next-symbolic").tooltip_text("Open game page").valign(gtk::Align::Center).css_classes(["circular", "flat"]).build();
    let hbox = gtk::Box::builder().spacing(12).margin_top(8).margin_bottom(8).margin_start(8).margin_end(8).build();
    hbox.append(&thumb(id));
    hbox.append(&text);
    hbox.append(&now);
    hbox.append(&pause);
    hbox.append(&cancel);
    hbox.append(&open);
    let row = gtk::ListBoxRow::builder().child(&hbox).activatable(false).build();
    {
        let c = ctx.clone();
        pause.connect_clicked(move |_| {
            let paused = c.state.borrow().downloads.get(&id).is_some_and(|d| d.paused);
            let verifying = c.state.borrow().downloads.get(&id).is_some_and(|d| d.phase == DownloadPhase::Verifying);
            if verifying {
                return;
            }
            c.send(if paused { Command::ResumeDownload { app_id: id } } else { Command::PauseDownload { app_id: id } });
        });
    }
    {
        let c = ctx.clone();
        cancel.connect_clicked(move |_| {
            let verifying = c.state.borrow().downloads.get(&id).is_some_and(|d| d.phase == DownloadPhase::Verifying);
            c.send(if verifying { Command::CancelVerify { app_id: id } } else { Command::CancelDownload { app_id: id } });
        });
    }
    {
        let c = ctx.clone();
        now.connect_clicked(move |_| c.send(Command::DownloadNow { app_id: id }));
    }
    {
        let c = ctx.clone();
        open.connect_clicked(move |_| c.go(Route::Game(id)));
    }
    Row { row, status, progress, pause, now }
}
