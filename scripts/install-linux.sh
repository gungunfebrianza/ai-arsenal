#!/usr/bin/env bash
# Builds AI Arsenal and installs it for the current user. No sudo needed.
#   scripts/install-linux.sh              build, install and start
#   scripts/install-linux.sh --no-build   install the last release build
#   scripts/install-linux.sh --uninstall  remove the app but keep your data
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$HOME/.local/bin/ai-arsenal"
desktop="$data/applications/ai-arsenal.desktop"
icons="$data/icons/hicolor"
autostart="${XDG_CONFIG_HOME:-$HOME/.config}/autostart/AI Arsenal.desktop"

stop_app() {
  pkill -u "$(id -u)" -x ai-arsenal || return 0
  for _ in {1..30}; do
    pgrep -u "$(id -u)" -x ai-arsenal >/dev/null || return 0
    sleep 0.1
  done
  echo "AI Arsenal is still running. Quit it from its tray menu, then try again." >&2
  exit 1
}

refresh_menus() {
  update-desktop-database "$data/applications" 2>/dev/null || true
  gtk-update-icon-cache -q -t "$icons" 2>/dev/null || true
}

case "${1:-}" in
  --uninstall)
    stop_app
    rm -f "$bin" "$desktop" "$autostart" "$icons"/{32x32,128x128,256x256@2}/apps/ai-arsenal.png
    refresh_menus
    echo "Removed AI Arsenal. Your data is still in $data/com.aiarsenal.monitor"
    exit 0
    ;;
  --no-build) ;;
  "")
    cd "$repo"
    [ -d node_modules ] || npm ci
    npx tauri build --no-bundle
    ;;
  *)
    echo "Usage: $0 [--no-build | --uninstall]" >&2
    exit 2
    ;;
esac

built="$repo/src-tauri/target/release/ai-arsenal"
[ -x "$built" ] || { echo "No release build found. Run without --no-build." >&2; exit 1; }

stop_app
install -Dm755 "$built" "$bin"
install -Dm644 "$repo/src-tauri/icons/32x32.png" "$icons/32x32/apps/ai-arsenal.png"
install -Dm644 "$repo/src-tauri/icons/128x128.png" "$icons/128x128/apps/ai-arsenal.png"
install -Dm644 "$repo/src-tauri/icons/128x128@2x.png" "$icons/256x256@2/apps/ai-arsenal.png"
mkdir -p "$(dirname "$desktop")"
cat >"$desktop" <<EOF
[Desktop Entry]
Type=Application
Name=AI Arsenal
Comment=System tray monitor for Antigravity, Codex, Claude Code and AI credits
Exec="$bin"
Icon=ai-arsenal
StartupWMClass=ai-arsenal
Terminal=false
Categories=Utility;
EOF
refresh_menus

if [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]; then
  setsid "$bin" >/dev/null 2>&1 </dev/null &
  echo "Installed and started AI Arsenal. Press Ctrl+Shift+A or use its icon in the top bar."
else
  echo "Installed AI Arsenal. Start it from your app menu."
fi
