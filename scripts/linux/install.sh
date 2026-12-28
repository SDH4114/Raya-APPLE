#!/bin/sh
# Puts Raya into your home folder. No administrator needed.
set -eu
cd "$(dirname "$0")"
bin="$HOME/.local/bin" share="${XDG_DATA_HOME:-$HOME/.local/share}"
missing=""
for library in libwebkit2gtk-4.1.so.0 libgtk-3.so.0 libasound.so.2; do
    /sbin/ldconfig -p | grep -q "$library" || missing="$missing $library"
done
if [ -n "$missing" ]; then
    echo "Raya needs these libraries first:$missing"
    echo "Ubuntu, Debian: libwebkit2gtk-4.1-0 libasound2"
    echo "Fedora: webkit2gtk4.1 alsa-lib"
    echo "Arch: webkit2gtk-4.1 alsa-lib"
    exit 1
fi
mkdir -p "$bin" "$share/applications" "$share/icons/hicolor/256x256/apps"
install -m 755 raya "$bin/raya"
install -m 644 raya.png "$share/icons/hicolor/256x256/apps/raya.png"
# The menu doesn't always look into ~/.local/bin.
sed "s|^Exec=raya|Exec=\"$bin/raya\"|" raya.desktop > "$share/applications/raya.desktop"
echo "Raya is installed. Find her in the menu, or start $bin/raya"
