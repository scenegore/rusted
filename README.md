# Rusted

An unofficial, native Steam client written in Rust, with a GTK4 + libadwaita
interface. Linux first (Windows games through Proton), with an early Windows
build and macOS planned. **Not affiliated with or endorsed by Valve.** Steam is a
trademark of Valve Corporation.

> **Status: early.** Signing in, the library, and playing a Windows game
> through Proton with Steam features, achievements and Steam Cloud saves (both
> ways) have worked with a real account on Fedora, with one game so far. That
> game once froze while closing; Stop ends it. Expect rough edges.

## What's in it

- **Sign in**: saved accounts, password with Steam Guard (mobile code, email
  code, approve on phone), QR code for the Steam Mobile app, offline mode.
- **Library**: every owned game as a cover grid; search, installed/not
  installed/tools filters, Steam collections, sorting by name, last played,
  playtime or size. Game pages with Play / Install / Update / Stop, download
  progress, achievements, playtime, and how the game runs here.
- **Properties**: Steam-style launch options, forcing a Proton build per game,
  installed files, Proton prefix, verify, uninstall.
- **Steam Cloud**: saves sync before and after playing, and Rusted asks which
  one to keep when they differ.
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
Workshop browsing, screenshots, badges, and macOS builds.

## Themes

Built in: **Adwaita** (follows your desktop), **OLED** (pure black),
Midnight, Nord and Paper.

**Millennium**: if you use [Millennium](https://steambrew.app) with the
official client, Rusted reads its themes. Color themes written with
variables (all 23 of Adwaita for Steam's: OLED, Catppuccin, Dracula, Nord,
Gruvbox, Tokyo Night…) are translated to libadwaita and appear in the theme
list, and Millennium's current theme, color scheme, accent and tweaks are
copied over on first start (again any time with Settings > Appearance > Use
Millennium's current look). Tweaks Rusted applies: font, rounded corners,
hand cursor, window button style and layout, game page header and layout,
sign-in QR code, page addresses. Millennium themes that only restyle Steam's
web pages can't carry over to a native interface.

**Your own**: a theme is a CSS file that sets libadwaita's CSS variables. Copy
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
  Valve's Proton builds and umu-launcher, and Settings > Steam Play downloads
  the latest GE-Proton (checked against its published SHA-512). For each Windows game it reads the
  latest [ProtonDB](https://www.protondb.com) reports and uses the Proton
  version most players had it working with, offering to download it when it's
  missing (turn this off in Settings > Steam Play, or force a tool in the
  game's Properties). ProtonDB sees which games you look up. With umu
  installed, games run in the Steam Linux Runtime. Steam features inside
  Windows games (your account, achievements, cloud saves) come from
  SteamInRust's Windows `steamclient64.dll`, built with
  `scripts/steamclient-win.sh`.
  Each game has one Proton prefix for every Proton version, so switching keeps
  local saves. Games with anti-cheat (EAC, BattlEye, VAC) or Steam's DRM are
  handed to the official Steam client. Launch options use Steam's syntax:
  `VAR=1 gamemoderun mangohud %command% -args`.
- **Interface** (`app/`): GTK4 + libadwaita, with themes (Adwaita by default).

## Building

Needs Rust 1.85+, GTK 4.14+ and libadwaita 1.6+ development files.

```sh
# Fedora
sudo dnf install gtk4-devel libadwaita-devel openssl-devel
# For Steam features in Windows games (then run scripts/steamclient-win.sh)
sudo dnf install mingw64-gcc mingw32-gcc \
  rust-std-static-x86_64-pc-windows-gnu rust-std-static-i686-pc-windows-gnu

cargo build --release
# voice chat (optional) needs CMake, so leave it out of test runs
cargo test --workspace --exclude voice
```

### Windows

Early, and tried in Wine only so far. Get the zip from the
[releases](https://github.com/scenegore/rusted/releases), unpack all of it and
start `rusted.exe`. It isn't signed, so Windows may warn about it.

To build it on Windows, in [MSYS2](https://www.msys2.org)'s UCRT64 terminal:

```sh
pacman -S zip mingw-w64-ucrt-x86_64-{rust,gcc,pkgconf,gtk4,libadwaita,adwaita-icon-theme}
cargo build --release -p rusted --target x86_64-pc-windows-gnu
```

`scripts/windows-package.sh /ucrt64` then puts it in a zip with GTK and the
Steam DLLs, which `scripts/steamclient-win.sh --release` makes on Linux.

### Flatpak

Builds Rusted with its Windows Steam DLLs and installs it for your user, with
an app menu entry. It needs the MinGW packages above, and flatpak-builder or
`org.flatpak.Builder` from Flathub:

```sh
scripts/flatpak.sh            # run it again to update
scripts/flatpak.sh --bundle   # also writes target/rusted.flatpak to share
```

The sandbox sees Rusted's settings (`~/.config/rusted`, shared with a
non-Flatpak Rusted; don't run both at once), `~/.local/share/Steam`, the
keyring and Millennium's settings, not the rest of your home folder. For a
Steam library elsewhere, allow its folder:

```sh
flatpak override --user --filesystem=/path/to/library io.github.scenegore.Rusted
```

Don't keep the official Steam client open on the same account while you play in
Rusted: Steam signs one of the two out. Rusted asks you to close it first. It
isn't needed for Rusted, except for games that only run through it.

Game shortcuts Steam made start in Steam. To make them start in Rusted (and
`--undo` to go back):

```sh
scripts/shortcuts.sh          # again after Steam adds new ones
```

They run `rusted --play <app id>`, which shows the game's page and starts it
once you're signed in, in the Rusted that's open if there is one.

Native Linux games that save elsewhere in your home folder keep separate saves
in the Flatpak (`~/.var/app/io.github.scenegore.Rusted`). Games that need the
official Steam client open through `steam://` links, which is untested so far.

Saved sign-ins are kept in your desktop's keyring (Secret Service), never in
plain files.

## License

MIT, see [LICENSE](LICENSE). Includes SteamInRust's MIT-licensed code.
