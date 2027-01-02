#!/usr/bin/env bash
# Builds AI Arsenal and installs it for the current user. No sudo needed.
#   scripts/install-linux.sh              build, install and start
#   scripts/install-linux.sh --no-build   install the last release build
#   scripts/install-linux.sh --uninstall  remove the app (keeps your data)
#   scripts/install-linux.sh --purge      remove the app, cache, and Claude bridge
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
cache="${XDG_CACHE_HOME:-$HOME/.cache}"
bin="$HOME/.local/bin/ai-arsenal"
desktop="$data/applications/ai-arsenal.desktop"
icons="$data/icons/hicolor"
autostart="${XDG_CONFIG_HOME:-$HOME/.config}/autostart/AI Arsenal.desktop"
claude_bridge="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/statusline-plugins/ai_arsenal_bridge.py"
claude_telemetry="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/ai-arsenal-claude-telemetry.json"

# Match only processes executing the installed AI Arsenal binary (never unrelated binaries).
find_app_pids() {
  local uid
  uid="$(id -u)"
  local pid exe
  for pid in $(pgrep -u "$uid" -x ai-arsenal 2>/dev/null || true); do
    exe="$(readlink -f "/proc/$pid/exe" 2>/dev/null || true)"
    case "$exe" in
      "$bin"|"$bin (deleted)"|"$repo/src-tauri/target/"*"/ai-arsenal"*)
        printf '%s\n' "$pid"
        ;;
    esac
  done
}

stop_app() {
  local pids
  pids="$(find_app_pids)"
  [ -n "$pids" ] || return 0
  # shellcheck disable=SC2086
  kill $pids 2>/dev/null || true
  for _ in {1..30}; do
    [ -z "$(find_app_pids)" ] && return 0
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
  --uninstall|--purge)
    stop_app
    rm -f "$bin" "$desktop" "$autostart" \
      "$icons"/{32x32,128x128,256x256,256x256@2}/apps/ai-arsenal.png
    refresh_menus
    if [ "${1:-}" = "--purge" ]; then
      rm -rf "$cache/ai-arsenal"
      rm -f "$claude_bridge" "$claude_telemetry"
      echo "Removed AI Arsenal, its cache, and Claude bridge. Saved Vault/settings remain in $data/com.aiarsenal.monitor; remove any stored API keys from your desktop keyring if desired."
    else
      echo "Removed AI Arsenal. Your data is still in $data/com.aiarsenal.monitor (use --purge to also clear cache & bridge)."
    fi
    exit 0
    ;;
  --no-build) ;;
  "")
    cd "$repo"
    [ -d node_modules ] || npm ci
    npx tauri build --no-bundle
    ;;
  *)
    echo "Usage: $0 [--no-build | --uninstall | --purge]" >&2
    exit 2
    ;;
esac

built="$repo/src-tauri/target/release/ai-arsenal"
[ -x "$built" ] || { echo "No release build found. Run without --no-build." >&2; exit 1; }

stop_app
install -Dm755 "$built" "$bin"
install -Dm644 "$repo/src-tauri/icons/32x32.png" "$icons/32x32/apps/ai-arsenal.png"
install -Dm644 "$repo/src-tauri/icons/128x128.png" "$icons/128x128/apps/ai-arsenal.png"
install -Dm644 "$repo/src-tauri/icons/128x128@2x.png" "$icons/256x256/apps/ai-arsenal.png"
rm -f "$icons/256x256@2/apps/ai-arsenal.png"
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
