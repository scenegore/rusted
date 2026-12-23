//! What ProtonDB's players use for a game: reads the game's latest reports
//! and picks the Proton version most of the working ones ran with.
//!
//! ProtonDB's documented summary has no Proton versions, so this reads the
//! report files its own website uses. Their names are derived from the app id
//! and the site's report counter (see [`file_id`]). That isn't a published
//! API: when it changes, lookups fail and games use the default Proton.

use client::compat::{self, Kind, Runner};
use model::AppId;
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

const SITE: &str = "https://www.protondb.com/data";
/// Report files are around 100 KB; anything far bigger isn't one.
const MAX_BYTES: usize = 8 << 20;

/// A Proton version as reports name it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Version {
    /// Valve's stable Proton: "10.0".
    Valve(String),
    Experimental,
    /// A GE-Proton release: "GE-Proton10-34".
    Ge(String),
}

impl Version {
    pub fn name(&self) -> String {
        match self {
            Version::Valve(v) => format!("Proton {v}"),
            Version::Experimental => "Proton Experimental".into(),
            Version::Ge(tag) => tag.clone(),
        }
    }

    /// Is `r` this version? Valve's builds are told by their folder
    /// ("Proton 9.0 (Beta)"): it stays the same through their small updates.
    fn is(&self, r: &Runner) -> bool {
        if r.kind != Kind::Proton {
            return false;
        }
        let folder = r.wine.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match self {
            Version::Ge(tag) => ge_tag(&folder).as_ref() == Some(tag),
            _ => self.is_app(&folder),
        }
    }

    /// Is this the Steam app (or its folder) with this version of Valve's Proton?
    pub fn is_app(&self, name: &str) -> bool {
        match self {
            Version::Valve(v) => name.strip_prefix("Proton ").and_then(|n| n.split(' ').next()) == Some(v),
            Version::Experimental => matches!(name, "Proton Experimental" | "Proton - Experimental"),
            Version::Ge(_) => false,
        }
    }

    /// This version on this computer.
    pub fn installed(&self) -> Option<Runner> {
        compat::runners().into_iter().find(|r| self.is(r))
    }
}

/// The version most working reports used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub version: Version,
    /// Working reports with it (for GE-Proton: with any GE-Proton)...
    pub votes: usize,
    /// ...out of the working reports that name a version.
    pub of: usize,
    /// More used this one, but it's too old for Rusted.
    pub too_old: Option<Version>,
}

impl Pick {
    pub fn summary(&self) -> String {
        let what = match &self.version {
            Version::Ge(tag) => format!("GE-Proton, mostly {tag}"),
            v => v.name(),
        };
        match &self.too_old {
            None => format!("ProtonDB: most players use {what} ({} of {} recent working reports)", self.votes, self.of),
            Some(old) => format!("ProtonDB: {} of {} recent working reports use {what}. More use {}, which is too old for Steam features in Rusted", self.votes, self.of, old.name()),
        }
    }
}

#[derive(Deserialize)]
struct Counts {
    reports: u64,
    timestamp: u64,
}

#[derive(Deserialize)]
struct Reports {
    #[serde(default)]
    reports: Vec<Report>,
}

