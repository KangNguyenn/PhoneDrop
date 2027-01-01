#!/usr/bin/env bash
# PhoneDrop: install / update / uninstall (systemd user service).
#   ./install.sh                install or update prebuilt binary (no Rust required)
#   ./install.sh --from-source  build from source instead of downloading a release
#   ./install.sh --uninstall    remove PhoneDrop
#   curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/install.sh | bash [-s -- --uninstall|--from-source]
# Env:
#   PHONEDROP_REPO              GitHub repo (default: KangNguyenn/PhoneDrop)
#   PHONEDROP_VERSION           Release tag to install, e.g. v0.2.0 (default: latest)
#   PHONEDROP_REPO_URL          Git URL for --from-source (default: https://github.com/KangNguyenn/PhoneDrop.git)
#   PHONEDROP_REF               Branch/tag for --from-source
#   PHONEDROP_BUILD_FROM_SOURCE Set to 1 to force building from source
#   PHONEDROP_SKIP_LIB_CHECK    Set to 1 to skip ldconfig runtime library check
set -euo pipefail

BIN="$HOME/.local/bin/phonedrop"
UNIT_DIR="$HOME/.config/systemd/user"
UNIT="$UNIT_DIR/phonedrop.service"
REPO="${PHONEDROP_REPO:-KangNguyenn/PhoneDrop}"
VERSION="${PHONEDROP_VERSION:-}"
REPO_URL="${PHONEDROP_REPO_URL:-https://github.com/KangNguyenn/PhoneDrop.git}"
REF="${PHONEDROP_REF:-}"
FROM_SOURCE="${PHONEDROP_BUILD_FROM_SOURCE:-0}"
SKIP_LIB_CHECK="${PHONEDROP_SKIP_LIB_CHECK:-0}"
ASSET_NAME="phonedrop-linux-x86_64.tar.gz"

usage() {
  cat <<'USAGE_EOF'
PhoneDrop: install / update / uninstall (systemd user service).
  ./install.sh                install or update prebuilt binary (no Rust required)
  ./install.sh --from-source  build from source instead of downloading a release
  ./install.sh --uninstall    remove PhoneDrop
  curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/install.sh | bash [-s -- --uninstall|--from-source]

Env:
  PHONEDROP_REPO              GitHub repo (default: KangNguyenn/PhoneDrop)
  PHONEDROP_VERSION           Release tag to install, e.g. v0.2.0 (default: latest)
  PHONEDROP_REPO_URL          Git URL for --from-source (default: https://github.com/KangNguyenn/PhoneDrop.git)
  PHONEDROP_REF               Branch/tag for --from-source
  PHONEDROP_BUILD_FROM_SOURCE Set to 1 to force building from source
  PHONEDROP_SKIP_LIB_CHECK    Set to 1 to skip ldconfig runtime library check
USAGE_EOF
}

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

download_file() {
  local url="$1"
  local dest="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$url" -o "$dest"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$dest" "$url"
  else
    echo "Missing required tool: curl or wget" >&2
    exit 1
  fi
}

check_runtime_libs() {
  if [ "$SKIP_LIB_CHECK" = "1" ]; then
    return 0
  fi
  if ! command -v ldconfig >/dev/null 2>&1; then
    return 0
  fi
  local cache
  cache="$(ldconfig -p 2>/dev/null || true)"
  if [ -z "$cache" ]; then
    return 0
  fi
  local missing_libs=()
  case "$cache" in
    *libgtk-4.so.1*) ;;
    *) missing_libs+=("libgtk-4.so.1 (GTK 4)") ;;
  esac
  case "$cache" in
    *libgtk4-layer-shell.so.0*) ;;
    *) missing_libs+=("libgtk4-layer-shell.so.0 (gtk4-layer-shell)") ;;
  esac
  if [ ${#missing_libs[@]} -gt 0 ]; then
    echo "Missing required runtime libraries:" >&2
    printf '  - %s\n' "${missing_libs[@]}" >&2
    echo "Install them with your package manager, then re-run:" >&2
    echo "  Arch:          sudo pacman -S gtk4 gtk4-layer-shell kdeconnect" >&2
    echo "  Debian/Ubuntu: sudo apt install libgtk-4-1 libgtk4-layer-shell0 kdeconnect" >&2
    echo "(Or set PHONEDROP_SKIP_LIB_CHECK=1 to bypass this check.)" >&2
    exit 1
  fi
}

while [ $# -gt 0 ]; do
  case "$1" in
    --uninstall) uninstall; exit 0 ;;
    --from-source) FROM_SOURCE=1 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $1" >&2; usage >&2; exit 1 ;;
  esac
  shift
