#!/usr/bin/env bash
# Puts rusted.exe with what it needs to run (GTK's DLLs, icons, settings
# schemas, the Steam DLLs, licenses) into one folder, and zips it.
#
# Usage: scripts/windows-package.sh <GTK prefix> [profile]
#   GTK prefix: MSYS2's UCRT64 folder with gtk4, libadwaita and
#   adwaita-icon-theme (/ucrt64 there). Build first:
#     scripts/steamclient-win.sh --release
#     cargo build --release -p rusted --target x86_64-pc-windows-gnu
# Writes target/rusted-windows-x86_64.zip.
set -euo pipefail
cd "$(dirname "$0")/.."
prefix=${1:?"usage: $0 <GTK prefix> [profile]"}
profile=${2:-release}
name=rusted-windows-x86_64
out=target/windows-package/$name

objdump=objdump
if command -v x86_64-w64-mingw32-objdump >/dev/null; then
  objdump=x86_64-w64-mingw32-objdump
fi

rm -rf "$out"
mkdir -p "$out/steam" "$out/share/glib-2.0/schemas" "$out/share/icons" "$out/licenses"
cp "target/x86_64-pc-windows-gnu/$profile/rusted.exe" "$out/"

# For the games. Not beside the exe: this folder goes on their PATH, and
# they shouldn't find GTK's DLLs there.
cp "target/x86_64-pc-windows-gnu/release/steamclient.dll" "$out/steam/steamclient64.dll"
cp "target/i686-pc-windows-gnu/release/steamclient.dll" "$out/steam/steamclient32.dll"

# Every DLL the exe loads, and the ones those load. What isn't in the GTK
# prefix has to be a part of Windows: checked, so that none is forgotten.
system='^(api-ms-win-.*|advapi32|avrt|bcrypt|bcryptprimitives|cfgmgr32|combase|comctl32|comdlg32|crypt32|d2d1|d3d9|d3d11|d3d12|d3dcompiler_47|dcomp|dnsapi|dwmapi|dwrite|dxgi|gdi32|gdiplus|hid|imm32|iphlpapi|kernel32|mf|mfplat|mfreadwrite|msimg32|msvcrt|ncrypt|netapi32|normaliz|ntdll|ole32|oleaut32|opengl32|powrprof|propsys|psapi|rpcrt4|secur32|setupapi|shcore|shell32|shlwapi|synchronization|ucrtbase|user32|userenv|usp10|uxtheme|version|windowscodecs|winmm|winspool\.drv|ws2_32|wtsapi32)(\.dll)?$'
missing=0
todo=("$out/rusted.exe" "$out"/steam/*.dll)
while ((${#todo[@]})); do
  file=${todo[0]}
  todo=("${todo[@]:1}")
  while read -r dll; do
    if [[ -e "$out/$dll" ]]; then
      continue
    elif [[ -e "$prefix/bin/$dll" ]]; then
      cp "$prefix/bin/$dll" "$out/"
      todo+=("$out/$dll")
    elif ! grep -qiE "$system" <<<"$dll"; then
      echo "$(basename "$file") needs $dll, which isn't in $prefix/bin" >&2
      missing=1
    fi
  done < <("$objdump" -p "$file" | tr -d '\r' | sed -n 's/^\s*DLL Name: //p')
done
((missing == 0))

cp "$prefix"/share/glib-2.0/schemas/org.gtk.gtk4.*.xml "$out/share/glib-2.0/schemas/"
glib-compile-schemas "$out/share/glib-2.0/schemas"
cp -r "$prefix/share/icons/Adwaita" "$prefix/share/icons/hicolor" "$out/share/icons/"
mkdir -p "$out/share/icons/hicolor/scalable/apps"
cp data/io.github.scenegore.Rusted.svg "$out/share/icons/hicolor/scalable/apps/"
rm -f "$out"/share/icons/*/icon-theme.cache

cp LICENSE "$out/licenses/Rusted.txt"
cp vendor/LICENSE-SteamInRust "$out/licenses/SteamInRust.txt"
cp -r "$prefix/share/licenses" "$out/licenses/libraries"
cat > "$out/README.txt" <<'T'
Rusted for Windows (64-bit, Windows 10 or later): an unofficial Steam client.
Not affiliated with or endorsed by Valve.

Unpack the whole folder and start rusted.exe. It needs the files beside it.

This is an early test build and it isn't signed, so Windows may warn about it.
Source code and bug reports: https://github.com/scenegore/rusted

The DLLs beside rusted.exe are GTK, libadwaita and what they use, from MSYS2
(https://packages.msys2.org, source code there too). Their licenses are in
licenses\libraries. You may replace them with your own builds.
T

rm -f "target/$name.zip"
(cd target/windows-package && zip -qr "../$name.zip" "$name")
echo "Wrote target/$name.zip ($(du -h "target/$name.zip" | cut -f1), $(ls "$out"/*.dll | wc -l) DLLs)"
