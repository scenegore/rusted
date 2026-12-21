# Vendored code

The crates in this folder come from **SteamInRust**
(https://github.com/madonchik123/SteamInRust), MIT-licensed, at commit
`50dfc7e9f3baeb1aee79a0e280b09d8d6322497d` (2026-12-21). Its license is in
[`LICENSE-SteamInRust`](LICENSE-SteamInRust).

Crates taken: `auth`, `client`, `depot`, `local`, `model`, `net`, `proto`,
`store`, `vdf`, `voice`. None of them depend on a UI toolkit. They were read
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
| `client/src/compat.rs` | `linux_umu()`: whether umu-launcher is installed, for the interface. |
