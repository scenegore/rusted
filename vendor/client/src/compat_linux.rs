//! Rusted addition: Steam Play on Linux through Proton.
//!
//! Runners found here (best first):
//! - Proton builds: `compatibilitytools.d/*` (GE-Proton and friends) in every
//!   Steam root, Valve's `Proton*` in every Steam library's `steamapps/common`,
//!   and Rusted's own `compat/runners`.
//! - umu-launcher's automatic builds (`PROTONPATH=GE-Proton` / UMU-Proton),
//!   downloaded by umu itself the first time they are used.
//!
//! When `umu-run` is installed every Proton runs through it, so games get the
//! Steam Linux Runtime container and protonfixes, like Steam. Without umu the
//! `proton` script is called directly (`waitforexitandrun`), the way Steam
//! calls it, with the `STEAM_COMPAT_*` variables it expects.
//!
//! Per-game launch options use Steam's syntax: `VAR=1 gamemoderun %command% -arg`.

use super::{Kind, Runner};
use model::AppId;
use std::path::{Path, PathBuf};

/// Runner ids for umu's automatic Proton builds; the part after the prefix
/// is what goes into `PROTONPATH`.
pub const UMU_PREFIX: &str = "umu:";

/// `umu-run`, if it's installed (PATH, then the usual places).
pub fn umu_run() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("RUSTED_UMU_RUN").map(PathBuf::from) {
        return p.is_file().then_some(p);
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(home) = home() {
        dirs.push(home.join(".local/bin"));
    }
    dirs.extend(["/usr/bin", "/usr/local/bin"].map(PathBuf::from));
    dirs.into_iter().map(|d| d.join("umu-run")).find(|p| p.is_file())
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Steam roots that may hold Proton builds (official, Debian-style, Flatpak).
fn steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(r) = local::find_steam_root() {
        roots.push(r);
    }
    if let Some(h) = home() {
        for rel in [".local/share/Steam", ".steam/root", ".steam/steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam"] {
            roots.push(h.join(rel));
        }
    }
    let mut out: Vec<PathBuf> = Vec::new();
    for r in roots {
        let real = std::fs::canonicalize(&r).unwrap_or(r);
        if real.is_dir() && !out.contains(&real) {
            out.push(real);
        }
    }
    out
}

/// A folder is a Proton build when it has the `proton` script.
fn proton_in(dir: &Path) -> Option<Runner> {
    if !dir.join("proton").is_file() {
        return None;
    }
    let folder = dir.file_name()?.to_string_lossy().into_owned();
    // `version` holds "<timestamp> <name>"; compatibilitytool.vdf has the display name.
    let name = std::fs::read_to_string(dir.join("compatibilitytool.vdf"))
        .ok()
        .and_then(|t| t.lines().find(|l| l.contains("\"display_name\"")).and_then(|l| l.split('"').nth(3)).map(str::to_string))
        .or_else(|| std::fs::read_to_string(dir.join("version")).ok().and_then(|v| v.split_whitespace().nth(1).map(str::to_string)))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| folder.clone());
    let id: String = format!("proton-{folder}").chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' }).collect();
    Some(Runner { id, name, kind: Kind::Proton, wine: dir.to_path_buf() })
}

/// Sort key: GE builds by version first, then Experimental, then Valve's by
/// version, then the rest. Higher sorts first.
fn rank(r: &Runner) -> (u8, Vec<u64>) {
    let n = r.name.to_lowercase();
    let nums: Vec<u64> = n.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect();
    let class = if n.contains("ge-proton") || n.contains("proton-ge") {
        4
    } else if n.contains("experimental") {
        3
    } else if n.starts_with("proton") {
        2
    } else {
        1
    };
    (class, nums)
}

/// Every Proton runner on this computer, best first.
pub fn scan() -> Vec<Runner> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for root in steam_roots() {
        dirs.push(root.join("compatibilitytools.d"));
        let libs = local::library_folders(&root).unwrap_or_else(|_| vec![root.clone()]);
        for lib in libs {
            dirs.push(lib.join("steamapps").join("common"));
        }
    }
    for lib in crate::store::extra_libraries() {
        dirs.push(lib.join("steamapps").join("common"));
    }
    dirs.push(PathBuf::from("/usr/share/steam/compatibilitytools.d"));
    dirs.push(super::runners_dir());
    let mut found: Vec<Runner> = Vec::new();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let path = std::fs::canonicalize(e.path()).unwrap_or_else(|_| e.path());
            if let Some(r) = proton_in(&path) {
                if !found.iter().any(|f| f.wine == r.wine || f.id == r.id) {
                    found.push(r);
                }
            }
        }
    }
    found.sort_by(|a, b| rank(b).cmp(&rank(a)).then_with(|| a.name.cmp(&b.name)));
    if let Some(umu) = umu_run() {
        found.push(Runner { id: format!("{UMU_PREFIX}GE-Proton"), name: "GE-Proton (latest, downloaded by umu)".into(), kind: Kind::Umu, wine: umu.clone() });
        found.push(Runner { id: format!("{UMU_PREFIX}UMU-Proton"), name: "UMU-Proton (latest, downloaded by umu)".into(), kind: Kind::Umu, wine: umu });
    }
    found
}

