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
            let script = runner.wine.join("proton");
            make_executable(&script);
            if let Err(e) = unpack_dist(&runner.wine) {
                // Its script tries by itself then.
                tracing::warn!("couldn't unpack {}: {e}", runner.name);
            }
            let mut c = std::process::Command::new(script);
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

/// Rusted: let Linux run a Proton script that was downloaded without the
/// permission for it (by a Rusted from before the downloader set it).
fn make_executable(script: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(m) = std::fs::metadata(script) else { return };
    let mode = m.permissions().mode();
    if m.is_file() && mode & 0o100 == 0 {
        if let Err(e) = std::fs::set_permissions(script, std::fs::Permissions::from_mode(mode | 0o755)) {
            tracing::warn!("couldn't make {} executable: {e}", script.display());
        }
    }
}

/// Rusted: Proton 8 and older come as an archive that their script unpacks on
/// first use. Python 3.14 refuses to (the prefix inside links `z:` to `/`),
/// so it's done here, when the script would. Blocking.
fn unpack_dist(proton: &Path) -> Result<(), String> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(archive) = ["", ".xz", ".bz2", ".gz"].iter().map(|x| proton.join(format!("proton_dist.tar{x}"))).find(|p| p.is_file()) else { return Ok(()) };
    let version = std::fs::read(proton.join("version")).map_err(|e| format!("version: {e}"))?;
    let dist = proton.join("dist");
    if std::fs::read(dist.join("version")).is_ok_and(|v| v == version) {
        return Ok(());
    }
    tracing::info!("unpacking {}", archive.display());
    let scratch = proton.join(".dist-unpack");
    let clear = |dir: &Path| if dir.exists() { std::fs::remove_dir_all(dir) } else { Ok(()) };
    let unpack = || -> Result<(), String> {
        clear(&scratch).and_then(|_| std::fs::create_dir(&scratch)).map_err(|e| e.to_string())?;
        let out = std::process::Command::new("tar").arg("-xf").arg(&archive).arg("-C").arg(&scratch).output().map_err(|e| format!("tar: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("tar failed").to_string());
        }
        // Last, like the script: with it there, the folder is complete.
        std::fs::write(scratch.join("version"), &version).map_err(|e| e.to_string())?;
        clear(&dist).and_then(|_| std::fs::rename(&scratch, &dist)).map_err(|e| e.to_string())
    };
    unpack().inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&scratch);
    })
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
        // Until they run `sleep` itself, their environment can't be read.
        for p in [&launcher, &game, &other] {
            while data_path_of(p.id()).is_none() {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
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

    #[test]
    fn old_protons_are_unpacked_once() {
        let dir = std::env::temp_dir().join(format!("rusted-dist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src/pfx")).unwrap();
        std::fs::write(dir.join("src/wine"), b"w").unwrap();
        std::os::unix::fs::symlink("/", dir.join("src/pfx/z:")).unwrap();
        // Nothing to unpack: newer Protons.
        assert_eq!(super::unpack_dist(&dir), Ok(()));
        assert!(!dir.join("dist").exists());
        assert!(std::process::Command::new("tar").arg("-cf").arg(dir.join("proton_dist.tar")).arg("-C").arg(dir.join("src")).arg(".").status().unwrap().success());
        std::fs::write(dir.join("version"), b"1 proton-7").unwrap();
        // What a failed try left goes.
        std::fs::create_dir_all(dir.join("dist/half")).unwrap();
        assert_eq!(super::unpack_dist(&dir), Ok(()));
        assert!(dir.join("dist/wine").is_file() && !dir.join("dist/half").exists());
        assert_eq!(std::fs::read_link(dir.join("dist/pfx/z:")).unwrap(), Path::new("/"));
        // Not again until there's another version, and a bad archive changes nothing.
        std::fs::write(dir.join("dist/mine"), b"").unwrap();
        assert_eq!(super::unpack_dist(&dir), Ok(()));
        assert!(dir.join("dist/mine").exists());
        std::fs::write(dir.join("version"), b"2 proton-7").unwrap();
        std::fs::write(dir.join("proton_dist.tar"), b"not an archive").unwrap();
        assert!(super::unpack_dist(&dir).is_err());
        assert!(dir.join("dist/mine").exists() && !dir.join(".dist-unpack").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// `RUSTED_PROTON=<folder> cargo test -p client unpack_real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn unpack_real() {
        let start = std::time::Instant::now();
        println!("{:?} in {:.1} s", super::unpack_dist(Path::new(&std::env::var("RUSTED_PROTON").unwrap())), start.elapsed().as_secs_f32());
    }

    #[test]
    fn proton_without_the_permission_gets_it() {
        use std::os::unix::fs::PermissionsExt;
        let f = std::env::temp_dir().join(format!("rusted-proton-{}", std::process::id()));
        std::fs::write(&f, b"").unwrap();
        let mode = || std::fs::metadata(&f).unwrap().permissions().mode() & 0o777;
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        super::make_executable(&f);
        assert_eq!(mode(), 0o755);
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o700)).unwrap();
        super::make_executable(&f);
        assert_eq!(mode(), 0o700);
        std::fs::remove_file(&f).unwrap();
        super::make_executable(&f);
    }
}