done

SCRIPT_DIR=""
if [ -n "${BASH_SOURCE[0]:-}" ] && [ -f "${BASH_SOURCE[0]}" ]; then
  SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
fi

TMP_DIR=""
cleanup() {
  if [ -n "$TMP_DIR" ] && [ -d "$TMP_DIR" ]; then
    rm -rf "$TMP_DIR"
  fi
}
trap cleanup EXIT

BINARY_SRC=""
UNIT_SRC=""

if [ "$FROM_SOURCE" = "1" ]; then
  missing=()
  command -v cargo >/dev/null 2>&1 || missing+=("cargo (install Rust: https://rustup.rs)")
  command -v pkg-config >/dev/null 2>&1 || missing+=("pkg-config")
  if command -v pkg-config >/dev/null 2>&1; then
    pkg-config --exists gtk4 || missing+=("gtk4 (dev files)")
    pkg-config --exists gtk4-layer-shell-0 || pkg-config --exists gtk4-layer-shell || missing+=("gtk4-layer-shell (dev files)")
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
    echo "Missing required build dependencies:" >&2
    printf '  - %s\n' "${missing[@]}" >&2
    echo "Install them with your package manager, then re-run:" >&2
    echo "  Arch:          sudo pacman -S gtk4 gtk4-layer-shell kdeconnect git rust" >&2
    echo "  Debian/Ubuntu: sudo apt install libgtk-4-dev libgtk4-layer-shell-dev kdeconnect git cargo pkg-config" >&2
    exit 1
  fi

  if [ -z "$SRC_DIR" ]; then
    TMP_DIR="$(mktemp -d -t phonedrop-install.XXXXXX)"
    echo "==> Cloning $REPO_URL ${REF:+($REF)}"
    if [ -n "$REF" ]; then
      git clone --depth 1 --branch "$REF" "$REPO_URL" "$TMP_DIR/src"
    else
      git clone --depth 1 "$REPO_URL" "$TMP_DIR/src"
    fi
    SRC_DIR="$TMP_DIR/src"
  fi

  echo "==> Building from source (cargo build --release)"
  (cd "$SRC_DIR" && cargo build --release)
  BINARY_SRC="$SRC_DIR/target/release/phonedrop"
  if [ -f "$SRC_DIR/contrib/phonedrop.service" ]; then
    UNIT_SRC="$SRC_DIR/contrib/phonedrop.service"
  fi
elif [ -n "$SCRIPT_DIR" ] && [ -x "$SCRIPT_DIR/phonedrop" ] && [ -f "$SCRIPT_DIR/phonedrop" ]; then
  echo "==> Using local prebuilt binary at $SCRIPT_DIR/phonedrop"
  check_runtime_libs
  BINARY_SRC="$SCRIPT_DIR/phonedrop"
  if [ -f "$SCRIPT_DIR/phonedrop.service" ]; then
    UNIT_SRC="$SCRIPT_DIR/phonedrop.service"
  elif [ -f "$SCRIPT_DIR/contrib/phonedrop.service" ]; then
    UNIT_SRC="$SCRIPT_DIR/contrib/phonedrop.service"
  fi
