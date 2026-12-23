#!/bin/sh
# Settings stay in ~/.config/rusted, as without Flatpak: Proton prefixes and
# local saves are in there.
export XDG_CONFIG_HOME="$HOME/.config"
exec /app/lib/rusted/rusted "$@"
