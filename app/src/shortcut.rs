//! Starting a game from outside: `rusted --play <app id>`, which game
//! shortcuts run. An open Rusted gets the request instead of a second one.

use crate::ctx::{Rcx, Route};
use client::Event;
use model::AppId;
use std::cell::Cell;
use std::rc::Rc;

thread_local! {
    /// Asked for, and waiting for the sign-in and the library.
    static WAITING: Cell<Option<AppId>> = const { Cell::new(None) };
}

/// The game the command line asks for: `--play <id>`, or one of Steam's own
/// links (`steam://rungameid/<id>`, `steam://run/<id>`).
pub fn parse(args: &[String]) -> Result<Option<AppId>, String> {
    let bad = |a: &str| format!("Not a Steam game: {a}\nUsage: rusted [--play <app id>]");
    let id = |s: &str| s.parse::<AppId>().ok().filter(|id| *id > 0);
    match args {
        [] => Ok(None),
        [flag, game] if flag == "--play" => id(game).map(Some).ok_or_else(|| bad(game)),
        [link] => link
            .strip_prefix("steam://rungameid/")
            .or_else(|| link.strip_prefix("steam://run/"))
            .and_then(|s| id(s.trim_end_matches('/')))
            .map(Some)
            .ok_or_else(|| bad(link)),
        _ => Err(bad(&args.join(" "))),
    }
}

/// Start waiting games once signed in with a library.
pub fn init(ctx: &Rcx) {
    let weak = Rc::downgrade(ctx);
    ctx.listen(move |e| {
        if let (Event::LoggedIn { .. } | Event::Apps(_), Some(c)) = (e, weak.upgrade()) {
            start_waiting(&c);
        }
    });
}

/// Show a game and start it, now or as soon as it can be.
pub fn play(ctx: &Rcx, id: AppId) {
    WAITING.set(Some(id));
    start_waiting(ctx);
}

fn start_waiting(ctx: &Rcx) {
    let ready = {
        let st = ctx.state.borrow();
        // Cloud saves need the library's details, so not before it's here.
        st.phase == client::state::Phase::LoggedIn && st.apps.is_some()
    };
    if !ready {
        return;
    }
    let Some(id) = WAITING.take() else { return };
    tracing::info!("starting {id} from a shortcut");
    ctx.go(Route::Game(id));
    if ctx.state.borrow().playing == Some(id) {
        ctx.toast("It's already running");
    } else if !crate::ui::game::start(ctx, id) {
        ctx.toast("Install the game first");
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    fn p(a: &[&str]) -> Result<Option<u32>, String> {
        parse(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn reads_the_game_to_start() {
        assert_eq!(p(&[]), Ok(None));
        assert_eq!(p(&["--play", "1761390"]), Ok(Some(1761390)));
        assert_eq!(p(&["steam://rungameid/246580"]), Ok(Some(246580)));
        assert_eq!(p(&["steam://run/246580/"]), Ok(Some(246580)));
        for bad in [&["--play"][..], &["--play", "x"], &["--play", "0"], &["steam://openurl/https://a"], &["steam://run/1//-arg/"], &["--play", "1", "2"]] {
            assert!(p(bad).is_err(), "{bad:?}");
        }
    }
}