/// The command that runs a Windows program in `runner` with this prefix
/// (`<compat>/<app>/<runner>/pfx`). Program and arguments are added by the caller.
pub fn command(runner: &Runner, prefix: &Path) -> std::process::Command {
    let data = prefix.parent().unwrap_or(prefix);
    let _ = std::fs::create_dir_all(data);
    let app_id = prefix.parent().and_then(Path::parent).and_then(Path::file_name).and_then(|n| n.to_str()).and_then(|s| s.parse::<AppId>().ok());
    let steam_root = local::find_steam_root().or_else(local::default_steam_root).unwrap_or_else(|| data.to_path_buf());
    let umu = match runner.kind {
        Kind::Umu => Some(runner.wine.clone()),
        _ => umu_run(),
    };
    let mut cmd = match &umu {
        Some(umu) => {
            let mut c = std::process::Command::new(umu);
            // umu makes WINEPREFIX itself and links `pfx` inside it, so the
            // prefix layout stays the same with or without umu.
            c.env("WINEPREFIX", prefix);
            c.env("PROTONPATH", match runner.kind {
                Kind::Umu => runner.id.trim_start_matches(UMU_PREFIX).into(),
                _ => runner.wine.clone().into_os_string(),
            });
            c.env("GAMEID", app_id.map(|a| format!("umu-{a}")).unwrap_or_else(|| "umu-default".into()));
            c.env("STORE", "steam");
            c
        }
        None => {
            let mut c = std::process::Command::new(runner.wine.join("proton"));
            c.arg("waitforexitandrun");
            c
        }
    };
    cmd.env("STEAM_COMPAT_DATA_PATH", data).env("STEAM_COMPAT_CLIENT_INSTALL_PATH", &steam_root);
    if let Some(a) = app_id {
        cmd.env("SteamAppId", a.to_string()).env("SteamGameId", a.to_string()).env("STEAM_COMPAT_APP_ID", a.to_string());
    }
    cmd
}

/// Make the prefix now (Proton does it on first use; doing it here keeps it
/// out of the game's first start and lets the redistributables run in it).
pub fn ensure_prefix(runner: &Runner, prefix: &Path) -> Result<(), String> {
    std::fs::create_dir_all(prefix.parent().unwrap_or(prefix)).map_err(|e| format!("couldn't create the Proton prefix: {e}"))?;
    let status = command(runner, prefix).args(["wineboot", "-u"]).status().map_err(|e| format!("couldn't start {}: {e}", runner.name))?;
    if !status.success() && !prefix.join("system.reg").is_file() {
        return Err(format!("{} couldn't set up its prefix ({status})", runner.name));
    }
    Ok(())
}

// --------------------------------------------------------------- stopping

const DATA_PATH: &str = "STEAM_COMPAT_DATA_PATH";

/// The compat data folder a process runs with.
fn data_path_of(pid: u32) -> Option<Vec<u8>> {
    let env = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    let value = env.split(|b| *b == 0).find_map(|v| v.strip_prefix(DATA_PATH.as_bytes())?.strip_prefix(b"="))?;
    (!value.is_empty()).then(|| value.to_vec())
}

/// Every process running with this compat data folder, except Rusted.
fn in_prefix(data: &[u8]) -> Vec<u32> {
    let me = std::process::id();
    let Ok(rd) = std::fs::read_dir("/proc") else { return Vec::new() };
    rd.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).filter(|p| *p != me && data_path_of(*p).as_deref() == Some(data)).collect()
}