else
  OS="$(uname -s)"
  ARCH="$(uname -m)"
  if [ "$OS" != "Linux" ] || [ "$ARCH" != "x86_64" ]; then
    echo "No prebuilt binary available for ${OS}/${ARCH}." >&2
    echo "Re-run with --from-source to build locally (requires Rust/Cargo and dev packages)." >&2
    exit 1
  fi

  missing_tools=()
  if ! command -v curl >/dev/null 2>&1 && ! command -v wget >/dev/null 2>&1; then
    missing_tools+=("curl (or wget)")
  fi
  command -v tar >/dev/null 2>&1 || missing_tools+=("tar")
  if [ ${#missing_tools[@]} -gt 0 ]; then
    echo "Missing required tools:" >&2
    printf '  - %s\n' "${missing_tools[@]}" >&2
    exit 1
  fi

  check_runtime_libs

  if [ -n "$VERSION" ]; then
    BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
  else
    BASE_URL="https://github.com/${REPO}/releases/latest/download"
  fi

  TMP_DIR="$(mktemp -d -t phonedrop-install.XXXXXX)"
  echo "==> Downloading ${BASE_URL}/${ASSET_NAME}"
  download_file "${BASE_URL}/${ASSET_NAME}" "$TMP_DIR/${ASSET_NAME}"
  if download_file "${BASE_URL}/SHA256SUMS" "$TMP_DIR/SHA256SUMS" 2>/dev/null; then
    if command -v sha256sum >/dev/null 2>&1; then
      echo "==> Verifying SHA256 checksum"
      (cd "$TMP_DIR" && sha256sum -c SHA256SUMS)
    fi
  else
    echo "Warning: SHA256SUMS not found; skipping checksum verification." >&2
  fi

  mkdir -p "$TMP_DIR/pkg"
  tar -xzf "$TMP_DIR/${ASSET_NAME}" -C "$TMP_DIR/pkg"
  BINARY_SRC="$TMP_DIR/pkg/phonedrop"
  if [ ! -x "$BINARY_SRC" ] && [ -f "$BINARY_SRC" ]; then
    chmod +x "$BINARY_SRC"
  fi
  if [ ! -f "$BINARY_SRC" ]; then
    echo "Downloaded archive did not contain 'phonedrop' binary." >&2
    exit 1
  fi
  if [ -f "$TMP_DIR/pkg/phonedrop.service" ]; then
    UNIT_SRC="$TMP_DIR/pkg/phonedrop.service"
  elif [ -f "$TMP_DIR/pkg/contrib/phonedrop.service" ]; then
    UNIT_SRC="$TMP_DIR/pkg/contrib/phonedrop.service"
  fi
fi

echo "==> Installing binary to $BIN"
mkdir -p "$(dirname "$BIN")" "$UNIT_DIR"
# Remove first so a running binary can be replaced safely.
rm -f "$BIN"
install -m 755 "$BINARY_SRC" "$BIN"

if [ -n "$UNIT_SRC" ] && [ -f "$UNIT_SRC" ]; then
  install -m 644 "$UNIT_SRC" "$UNIT"
else
  cat > "$UNIT" <<'UNIT_EOF'
[Unit]
Description=PhoneDrop - drag and drop files/links to your phone via KDE Connect
After=graphical-session.target kdeconnect.service
Wants=graphical-session.target

[Service]
Type=simple
ExecStart=%h/.local/bin/phonedrop
Restart=on-failure
RestartSec=2
# Optional environment variables:
# Environment=PHONEDROP_EDGE=bottom
# Environment=PHONEDROP_EDGE_DELAY_MS=150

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

if ! command -v kdeconnect-cli >/dev/null 2>&1; then
  echo "" >&2
  echo "Note: kdeconnect-cli was not found in PATH. Install 'kdeconnect' and pair your phone to send files/links." >&2
fi

cat <<MSG

Status: systemctl --user status phonedrop.service
Logs:   journalctl --user -u phonedrop.service -f
If the service cannot find your display, run inside your session:
  systemctl --user import-environment WAYLAND_DISPLAY XDG_CURRENT_DESKTOP
  systemctl --user restart phonedrop.service
Make sure ~/.local/bin is in your PATH to use the 'phonedrop' CLI.
MSG