#[derive(Deserialize)]
struct Report {
    responses: Responses,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Responses {
    answer_to_what_game: Option<String>,
    verdict: Option<String>,
    variant: Option<String>,
    proton_version: Option<String>,
    custom_proton_version: Option<String>,
}

/// "10.0-3" → "10.0".
fn valve_version(v: &str) -> Option<String> {
    let v = v.trim().split('-').next()?;
    let (major, minor) = v.split_once('.')?;
    let digits = |s: &str| (1..=3).contains(&s.len()) && s.chars().all(|c| c.is_ascii_digit());
    (digits(major) && digits(minor)).then(|| v.to_string())
}

/// The numbers in "GE-Proton10-34", for sorting.
fn ge_numbers(tag: &str) -> Option<(u32, u32)> {
    let (major, minor) = tag.strip_prefix("GE-Proton")?.split_once('-')?;
    let num = |s: &str| s.chars().all(|c| c.is_ascii_digit()).then(|| s.parse().ok()).flatten();
    Some((num(major)?, num(minor)?))
}

/// A GE-Proton release name. Newer builds' folders end in "-x86_64". Players
/// type these by hand, so anything else is left out.
fn ge_tag(s: &str) -> Option<String> {
    let s = s.trim();
    let s = s.strip_suffix("-x86_64").unwrap_or(s);
    let (major, minor) = ge_numbers(s)?;
    Some(format!("GE-Proton{major}-{minor}"))
}

/// Count the working reports. GE-Proton's many releases count together, so
/// they aren't outvoted just for being many; then its most used one is it.
fn tally(app: AppId, reports: &[Report]) -> Option<Pick> {
    let mut valve: HashMap<Version, usize> = HashMap::new();
    let mut ge: HashMap<String, usize> = HashMap::new();
    let id = app.to_string();
    for r in reports.iter().map(|r| &r.responses) {
        if r.verdict.as_deref() != Some("yes") || r.answer_to_what_game.as_deref().is_some_and(|g| g != id) {
            continue;
        }
        // Others ("native", "notListed") don't say which Proton it was.
        let version = match r.variant.as_deref() {
            Some("official" | "older") => r.proton_version.as_deref().and_then(valve_version).map(Version::Valve),
            Some("experimental") => Some(Version::Experimental),
            Some("ge") => r.custom_proton_version.as_deref().and_then(ge_tag).map(Version::Ge),
            _ => None,
        };
        match version {
            Some(Version::Ge(tag)) => *ge.entry(tag).or_default() += 1,
            Some(v) => *valve.entry(v).or_default() += 1,
            None => {}
        }
    }
    let ge_votes: usize = ge.values().sum();
    let of = ge_votes + valve.values().sum::<usize>();
    // Those Rusted can't use lose their votes, but are still told about.
    let (old_ge, ge): (HashMap<_, _>, HashMap<_, _>) = ge.into_iter().partition(|(tag, _)| compat::proton_too_old(tag));
    let (old, valve): (HashMap<_, _>, HashMap<_, _>) = valve.into_iter().partition(|(v, _)| matches!(v, Version::Valve(v) if compat::proton_too_old(v)));
    let old_ge_votes: usize = old_ge.values().sum();
    let best = |ge: HashMap<String, usize>, votes: usize| ge.into_iter().max_by_key(|(tag, n)| (*n, ge_numbers(tag))).map(|(tag, _)| (Version::Ge(tag), votes));
    let best_ge = best(ge, ge_votes - old_ge_votes);
    let best_old = old.into_iter().chain(best(old_ge, old_ge_votes)).max_by_key(|(v, n)| (*n, v.name()));
    // On a tie: Valve's newest, then Experimental, then GE.
    let order = |v: &Version| match v {
        Version::Valve(v) => (2, v.split('.').filter_map(|n| n.parse::<u32>().ok()).collect::<Vec<_>>()),
        Version::Experimental => (1, Vec::new()),
        Version::Ge(_) => (0, Vec::new()),
    };
    let (version, votes) = valve.into_iter().chain(best_ge).max_by_key(|(v, n)| (*n, order(v)))?;
    let too_old = best_old.filter(|(_, n)| *n > votes).map(|(v, _)| v);
    Some(Pick { version, votes, of, too_old })
}

/// The number ProtonDB's website names a game's report file with.
fn file_id(app: AppId, c: &Counts) -> Option<u32> {
    let part = |a: u64, b: u64| Some(format!("{b}p{}", a.checked_mul(b.checked_rem(c.timestamp)?)?));
    let app = u64::from(app);
    let key = format!("p{}*vRT{}undefinedm", part(app, c.reports)?, part(1, app)?);
    Some(key.bytes().fold(0i32, |h, b| h.wrapping_mul(31).wrapping_add(i32::from(b))).unsigned_abs())
}

/// `None` when the server has no such file.
async fn get(http: &reqwest::Client, url: &str) -> Result<Option<Vec<u8>>, String> {
    let resp = http.get(url).send().await.map_err(|e| e.to_string())?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let mut resp = resp.error_for_status().map_err(|e| e.to_string())?;
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_BYTES {
            return Err("the answer is far bigger than expected".into());
        }
    }
    Ok(Some(body))
}

