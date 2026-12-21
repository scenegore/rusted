# Rusted

An unofficial, native Steam client written in Rust, with a GTK4 + libadwaita
interface. Linux first (Proton through umu-launcher), with Windows and macOS
builds planned. **Not affiliated with or endorsed by Valve.** Steam is a
trademark of Valve Corporation.

> **Status: early, untested against a real account.** Everything below
> builds and its 377 tests pass on Linux, but sign-in, downloads and launching
> haven't been tried with a live Steam account yet. Expect rough edges.

## What's in it

- **Sign in**: saved accounts, password with Steam Guard (mobile code, email
  code, approve on phone), QR code for the Steam Mobile app, offline mode.
- **Library**: every owned game as a cover grid; search, installed/not
  installed/tools filters, Steam collections, sorting by name, last played,
  playtime or size. Game pages with Play / Install / Update / Stop, download
  progress, achievements, playtime, and how the game runs here.
- **Properties**: Steam-style launch options, forcing a Proton build per game,
  installed files, Proton prefix, verify, uninstall.
- **Downloads**: queue with pause, resume, cancel and "download now", speed,
  time left, verification with automatic repair, speed limit settings,
  library folders.
- **Store**: featured and front-page sections, search, game pages
  (screenshots, description, requirements, reviews, price), wishlist,
  discovery queue, cart. Checkout opens Steam's website.
- **Friends**: friends list (requests, in game, online, offline), chat with
  history and typing notices, group chats, join game, nicknames, remove,
  block, add friends by name or SteamID.
- **Community**: profiles with games and comments, inventory with Market
  prices and selling, Market search, your listings and buy orders, trade
  offers (accept, decline, cancel), notifications.
- **Themes**: Adwaita (follows your desktop), Midnight, Nord and Paper built
  in, plus your own CSS themes in `~/.config/rusted/themes/`. Light/dark and
  accent color settings.

Not there yet: voice chat, the in-game overlay, Big Picture mode, Steam
features inside native Linux games (achievements, cloud from the game itself),
Workshop browsing, screenshots, badges, and Windows/macOS builds.

## Themes

A theme is a CSS file that sets libadwaita's CSS variables. Copy
`~/.config/rusted/themes/example.css`, change the colors, and pick it in
Settings > Appearance:

```css
/* @name My Theme
   @scheme dark */
:root {
  --window-bg-color: #1e1e2e;
  --accent-bg-color: #cba6f7;
}
.capsule-badge { background: #a6e3a1; }
```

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
# voice chat (optional) needs CMake, so leave it out of test runs
cargo test --workspace --exclude voice
```

Saved sign-ins are kept in your desktop's keyring (Secret Service), never in
plain files.

## License

MIT, see [LICENSE](LICENSE). Includes SteamInRust's MIT-licensed code.
