#!/usr/bin/env bash
# Builds Rusted as a Flatpak and installs it for this user. Needs what
# scripts/steamclient-win.sh needs, and flatpak-builder: either the package or
#   flatpak install --user flathub org.flatpak.Builder
#
# Usage: scripts/flatpak.sh [--bundle]   (--bundle: also write target/rusted.flatpak)
set -euo pipefail
cd "$(dirname "$0")/.."
id=io.github.scenegore.Rusted
work=target/flatpak

if command -v flatpak-builder >/dev/null; then
  builder=(flatpak-builder)
else
  builder=(flatpak run org.flatpak.Builder)
fi

scripts/steamclient-win.sh --release
"${builder[@]}" --user --install --force-clean --install-deps-from=flathub \
  --state-dir="$work/state" --repo="$work/repo" "$work/build" "flatpak/$id.yml"

if [[ "${1:-}" == "--bundle" ]]; then
  flatpak build-bundle "$work/repo" target/rusted.flatpak "$id" \
    --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo
  echo "Wrote target/rusted.flatpak"
fi
echo "Installed. Start Rusted from your app menu, or: flatpak run $id"
