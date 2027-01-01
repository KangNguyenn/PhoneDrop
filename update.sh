#!/usr/bin/env bash
# PhoneDrop: clone (or update an existing clone), build the latest release, install, and clean up.
#   ./update.sh
#   ./update.sh --dir ~/src/PhoneDrop
#   ./update.sh --ref main --allow-dirty
#   curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/update.sh | bash
#
# Env:
#   PHONEDROP_REPO_URL    Git URL (default: https://github.com/KangNguyenn/PhoneDrop.git)
#   PHONEDROP_REF         Branch or tag to build (default: repo default branch / current branch)
#   PHONEDROP_DIR         Existing or target clone directory (default: auto-detect or temp dir)
#   PHONEDROP_ALLOW_DIRTY Set to 1 to build an existing dirty checkout without pulling
#   PHONEDROP_KEEP_BUILD  Set to 1 to skip `cargo clean` on an existing/kept directory
set -euo pipefail

BIN="$HOME/.local/bin/phonedrop"
UNIT_DIR="$HOME/.config/systemd/user"
UNIT="$UNIT_DIR/phonedrop.service"
REPO_URL="${PHONEDROP_REPO_URL:-https://github.com/KangNguyenn/PhoneDrop.git}"
REF="${PHONEDROP_REF:-}"
TARGET_DIR="${PHONEDROP_DIR:-}"
ALLOW_DIRTY="${PHONEDROP_ALLOW_DIRTY:-0}"
KEEP_BUILD="${PHONEDROP_KEEP_BUILD:-0}"

usage() {
  cat <<'USAGE_EOF'
PhoneDrop: clone (or update an existing clone), build latest from source, install, and clean up.

Usage:
  ./update.sh [OPTIONS]

Options:
  --dir <path>      Use or clone into <path> instead of a temporary directory
  --ref <branch|tag> Checkout and build a specific branch or tag
  --allow-dirty     If existing clone has uncommitted changes, build as-is without pulling
  --keep-build      Keep cargo target/ artifacts instead of running `cargo clean`
  -h, --help        Show this help message
USAGE_EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --dir)
      [ $# -ge 2 ] || { echo "Missing value for --dir" >&2; exit 1; }
      TARGET_DIR="$2"
      shift
      ;;
    --ref)
      [ $# -ge 2 ] || { echo "Missing value for --ref" >&2; exit 1; }
      REF="$2"
      shift
      ;;
    --allow-dirty) ALLOW_DIRTY=1 ;;
    --keep-build) KEEP_BUILD=1 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $1" >&2; usage >&2; exit 1 ;;
  esac
  shift
done

have_systemd_user() {
  command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1
}

