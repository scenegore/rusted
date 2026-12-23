#!/usr/bin/env bash
# Builds Rusted's Windows steamclient DLLs (from SteamInRust) for games that
# run with Proton: they give Windows games your account, achievements, stats
# and cloud saves without the official Steam client.
#
# Needs the MinGW cross compilers and Rust's Windows standard libraries.
# Fedora:
#   sudo dnf install mingw64-gcc mingw32-gcc \
#     rust-std-static-x86_64-pc-windows-gnu rust-std-static-i686-pc-windows-gnu
# With rustup instead: rustup target add x86_64-pc-windows-gnu i686-pc-windows-gnu
#
# Usage: scripts/steamclient-win.sh [--release]
set -euo pipefail
cd "$(dirname "$0")/.."

profile=debug
flags=()
if [[ "${1:-}" == "--release" ]]; then
  profile=release
  flags+=(--release)
fi

build() { # target, linker
  if ! command -v "$2" >/dev/null; then
    echo "missing $2: install the MinGW cross compiler (see the top of this script)" >&2
    return 1
  fi
  local var="CARGO_TARGET_$(echo "$1" | tr 'a-z-' 'A-Z_')_LINKER"
  env "$var=$2" cargo build -p steamclient --target "$1" "${flags[@]}"
}

build x86_64-pc-windows-gnu x86_64-w64-mingw32-gcc
# 32-bit games are rarer: carry on without that DLL when its compiler is missing.
have32=1
build i686-pc-windows-gnu i686-w64-mingw32-gcc || have32=0

# Next to every Rusted build, where the launcher looks (<exe dir>/windows/).
for out in target/debug target/release; do
  mkdir -p "$out/windows"
  cp "target/x86_64-pc-windows-gnu/$profile/steamclient.dll" "$out/windows/steamclient64.dll"
  if [[ $have32 == 1 ]]; then
    cp "target/i686-pc-windows-gnu/$profile/steamclient.dll" "$out/windows/steamclient32.dll"
  fi
done
echo "Built: target/{debug,release}/windows/steamclient64.dll$([[ $have32 == 1 ]] && echo ' and steamclient32.dll')"
