//! What every screen shares: the Steam engine, the session state built from
//! its events, the local library, settings, and a way to listen for events.

use crate::settings::Settings;
use client::{Client, Command, Event, State};
use local::LocalState;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// Returns false once it is no longer wanted (its screen is gone).
type Listener = Rc<dyn Fn(&Event) -> bool>;

/// Places one screen can send the user to.
#[derive(Debug, Clone)]
pub enum Route {
    /// A game's library page.
    Game(model::AppId),
    /// A game's store page.
    StoreApp(model::AppId),
    Profile(model::SteamId),
    Chat(model::SteamId),
}

pub struct Ctx {
    client: Client,
    pub state: RefCell<State>,
    pub local: RefCell<LocalState>,
    pub settings: RefCell<Settings>,
    listeners: RefCell<Vec<Listener>>,
    toasts: RefCell<Option<adw::ToastOverlay>>,
    pub store: RefCell<store::StoreClient>,
    router: RefCell<Option<Rc<dyn Fn(Route)>>>,
}

pub type Rcx = Rc<Ctx>;

impl Ctx {
    /// Start the engine and pump its events into the main loop.
    pub fn start() -> Rcx {
        let (tx, rx) = async_channel::unbounded::<Event>();
        let client = Client::spawn(&crate::rt::handle(), Arc::new(move |e| {
            let _ = tx.send_blocking(e);
        }));
        let settings = Settings::load();
        let local = client::store::load_local(None).unwrap_or_else(|e| {
            tracing::info!("no local Steam library yet: {e}");
            empty_local()
        });
        let ctx = Rc::new(Ctx {
            client,
            state: RefCell::new(State::default()),
            local: RefCell::new(local),
            store: RefCell::new(store::StoreClient::new("US", &settings.language)),
            settings: RefCell::new(settings),
            listeners: RefCell::new(Vec::new()),
            toasts: RefCell::new(None),
            router: RefCell::new(None),
        });
        ctx.send_settings();
        let weak = Rc::downgrade(&ctx);
        gtk::glib::spawn_future_local(async move {
            while let Ok(e) = rx.recv().await {
                let Some(ctx) = weak.upgrade() else { break };
                ctx.dispatch(e);
            }
        });
        ctx
    }

    pub fn send(&self, cmd: Command) {
        self.client.send(cmd);
    }

    /// Call `f` for every event from now on (after the state has it).
    pub fn listen(&self, f: impl Fn(&Event) + 'static) {
        self.listeners.borrow_mut().push(Rc::new(move |e| {
            f(e);
            true
        }));
    }

    /// Like [`Ctx::listen`], for as long as `owner` exists: `f` gets it back.
    pub fn listen_for<W: gtk::prelude::IsA<gtk::glib::Object>>(&self, owner: &W, f: impl Fn(&W, &Event) + 'static) {
        let weak = gtk::glib::WeakRef::<W>::new();
        weak.set(Some(owner));
        self.listeners.borrow_mut().push(Rc::new(move |e| match weak.upgrade() {
            Some(w) => {
                f(&w, e);
                true
            }
            None => false,
        }));
    }

