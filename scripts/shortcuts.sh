#!/usr/bin/env bash
# Makes the game shortcuts Steam put in your app menu and on your desktop
# start in Rusted (its Flatpak) instead. Run it again after Steam adds new ones.
#
# Usage: scripts/shortcuts.sh [--undo]   (--undo: back to Steam)
set -euo pipefail
id=io.github.scenegore.Rusted
prefix="Rusted - "

undo=
case "${1:-}" in
  "") flatpak info "$id" >/dev/null 2>&1 || { echo "Install the Flatpak first: scripts/flatpak.sh" >&2; exit 1; } ;;
  --undo) undo=1 ;;
  *) echo "Usage: $0 [--undo]" >&2; exit 2 ;;
esac

dirs=("${XDG_DATA_HOME:-$HOME/.local/share}/applications")
desktop=$(xdg-user-dir DESKTOP 2>/dev/null || echo "$HOME/Desktop")
# Without a desktop folder this is the home folder itself.
[[ "$desktop" != "$HOME" ]] && dirs+=("$desktop")

shopt -s nullglob
n=0
for dir in "${dirs[@]}"; do
  for f in "$dir"/*.desktop; do
    name=$(basename "$f")
    # In the app menu it also gets a new file name: GNOME can go on running the
    # command it remembers for a name it knows, until the next sign-in.
    new=$name
    if [[ -n "$undo" ]]; then
      grep -qE "^Exec=flatpak run $id --play [0-9]+$" "$f" || continue
      sed -i -E "s|^Exec=flatpak run $id --play ([0-9]+)$|Exec=steam steam://rungameid/\1|; s|^Comment=Play this game with Rusted$|Comment=Play this game on Steam|" "$f"
      new=${name#"$prefix"}
    else
      # Up to 10 digits: longer ids are programs added to Steam by hand, which
      # only Steam knows.
      if grep -qE '^Exec=(/usr/bin/)?steam steam://rungameid/[0-9]{1,10}$' "$f"; then
        sed -i -E "s|^Exec=(/usr/bin/)?steam steam://rungameid/([0-9]{1,10})$|Exec=flatpak run $id --play \2|; s|^Comment=Play this game on Steam$|Comment=Play this game with Rusted|" "$f"
      elif ! grep -qE "^Exec=flatpak run $id --play [0-9]+$" "$f" || [[ "$dir" != "${dirs[0]}" || "$name" == "$prefix"* ]]; then
        continue
      fi
      [[ "$dir" == "${dirs[0]}" ]] && new=$prefix${name#"$prefix"}
    fi
    [[ "$new" == "$name" ]] || mv -f -- "$f" "$dir/$new"
    echo "Changed: ${name%.desktop}"
    n=$((n + 1))
  done
done
echo "$n shortcut(s) changed"
