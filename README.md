# Rusted

An unofficial, native Steam client written in Rust, with a GTK4 + libadwaita
interface. Linux first (Proton through umu-launcher), with Windows and macOS
builds planned. **Not affiliated with or endorsed by Valve.** Steam is a
trademark of Valve Corporation.

> **Status: early work in progress.** The Steam backend builds and its tests
> pass on Linux; the GTK interface is being written. Nothing here is ready to
> use yet.

## How it's built

- **Backend** (`vendor/`): the UI-free crates of
  [SteamInRust](https://github.com/madonchik123/SteamInRust) (MIT): Steam's
  connection and login (QR, password + Steam Guard), PICS library, its own
  depot downloader, store, friends and chat, community, inventory, Market.
  Pinned to one commit; Rusted's changes are listed in
  [`vendor/PROVENANCE.md`](vendor/PROVENANCE.md).
- **Linux layer**: Windows games run in Proton. Rusted finds GE-Proton,
  Valve's Proton builds and umu-launcher; with umu installed, games run in the
  Steam Linux Runtime with protonfixes, and umu can download GE-Proton itself.
  Games with anti-cheat (EAC, BattlEye, VAC) are handed to the official Steam
  client. Launch options use Steam's syntax:
  `VAR=1 gamemoderun mangohud %command% -args`.
- **Interface** (`app/`): GTK4 + libadwaita, with themes (Adwaita by default).

## Building

Needs Rust 1.85+, GTK 4.14+ and libadwaita 1.6+ development files.

```sh
# Fedora
sudo dnf install gtk4-devel libadwaita-devel openssl-devel
# Optional, for Windows games
sudo dnf install umu-launcher

cargo build --release
cargo test --workspace
```

Saved sign-ins are kept in your desktop's keyring (Secret Service), never in
plain files.

## License

MIT, see [LICENSE](LICENSE). Includes SteamInRust's MIT-licensed code.
