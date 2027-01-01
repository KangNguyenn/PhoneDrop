# PhoneDrop

[Tiếng Việt](README.vi.md)

Drag and drop files and web links from your Linux desktop to your phone via [KDE Connect](https://kdeconnect.kde.org/). Drag content to the edge of the screen, wait for the overlay to appear, and drop it into the send zone.

Requires no `sudo` and no `input` group permissions. Built on `wlr-layer-shell` (GNOME is not supported).

## Requirements

- Runtime: `gtk4`, `gtk4-layer-shell`, `kdeconnect` (paired with your phone)
- Download tools: `curl` (or `wget`) and `tar`

Arch: `sudo pacman -S --needed gtk4 gtk4-layer-shell kdeconnect`
Debian/Ubuntu: `sudo apt-get install -y libgtk-4-1 libgtk4-layer-shell0 kdeconnect`
Fedora: `sudo dnf install -y gtk4 gtk4-layer-shell kde-connect`
openSUSE: `sudo zypper install -y libgtk-4-1 libgtk4-layer-shell0 kdeconnect-kde`

*(Rust/Cargo and `-dev` packages are not required when installing from prebuilt releases.)*

## Install & Update (One-liner)

```bash
curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/install.sh | bash
```

Re-run the same command to update to the latest version.

The script downloads the prebuilt binary (`linux-x86_64`) from GitHub Releases (verifying `SHA256SUMS`), installs it to `~/.local/bin/phonedrop`, installs the systemd user service `phonedrop.service`, and enables and restarts it. If runtime libraries (`gtk4`, `gtk4-layer-shell`) are missing, the script auto-detects your distro (`arch`, `debian`, `fedora`, `opensuse`) and prompts via `/dev/tty` before installing them with `sudo`/`doas`.

Options:
- Auto-install dependencies without prompting: `curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/install.sh | bash -s -- --install-deps` (or set `PHONEDROP_INSTALL_DEPS=1`).
- Install a specific version: `curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/install.sh | PHONEDROP_VERSION=v0.2.0 bash`.
- Build from source (for non-`x86_64` architectures or older distros; requires `git`, Rust/Cargo, `pkg-config`, and `-dev` packages):
  ```bash
  curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/install.sh | bash -s -- --from-source
  ```
  Optional variables when building from source: `PHONEDROP_REPO_URL`, `PHONEDROP_REF` (branch/tag).
- Or run `./install.sh` directly inside an extracted GitHub Release tarball (installs locally without re-downloading).

Check status / logs:

```bash
systemctl --user status phonedrop.service
journalctl --user -u phonedrop.service -f
```

If the service cannot find your display: `systemctl --user import-environment WAYLAND_DISPLAY XDG_CURRENT_DESKTOP`, then restart the service.

## Build from Source

Requires `git`, Rust/Cargo (`rustup`), `pkg-config`, and development packages (`-dev`) for `gtk4` and `gtk4-layer-shell`:

- Arch: `sudo pacman -S --needed git rust pkgconf gtk4 gtk4-layer-shell`
- Debian/Ubuntu: `sudo apt-get install -y git cargo pkg-config libgtk-4-dev libgtk4-layer-shell-dev`
- Fedora: `sudo dnf install -y git cargo pkgconf-pkg-config gtk4-devel gtk4-layer-shell-devel`
- openSUSE: `sudo zypper install -y git cargo pkg-config gtk4-devel gtk4-layer-shell-devel`

### Option 1: Use `update.sh` (auto clone/pull, build, install & clean up)

Run directly from GitHub (clones into a temporary directory, builds, installs, and removes the temporary directory):

```bash
curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/update.sh | bash
```

Or if you already cloned the repository, run it inside the repository folder (runs `git pull --ff-only`, builds, installs, and runs `cargo clean`):

```bash
./update.sh
```

Options for `update.sh`:
- `--dir <path>`: use an existing repository or clone into a fixed `<path>`.
- `--ref <branch|tag>`: build a specific branch or tag (default: current branch / `main`).
- `--allow-dirty`: build a working tree with uncommitted changes without running `git pull`.
- `--keep-build`: keep the `target/` directory (skip `cargo clean`).

### Option 2: Manual Cargo Build

```bash
git clone https://github.com/KangNguyenn/PhoneDrop.git
cd PhoneDrop
cargo build --release
install -Dm755 target/release/phonedrop ~/.local/bin/phonedrop
install -Dm644 contrib/phonedrop.service ~/.config/systemd/user/phonedrop.service
systemctl --user daemon-reload && systemctl --user enable --now phonedrop.service
cargo clean
```

## Uninstall

```bash
./install.sh --uninstall
# or
curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/install.sh | bash -s -- --uninstall
```

Configuration in `~/.config/phonedrop/` is preserved.

## Usage

1. Select the target device from the system tray icon.
2. Drag files or `http(s)` links to the screen edge for ~150 ms.
3. Drop in the send zone (25% closest to the edge) to send; drop in the cancel zone (75%) or press `Esc` to cancel.

CLI:

- `phonedrop show | hide | toggle | status | settings`: control the running daemon via IPC (useful as a fallback when edge sensing is unavailable).
- `phonedrop start | stop`: start / stop the daemon via systemd user (`systemctl --user start|stop phonedrop.service`).
- `phonedrop enable | disable`: enable / disable autostart via systemd user (`systemctl --user enable|disable phonedrop.service`).

## Configuration

Via CLI flags, environment variables, or `~/.config/phonedrop/config.toml`:

| Variable | Description | Default |
|---|---|---|
| `PHONEDROP_EDGE` | `bottom` / `top` / `left` / `right` / `none` | `bottom` |
| `PHONEDROP_EDGE_DELAY_MS` | activation delay (ms) | `150` |
| `PHONEDROP_OPACITY` | overlay opacity 0.2–1.0 | `1.0` |
| `PHONEDROP_LANG` | `vi` / `en` | `en` |

To configure variables for the service, uncomment the `Environment=` lines in `~/.config/systemd/user/phonedrop.service`, then run `systemctl --user daemon-reload && systemctl --user restart phonedrop.service`.

Detailed specification: [docs/](docs/).

## License

[MIT](LICENSE)
