#!/bin/sh
# Installs Sorbi for you alone, in ~/.local (no root needed).
#   ./install.sh               install, or update
#   ./install.sh --uninstall   remove it (your data stays in ~/.local/share/sorbi)
set -eu
cd "$(dirname "$0")"
bin="$HOME/.local/bin"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps"
if [ "${1:-}" = "--uninstall" ]; then
    rm -f "$bin/sorbi" "$apps/sorbi.desktop" "$icons/sorbi.svg"
    echo "Sorbi is uninstalled."
    exit 0
fi
install -Dm755 sorbi "$bin/sorbi"
install -Dm644 sorbi.svg "$icons/sorbi.svg"
mkdir -p "$apps"
# the launcher points at the program itself: ~/.local/bin is not always on the desktop's PATH
sed "s|^Exec=.*|Exec=$bin/sorbi|" sorbi.desktop >"$apps/sorbi.desktop"
chmod 644 "$apps/sorbi.desktop"
echo "Sorbi is installed: look for it in your applications menu."