    fn dispatch(&self, e: Event) {
        self.state.borrow_mut().apply(&e);
        match &e {
            Event::LoggedIn { account, .. } => {
                let mut s = self.settings.borrow_mut();
                s.auto_login = Some(account.clone());
                s.save();
            }
            Event::AccountInfo { country, .. } if !country.is_empty() => {
                let lang = self.settings.borrow().language.clone();
                let fresh = self.store.borrow().with_locale(country, &lang);
                *self.store.borrow_mut() = fresh;
            }
            Event::LoggedOut { reason } if reason == "Logged out" => {
                let mut s = self.settings.borrow_mut();
                s.auto_login = None;
                s.save();
            }
            // It may have been a Proton build.
            Event::DownloadFinished { .. } => {
                client::compat::rescan();
                self.reload_local();
            }
            Event::GameStopped { .. } | Event::VerifyFinished { .. } => self.reload_local(),
            // Cloud "off" lists every game, so it needs the library.
            Event::Apps(_) if !self.settings.borrow().cloud => self.send_settings(),
            Event::Error(msg) => self.toast(msg),
            Event::StoreError(msg) => self.toast(msg),
            _ => {}
        }
        let listeners: Vec<Listener> = self.listeners.borrow().clone();
        let mut gone = Vec::new();
        for l in &listeners {
            if !l(&e) {
                gone.push(l.clone());
            }
        }
        if !gone.is_empty() {
            self.listeners.borrow_mut().retain(|l| !gone.iter().any(|g| Rc::ptr_eq(g, l)));
        }
    }

    /// Tell the engine the saved download and cloud settings.
    pub fn send_settings(&self) {
        let (limit, conc, cloud) = {
            let s = self.settings.borrow();
            (s.download_limit_kbps, s.download_concurrency.clamp(1, 32), s.cloud)
        };
        self.send(Command::DownloadLimits { limit_kbps: limit, concurrency: conc });
        let root = self.local.borrow().steam_root.clone();
        let disabled = if cloud { Vec::new() } else { self.state.borrow().apps.as_ref().map(|a| a.keys().copied().collect()).unwrap_or_default() };
        self.send(Command::CloudSettings { steam_root: (!root.as_os_str().is_empty()).then_some(root), disabled });
    }

    /// Read the installed games again (after an install, uninstall or move).
    pub fn reload_local(&self) {
        let root = self.local.borrow().steam_root.clone();
        let root = (!root.as_os_str().is_empty()).then_some(root);
        match client::store::load_local(root) {
            Ok(l) => *self.local.borrow_mut() = l,
            Err(e) => tracing::warn!("local library: {e}"),
        }
    }

    pub fn set_router(&self, f: impl Fn(Route) + 'static) {
        *self.router.borrow_mut() = Some(Rc::new(f));
    }

    /// Go to another screen.
    pub fn go(&self, r: Route) {
        let f = self.router.borrow().clone();
        if let Some(f) = f {
            f(r);
        }
    }

    pub fn set_toast_overlay(&self, o: &adw::ToastOverlay) {
        *self.toasts.borrow_mut() = Some(o.clone());
    }

    /// What dialogs that don't belong to one page open over.
    pub fn dialog_parent(&self) -> Option<adw::ToastOverlay> {
        self.toasts.borrow().clone()
    }

    pub fn toast(&self, text: &str) {
        if let Some(o) = self.toasts.borrow().as_ref() {
            let t = adw::Toast::new(&gtk::glib::markup_escape_text(text));
            t.set_timeout(5);
            o.add_toast(t);
        }
    }

    /// The Steam folder and library to install into, made if needed.
    pub fn install_target(&self) -> (std::path::PathBuf, std::path::PathBuf) {
        let l = self.local.borrow();
        let root = if l.steam_root.as_os_str().is_empty() { local::default_steam_root().unwrap_or_default() } else { l.steam_root.clone() };
        let library = l.libraries.first().cloned().unwrap_or_else(|| root.clone());
        (root, library)
    }
}

fn empty_local() -> LocalState {
    let root = local::default_steam_root().unwrap_or_default();
    LocalState { libraries: vec![root.clone()], steam_root: root, ..Default::default() }
}

/// Runs `f` once, a little later, however many times it's asked in between:
/// for redrawing a list after a burst of events.
#[derive(Clone, Default)]
pub struct Debounce(Rc<Cell<bool>>);

impl Debounce {
    pub fn run(&self, ms: u64, f: impl FnOnce() + 'static) {
        if self.0.replace(true) {
            return;
        }
        let flag = self.0.clone();
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(ms), move || {
            flag.set(false);
            f();
        });
    }
}