check_build_tools() {
  local missing=()
  command -v git >/dev/null 2>&1 || missing+=("git")
  command -v cargo >/dev/null 2>&1 || missing+=("cargo (https://rustup.rs)")
  command -v pkg-config >/dev/null 2>&1 || missing+=("pkg-config")
  if command -v pkg-config >/dev/null 2>&1; then
    pkg-config --exists gtk4 || missing+=("gtk4 (dev files)")
    pkg-config --exists gtk4-layer-shell-0 || pkg-config --exists gtk4-layer-shell || missing+=("gtk4-layer-shell (dev files)")
  fi
  if [ ${#missing[@]} -gt 0 ]; then
    echo "Missing required build dependencies:" >&2
    printf '  - %s\n' "${missing[@]}" >&2
    exit 1
  fi
}

is_phonedrop_repo() {
  local dir="$1"
  [ -d "$dir/.git" ] && [ -f "$dir/Cargo.toml" ] && [ -d "$dir/src" ]
}

SCRIPT_DIR=""
if [ -n "${BASH_SOURCE[0]:-}" ] && [ -f "${BASH_SOURCE[0]}" ]; then
  SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
fi

TMP_DIR=""
SRC_DIR=""
CLEAN_MODE="none" # "rm_tmp" or "cargo_clean"
NEED_UPDATE=0

cleanup() {
  local exit_code=$?
  if [ "$CLEAN_MODE" = "rm_tmp" ] && [ -n "$TMP_DIR" ] && [ -d "$TMP_DIR" ]; then
    echo "==> Cleaning up temporary directory $TMP_DIR"
    rm -rf "$TMP_DIR"
  elif [ "$CLEAN_MODE" = "cargo_clean" ] && [ "$KEEP_BUILD" != "1" ] && [ -n "$SRC_DIR" ] && [ -f "$SRC_DIR/Cargo.toml" ]; then
    echo "==> Cleaning build artifacts in $SRC_DIR"
    (cd "$SRC_DIR" && cargo clean) || true
  fi
  exit "$exit_code"
}
trap cleanup EXIT

check_build_tools

if [ -n "$TARGET_DIR" ]; then
  if [ -d "$TARGET_DIR" ]; then
    if ! is_phonedrop_repo "$TARGET_DIR"; then
      echo "Directory '$TARGET_DIR' exists but is not a PhoneDrop git repository." >&2
      exit 1
    fi
    SRC_DIR="$(cd "$TARGET_DIR" && pwd)"
    CLEAN_MODE="cargo_clean"
    NEED_UPDATE=1
  else
    mkdir -p "$(dirname "$TARGET_DIR")"
    echo "==> Cloning $REPO_URL into $TARGET_DIR"
    if [ -n "$REF" ]; then
      git clone --depth 1 --branch "$REF" "$REPO_URL" "$TARGET_DIR"
    else
      git clone --depth 1 "$REPO_URL" "$TARGET_DIR"
    fi
    SRC_DIR="$(cd "$TARGET_DIR" && pwd)"
    CLEAN_MODE="cargo_clean"
  fi
elif [ -n "$SCRIPT_DIR" ] && is_phonedrop_repo "$SCRIPT_DIR"; then
  SRC_DIR="$SCRIPT_DIR"
  CLEAN_MODE="cargo_clean"
  NEED_UPDATE=1
elif is_phonedrop_repo "$PWD"; then
  SRC_DIR="$PWD"
  CLEAN_MODE="cargo_clean"
  NEED_UPDATE=1
else
  TMP_DIR="$(mktemp -d -t phonedrop-update.XXXXXX)"
  CLEAN_MODE="rm_tmp"
  echo "==> Cloning $REPO_URL into temporary directory"
  if [ -n "$REF" ]; then
    git clone --depth 1 --branch "$REF" "$REPO_URL" "$TMP_DIR/src"
  else
    git clone --depth 1 "$REPO_URL" "$TMP_DIR/src"
  fi
  SRC_DIR="$TMP_DIR/src"
fi

if [ "$NEED_UPDATE" = "1" ]; then
  echo "==> Found existing repository at $SRC_DIR"
  if [ -n "$(git -C "$SRC_DIR" status --porcelain)" ]; then
    if [ "$ALLOW_DIRTY" = "1" ]; then
      echo "Warning: working tree has uncommitted changes; skipping git pull (--allow-dirty)." >&2
    else
      echo "Working tree at '$SRC_DIR' has uncommitted changes. Commit/stash them or pass --allow-dirty." >&2
      exit 1
    fi
  else
    echo "==> Updating repository to latest"
    if [ -n "$REF" ]; then
      git -C "$SRC_DIR" fetch --tags origin "$REF"
      git -C "$SRC_DIR" checkout "$REF"
      git -C "$SRC_DIR" pull --ff-only origin "$REF" || true
    else
      git -C "$SRC_DIR" fetch --tags origin
      current_branch="$(git -C "$SRC_DIR" symbolic-ref --short HEAD 2>/dev/null || true)"
      if [ -n "$current_branch" ]; then
        git -C "$SRC_DIR" pull --ff-only origin "$current_branch"
      else
        echo "Warning: detached HEAD and no --ref specified; building current commit." >&2
      fi
    fi
  fi
fi

echo "==> Building latest release (cargo build --release)"
(cd "$SRC_DIR" && cargo build --release)

BINARY_SRC="$SRC_DIR/target/release/phonedrop"
if [ ! -f "$BINARY_SRC" ]; then
  echo "Build succeeded but binary not found at $BINARY_SRC" >&2
  exit 1
fi

echo "==> Installing binary to $BIN"
mkdir -p "$(dirname "$BIN")" "$UNIT_DIR"
rm -f "$BIN"
install -m 755 "$BINARY_SRC" "$BIN"

if [ -f "$SRC_DIR/contrib/phonedrop.service" ]; then
  install -m 644 "$SRC_DIR/contrib/phonedrop.service" "$UNIT"
fi

if have_systemd_user; then
  systemctl --user daemon-reload
  systemctl --user enable phonedrop.service
  systemctl --user restart phonedrop.service
  echo "==> PhoneDrop service enabled and (re)started."
else
  echo "systemd user session not available. Restart manually or run: $BIN" >&2
fi

echo "==> Done! Installed $("$BIN" --version 2>/dev/null || echo phonedrop)"