async fn fetch(app: AppId) -> Result<Option<Pick>, String> {
    let http = reqwest::Client::builder()
        .user_agent(concat!("Rusted/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let counts = get(&http, &format!("{SITE}/counts.json")).await?.ok_or("no report counter")?;
    let counts: Counts = serde_json::from_slice(&counts).map_err(|e| format!("report counter: {e}"))?;
    let id = file_id(app, &counts).ok_or("unexpected report counter")?;
    // No file: nobody has reported on this game.
    let Some(body) = get(&http, &format!("{SITE}/reports/all-devices/app/{id}.json")).await? else { return Ok(None) };
    let reports: Reports = serde_json::from_slice(&body).map_err(|e| format!("reports: {e}"))?;
    Ok(tally(app, &reports.reports))
}

thread_local! {
    /// Games looked up since the start; `None` while asking or without a pick.
    static PICKS: RefCell<HashMap<AppId, Option<Pick>>> = RefCell::new(HashMap::new());
}

/// Ask ProtonDB about a game, once per start; `done` runs if there's a pick.
pub fn look_up(app: AppId, done: impl FnOnce() + 'static) {
    if PICKS.with(|p| p.borrow().contains_key(&app)) {
        return;
    }
    PICKS.with(|p| p.borrow_mut().insert(app, None));
    crate::rt::spawn(fetch(app), move |r| match r {
        Ok(Some(pick)) => {
            tracing::info!("app {app}: {}", pick.summary());
            PICKS.with(|p| p.borrow_mut().insert(app, Some(pick)));
            done();
        }
        Ok(None) => tracing::info!("app {app}: ProtonDB has no reports naming a Proton version"),
        Err(e) => {
            tracing::info!("app {app}: ProtonDB lookup failed: {e}");
            // Ask again when the page is next opened or redrawn later on.
            gtk::glib::timeout_add_local_once(Duration::from_secs(60), move || {
                PICKS.with(|p| p.borrow_mut().remove(&app));
            });
        }
    });
}

pub fn pick(app: AppId) -> Option<Pick> {
    PICKS.with(|p| p.borrow().get(&app).cloned().flatten())
}

/// Make the game use the pick, if that version is on this computer.
pub fn apply(app: AppId, pick: &Pick) -> bool {
    let Some(runner) = pick.version.installed() else { return false };
    let mut cfg = compat::load();
    if cfg.suggested.get(&app) != Some(&runner.id) {
        cfg.suggested.insert(app, runner.id);
        if let Err(e) = compat::save(&cfg) {
            tracing::warn!("couldn't save ProtonDB's pick: {e}");
        }
        client::forget_launch_mode(app);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn report(verdict: &str, variant: &str, version: &str, custom: &str) -> String {
        format!(r#"{{"id":"x","responses":{{"answerToWhatGame":"5","verdict":"{verdict}","variant":"{variant}","protonVersion":"{version}","customProtonVersion":"{custom}"}}}}"#)
    }

    fn count(list: &[String]) -> Option<Pick> {
        let r: Reports = serde_json::from_str(&format!(r#"{{"page":1,"reports":[{}]}}"#, list.join(","))).unwrap();
        tally(5, &r.reports)
    }

    fn runner(folder: &str) -> Runner {
        Runner { id: folder.into(), name: folder.into(), kind: Kind::Proton, wine: Path::new("/x").join(folder) }
    }

    #[test]
    fn counts_working_reports_that_name_a_version() {
        let mut l = vec![report("yes", "official", "10.0-3", ""); 3];
        l.extend(vec![report("yes", "notListed", "10.0-3", ""); 9]);
        l.extend(vec![report("yes", "native", "10.0-3", ""); 9]);
        l.extend(vec![report("no", "experimental", "10.0-3", ""); 9]);
        l.push(report("yes", "older", "9.0-4", ""));
        assert_eq!(count(&l), Some(Pick { version: Version::Valve("10.0".into()), votes: 3, of: 4, too_old: None }));
        assert_eq!(count(&[]), None);
    }

    #[test]
    fn ge_releases_count_together() {
        let l = [
            report("yes", "official", "10.0-3", ""),
            report("yes", "official", "10.0-3", ""),
            report("yes", "ge", "10.0-3", "GE-Proton10-34"),
            report("yes", "ge", "10.0-3", "GE-Proton11-9-x86_64"),
            report("yes", "ge", "10.0-3", "GE-Proton11-3"),
            report("yes", "ge", "10.0-3", "../../evil"),
        ];
        // Three with one vote each: the newest, compared as numbers.
        assert_eq!(count(&l), Some(Pick { version: Version::Ge("GE-Proton11-9".into()), votes: 3, of: 5, too_old: None }));
    }

    #[test]
    fn versions_too_old_for_rusted_are_passed_over() {
        let mut l = vec![report("yes", "older", "7.0-6", ""); 5];
        l.push(report("yes", "ge", "", "GE-Proton7-55"));
        assert_eq!(count(&l), None);
        l.extend(vec![report("yes", "official", "8.0-5", ""); 2]);
        let p = count(&l).unwrap();
        assert_eq!(p, Pick { version: Version::Valve("8.0".into()), votes: 2, of: 8, too_old: Some(Version::Valve("7.0".into())) });
        assert_eq!(p.summary(), "ProtonDB: 2 of 8 recent working reports use Proton 8.0. More use Proton 7.0, which is too old for Steam features in Rusted");
        l.extend(vec![report("yes", "official", "8.0-5", ""); 4]);
        assert_eq!(count(&l).unwrap().too_old, None);
    }

    #[test]
    fn matches_the_right_build() {
        let v = |s: &str| Version::Valve(s.into());
        assert!(v("10.0").is(&runner("Proton 10.0")) && v("9.0").is(&runner("Proton 9.0 (Beta)")));
        assert!(!v("1.0").is(&runner("Proton 10.0")) && !v("10.0").is(&runner("GE-Proton10-0")));
        assert!(Version::Experimental.is(&runner("Proton - Experimental")));
        let ge = Version::Ge("GE-Proton11-1".into());
        assert!(ge.is(&runner("GE-Proton11-1-x86_64")) && !ge.is(&runner("GE-Proton11-19")));
    }

    #[test]
    fn names_report_files_like_the_website() {
        // Taken from the live site on 2026-12-23.
        let c = Counts { reports: 465470, timestamp: 1797797215 };
        assert_eq!(file_id(1761390, &c), Some(1330389560));
        assert_eq!(file_id(1245620, &c), Some(972244350));
        assert_eq!(file_id(620, &c), Some(1959744884));
        assert_eq!(file_id(5, &Counts { reports: 1, timestamp: 0 }), None);
    }

    /// Asks the real site: `cargo test -p rusted protondb_live -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn protondb_live() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        for app in [1761390, 1245620, 489830, 246580] {
            let pick = rt.block_on(fetch(app)).expect("lookup").expect("a pick");
            println!("{app}: {} -> {:?}", pick.summary(), pick.version.installed().map(|r| r.wine));
        }
        assert_eq!(rt.block_on(fetch(99999999)), Ok(None));
    }
}
