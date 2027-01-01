#!/usr/bin/env bash
# PhoneDrop uninstaller.
# Usage: ./uninstall.sh [--purge] [--prefix DIR]   (--purge also removes user config)
set -euo pipefail

PREFIX="${HOME}/.local"
PURGE=0
while [ $# -gt 0 ]; do
  case "$1" in
    --purge) PURGE=1 ;;
    --prefix) PREFIX="$2"; shift ;;
    -h|--help) sed -n '2,3p' "$0"; exit 0 ;;
    *) echo "Unknown option: $1" >&2; exit 1 ;;
  esac
  shift
done

CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"

if [ -x "$PREFIX/bin/phonedrop" ]; then
  "$PREFIX/bin/phonedrop" quit >/dev/null 2>&1 || true
fi

rm -fv "$PREFIX/bin/phonedrop" \
       "$PREFIX/share/applications/phonedrop.desktop" \
       "$CONFIG_HOME/autostart/phonedrop.desktop"

if [ "$PURGE" = 1 ]; then
  rm -rfv "$CONFIG_HOME/phonedrop"
fi
echo "PhoneDrop uninstalled."
