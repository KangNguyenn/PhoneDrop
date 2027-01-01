#!/usr/bin/env bash
# PhoneDrop: install / update / uninstall (systemd user service).
#   ./install.sh              install or update
#   ./install.sh --uninstall  remove
#   curl -fsSL <raw-url>/install.sh | bash [-s -- --uninstall]
# Env: PHONEDROP_REPO_URL (default https://github.com/KangNguyenn/phonedrop.git), PHONEDROP_REF (branch/tag)
set -euo pipefail

BIN="$HOME/.local/bin/phonedrop"
UNIT_DIR="$HOME/.config/systemd/user"
UNIT="$UNIT_DIR/phonedrop.service"
REPO_URL="${PHONEDROP_REPO_URL:-https://github.com/KangNguyenn/phonedrop.git}"
REF="${PHONEDROP_REF:-}"

have_systemd_user() {
  command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1
}

uninstall() {
  if have_systemd_user; then
    systemctl --user disable --now phonedrop.service 2>/dev/null || true
  fi
  rm -f "$UNIT" "$BIN"
  if have_systemd_user; then
    systemctl --user daemon-reload || true
  fi
  echo "PhoneDrop uninstalled. (Config in ~/.config/phonedrop was kept.)"
}

case "${1:-}" in
  --uninstall) uninstall; exit 0 ;;
  "") ;;
  -h|--help) sed -n '2,6p' "$0" 2>/dev/null || true; exit 0 ;;
  *) echo "Unknown option: $1" >&2; exit 1 ;;
esac

# --- dependency checks (never runs sudo) ---
missing=()
command -v cargo >/dev/null 2>&1 || missing+=("cargo (install Rust: https://rustup.rs)")
command -v pkg-config >/dev/null 2>&1 || missing+=("pkg-config")
if command -v pkg-config >/dev/null 2>&1; then
  pkg-config --exists gtk4 || missing+=("gtk4 (dev files)")
  pkg-config --exists gtk4-layer-shell-0 || pkg-config --exists gtk4-layer-shell || missing+=("gtk4-layer-shell (dev files)")
fi

# --- locate source ---
SCRIPT_DIR=""
if [ -n "${BASH_SOURCE[0]:-}" ] && [ -f "${BASH_SOURCE[0]}" ]; then
  SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
fi

SRC_DIR=""
if [ -n "$SCRIPT_DIR" ] && [ -f "$SCRIPT_DIR/Cargo.toml" ] && [ -d "$SCRIPT_DIR/src" ]; then
  SRC_DIR="$SCRIPT_DIR"
elif [ -f "$PWD/Cargo.toml" ] && [ -d "$PWD/src" ]; then
  SRC_DIR="$PWD"
else
  command -v git >/dev/null 2>&1 || missing+=("git")
fi

if [ ${#missing[@]} -gt 0 ]; then
  echo "Missing required dependencies:" >&2
  printf '  - %s\n' "${missing[@]}" >&2
  echo "Install them with your package manager, then re-run. (Arch: gtk4 gtk4-layer-shell kdeconnect git rust | Debian/Ubuntu: libgtk-4-dev libgtk4-layer-shell-dev kdeconnect git cargo pkg-config)" >&2
  exit 1
fi

if [ -z "$SRC_DIR" ]; then
  TMP_DIR="$(mktemp -d -t phonedrop-install.XXXXXX)"
  trap 'rm -rf "$TMP_DIR"' EXIT
  echo "==> Cloning $REPO_URL ${REF:+($REF)}"
  if [ -n "$REF" ]; then
    git clone --depth 1 --branch "$REF" "$REPO_URL" "$TMP_DIR/src"
  else
    git clone --depth 1 "$REPO_URL" "$TMP_DIR/src"
  fi
  SRC_DIR="$TMP_DIR/src"
fi

echo "==> Building (cargo build --release)"
(cd "$SRC_DIR" && cargo build --release)

echo "==> Installing binary to $BIN"
mkdir -p "$(dirname "$BIN")" "$UNIT_DIR"
# Remove first so a running binary can be replaced safely.
rm -f "$BIN"
install -m 755 "$SRC_DIR/target/release/phonedrop" "$BIN"

if [ -f "$SRC_DIR/contrib/phonedrop.service" ]; then
  install -m 644 "$SRC_DIR/contrib/phonedrop.service" "$UNIT"
else
  cat > "$UNIT" <<'UNIT_EOF'
[Unit]
Description=PhoneDrop - drag and drop files/links to your phone via KDE Connect
After=graphical-session.target kdeconnect.service
Wants=graphical-session.target

[Service]
ExecStart=%h/.local/bin/phonedrop
Restart=on-failure
RestartSec=2

[Install]
WantedBy=graphical-session.target
UNIT_EOF
fi

if have_systemd_user; then
  systemctl --user daemon-reload
  systemctl --user enable phonedrop.service
  systemctl --user restart phonedrop.service
  echo "==> PhoneDrop service enabled and (re)started."
else
  echo "systemd user session not available. Enable manually later with:" >&2
  echo "  systemctl --user daemon-reload && systemctl --user enable --now phonedrop.service" >&2
  echo "or run: $BIN" >&2
fi

cat <<MSG

Status: systemctl --user status phonedrop.service
Logs:   journalctl --user -u phonedrop.service -f
If the service cannot find your display, run inside your session:
  systemctl --user import-environment WAYLAND_DISPLAY XDG_CURRENT_DESKTOP
  systemctl --user restart phonedrop.service
Make sure ~/.local/bin is in your PATH to use the 'phonedrop' CLI.
MSG
