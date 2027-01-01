#!/usr/bin/env bash
# PhoneDrop installer: builds from source (or uses a prebuilt binary) and installs per-user.
# Usage: ./install.sh [--autostart] [--prefix DIR] [--binary PATH]
set -euo pipefail

PREFIX="${HOME}/.local"
AUTOSTART=0
BINARY=""

while [ $# -gt 0 ]; do
  case "$1" in
    --autostart) AUTOSTART=1 ;;
    --prefix) PREFIX="$2"; shift ;;
    --binary) BINARY="$2"; shift ;;
    -h|--help) sed -n '2,3p' "$0"; exit 0 ;;
    *) echo "Unknown option: $1" >&2; exit 1 ;;
  esac
  shift
done

cd "$(dirname "$0")"
BIN_DIR="$PREFIX/bin"
APP_DIR="$PREFIX/share/applications"
AUTOSTART_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/autostart"

if [ -z "$BINARY" ]; then
  if [ -x ./phonedrop ]; then
    BINARY=./phonedrop            # prebuilt release tarball
  else
    command -v cargo >/dev/null || { echo "cargo not found. Install Rust: https://rustup.rs" >&2; exit 1; }
    echo "==> Building release binary..."
    cargo build --release
    BINARY=target/release/phonedrop
  fi
fi

echo "==> Installing to $BIN_DIR"
install -Dm755 "$BINARY" "$BIN_DIR/phonedrop"

DESKTOP="[Desktop Entry]
Type=Application
Name=PhoneDrop
Comment=Drag and drop files and links to your phone via KDE Connect
Exec=$BIN_DIR/phonedrop daemon
Icon=phone
Terminal=false
Categories=Utility;Network;"

mkdir -p "$APP_DIR"
printf '%s\n' "$DESKTOP" > "$APP_DIR/phonedrop.desktop"

if [ "$AUTOSTART" = 1 ]; then
  mkdir -p "$AUTOSTART_DIR"
  printf '%s\n' "$DESKTOP" > "$AUTOSTART_DIR/phonedrop.desktop"
  echo "==> Autostart enabled"
fi

echo "Done. Make sure $BIN_DIR is in your PATH, then run: phonedrop"
