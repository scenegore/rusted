# Vendored code

The crates in this folder come from **SteamInRust**
(https://github.com/madonchik123/SteamInRust), MIT-licensed, at commit
`50dfc7e9f3baeb1aee79a0e280b09d8d6322497d` (2026-12-21). Its license is in
[`LICENSE-SteamInRust`](LICENSE-SteamInRust).

Crates taken: `auth`, `client`, `depot`, `local`, `model`, `net`, `proto`,
`store`, `vdf`, `voice`, plus `steamclient` (the Windows `steamclient64.dll`
that gives games run with Proton their Steam features, unchanged) and
`sonypad` (a dependency of it, unchanged). None of them depend on a UI toolkit. They were read
for where they connect (Valve hosts, plus optional IsThereAnyDeal and
currency-rate lookups), how they keep secrets (OS keyring), and what their
build scripts do (protobuf codegen only) before being added.

## Rusted's changes

Every change is marked with a `Rusted` comment in the code.

| File | Change |
| --- | --- |
| `client/Cargo.toml` | `voice` is an optional feature (off: it needs CMake and has no Linux audio yet). Keyring uses pure-Rust D-Bus (`async-secret-service`) instead of libdbus. |
| `client/src/voice_stub.rs`, `client/src/lib.rs` | Stand-in for voice chat when the feature is off. |
| `client/src/shared/` | Copies of `steamclient/src/protocol.rs` and `overlay/wire.rs`, which `client` included by relative path. |
| `client/src/compat_linux.rs` (new), `client/src/compat.rs` | Steam Play on Linux: Proton runners (GE-Proton, Valve's Proton, umu-launcher's automatic builds), umu-run or the `proton` script, per-game Steam-style launch options (`VAR=1 gamemoderun %command% -args`), the `steamuser` folder in Proton prefixes. |
| `client/src/launch.rs` | On Linux, Windows games with anti-cheat or Steam DRM go to the official client. Launch options apply to native games too. Linux error messages. |
| `client/src/cloud.rs`, tests in `compat.rs` / `launch.rs` | Test expectations for Linux. |
| `client/src/store.rs`, `client/src/launch.rs` | Config folder and keyring entries use Rusted's own id (`io.github.scenegore.Rusted`), so they never mix with a SteamInRust install. |
| `client/src/store.rs` | Keyring calls run on a plain thread: the pure-Rust Secret Service backend blocks on its own runtime, which panicked inside the engine's tokio threads (every sign-in failed). |
| `client/src/compat.rs`, `client/src/launch.rs` | ProtonDB's pick per game (`suggested`, `protondb` in the Steam Play settings), and `forget_mode` to show a change at once. |
| `client/src/compat.rs` | One Proton prefix per game instead of one per version, like Steam, so changing version keeps local saves. |
| `client/src/compat.rs`, `launch.rs`, `session.rs`, `download.rs` | On Linux, games with no Linux version always count as the Windows version: the official client doesn't record it in the manifest. |
| `client/src/launch.rs` | Turns off Proton's `lsteamclient` redirect for games started with our `steamclient64.dll`, which it otherwise takes over. |
| `client/src/compat.rs` | Saves in a Proton prefix are always `steamuser`'s, also before the prefix is made (the first cloud sync put them in another user's folder). |
| `client/src/launch.rs`, `client/src/compat_linux.rs` | Stop closes everything in a Proton game's prefix: Wine's processes leave the process group that was stopped before. |
| `steamclient/src/vt.rs`, `ifaces.rs` | The first `ISteamController` (version string without a number) has its own layout; with SteamController005's, 32-bit games crashed after `Init`. |
| `depot/src/install.rs` | On Linux every downloaded file may be run, like the official client's; `client/src/compat_linux.rs` repairs a Proton downloaded before that. |
| `client/src/compat.rs` | `proton_too_old()`: Protons before 8.0 are never suggested, as our steamclient can't load in them. |
| `client/src/compat_linux.rs` | Unpacks Proton 8 and older itself: their script can't with Python 3.14. |
| `client/src/launch.rs` | `in_folder()`: game files are found whatever their capitals, as on Windows. |
| `client/src/launch.rs` | `official_steam_open()` and `used_elsewhere()`, to explain when the official client and Rusted sign each other out. |
| `client/src/launch.rs` | In a Flatpak, games for the official client open through `steam://` links. |
| `client/src/compat.rs` | `linux_umu()`: whether umu-launcher is installed, for the interface. |
| `client/src/launch.rs` | On Windows, our steamclient DLLs are looked for in `steam\` beside the exe first: their folder goes on the games' `PATH`, and the exe's holds GTK's DLLs. Tests of Linux behavior are left out there. |