/// Close everything in the prefix that `pid` (the Proton we started) uses:
/// Wine's processes leave its process group, so they're found by their
/// environment. Asks first, then ends what's left after a few seconds.
/// False when `pid` isn't a Proton launch. Blocking.
pub fn stop_prefix(pid: u32) -> bool {
    let Some(data) = data_path_of(pid) else { return false };
    // Rusted itself was started with one (from a Proton game?): not ours to stop.
    if data_path_of(std::process::id()).as_ref() == Some(&data) {
        return false;
    }
    for signal in ["-TERM", "-KILL"] {
        let pids = in_prefix(&data);
        if pids.is_empty() {
            break;
        }
        let _ = std::process::Command::new("kill").arg(signal).args(pids.iter().map(u32::to_string)).stderr(std::process::Stdio::null()).status();
        for _ in 0..50 {
            if in_prefix(&data).is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    true
}

// --------------------------------------------------- Steam-style launch options

/// A game's launch options split Steam's way: `ENV=1 wrapper %command% args`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LaunchOptions {
    pub env: Vec<(String, String)>,
    pub wrappers: Vec<String>,
    pub args: Vec<String>,
}

/// Parse a launch-options string. Without `%command%` everything is game
/// arguments, like Steam.
pub fn parse_options(s: &str) -> LaunchOptions {
    let words = crate::launch::split_args_pub(s);
    let Some(pos) = words.iter().position(|w| w == "%command%") else {
        return LaunchOptions { args: words, ..Default::default() };
    };
    let mut out = LaunchOptions { args: words[pos + 1..].to_vec(), ..Default::default() };
    let mut before = words[..pos].iter();
    for w in before.by_ref() {
        match w.split_once('=') {
            Some((k, v)) if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !k.starts_with(|c: char| c.is_ascii_digit()) => {
                out.env.push((k.to_string(), v.to_string()));
            }
            _ => {
                out.wrappers.push(w.clone());
                break;
            }
        }
    }
    out.wrappers.extend(before.cloned());
    out
}

/// Apply launch options to a ready command: environment, extra arguments,
/// then wrappers in front (`gamemoderun mangohud <program> <args>`).
pub fn apply_options(cmd: std::process::Command, opts: &LaunchOptions) -> std::process::Command {
    let mut cmd = cmd;
    for (k, v) in &opts.env {
        cmd.env(k, v);
    }
    cmd.args(&opts.args);
    if opts.wrappers.is_empty() {
        return cmd;
    }
    let mut wrapped = std::process::Command::new(&opts.wrappers[0]);
    wrapped.args(&opts.wrappers[1..]).arg(cmd.get_program()).args(cmd.get_args());
    for (k, v) in cmd.get_envs() {
        match v {
            Some(v) => wrapped.env(k, v),
            None => wrapped.env_remove(k),
        };
    }
    if let Some(dir) = cmd.get_current_dir() {
        wrapped.current_dir(dir);
    }
    wrapped
}

/// The launch options saved for a game (Properties → Launch options).
pub fn options_for(app_id: AppId) -> LaunchOptions {
    super::load().launch_options.get(&app_id).map(|s| parse_options(s)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_reaches_processes_outside_the_group() {
        use std::os::unix::process::CommandExt;
        use std::process::Command;
        let data = format!("/tmp/rusted-stop-test-{}", std::process::id());
        let sleep = |data: &str| Command::new("sleep").arg("60").env(DATA_PATH, data).process_group(0).spawn().unwrap();
        let (mut launcher, mut game, mut other) = (sleep(&data), sleep(&data), sleep("/tmp/rusted-stop-test-other"));
        // Reap them as they end, or they'd stay listed as zombies.
        let pid = launcher.id();
        let waiter = std::thread::spawn(move || (launcher.wait().unwrap(), game.wait().unwrap()));
        assert!(stop_prefix(pid));
        let (a, b) = waiter.join().unwrap();
        assert!(!a.success() && !b.success());
        assert!(other.try_wait().unwrap().is_none(), "another game was stopped");
        other.kill().unwrap();
        other.wait().unwrap();
    }

    #[test]
    fn steam_style_options() {
        let o = parse_options("DXVK_HUD=1 PROTON_LOG=1 gamemoderun mangohud %command% -novid +fps_max 144");
        assert_eq!(o.env, vec![("DXVK_HUD".into(), "1".into()), ("PROTON_LOG".into(), "1".into())]);
        assert_eq!(o.wrappers, vec!["gamemoderun".to_string(), "mangohud".into()]);
        assert_eq!(o.args, vec!["-novid".to_string(), "+fps_max".into(), "144".into()]);
        let plain = parse_options("-windowed -w 1280");
        assert!(plain.env.is_empty() && plain.wrappers.is_empty());
        assert_eq!(plain.args.len(), 3);
    }

    #[test]
    fn wrappers_go_first() {
        let mut c = std::process::Command::new("/games/x/game");
        c.arg("-a").env("A", "1").current_dir("/games/x");
        let w = apply_options(c, &parse_options("B=2 gamemoderun %command% -z"));
        assert_eq!(w.get_program(), "gamemoderun");
        let args: Vec<_> = w.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args, vec!["/games/x/game", "-a", "-z"]);
        assert_eq!(w.get_envs().count(), 2);
    }

    #[test]
    fn ranks_ge_first() {
        let r = |n: &str| Runner { id: n.into(), name: n.into(), kind: Kind::Proton, wine: PathBuf::new() };
        let mut v = vec![r("Proton 9.0"), r("GE-Proton9-20"), r("Proton - Experimental"), r("GE-Proton10-3")];
        v.sort_by(|a, b| rank(b).cmp(&rank(a)));
        let names: Vec<_> = v.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["GE-Proton10-3", "GE-Proton9-20", "Proton - Experimental", "Proton 9.0"]);
    }
}
