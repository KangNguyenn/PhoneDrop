# PhoneDrop

[Tiếng Việt](README.vi.md)

Drag and drop files and web links from your Linux desktop to your phone via [KDE Connect](https://kdeconnect.kde.org/). Drag content to the edge of the screen, wait for the overlay to appear, and drop it into the send zone.

Built on `wlr-layer-shell` (edge sensing is not supported on GNOME or X11).

## Requirements

`gtk4`, `gtk4-layer-shell`, `kdeconnect` (paired with your phone)

Arch: `sudo pacman -S --needed gtk4 gtk4-layer-shell kdeconnect`  
Debian/Ubuntu: `sudo apt-get install -y libgtk-4-1 libgtk4-layer-shell0 kdeconnect`  
Fedora: `sudo dnf install -y gtk4 gtk4-layer-shell kde-connect`  
openSUSE: `sudo zypper install -y libgtk-4-1 libgtk4-layer-shell0 kdeconnect-kde`  

## Install & Update (From Binary Release)

```bash
curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/install.sh | bash
```

If runtime libraries (`gtk4`, `gtk4-layer-shell`) are missing, the script auto-detects your distro and prompts before installing them with `sudo`/`doas`.

Or run `./install.sh` directly inside an extracted GitHub Release tarball.

Check status / logs:

```bash
systemctl --user status phonedrop.service
journalctl --user -u phonedrop.service -f
```

## Build from Source

Requires `git`, Rust/Cargo (`rustup`), `pkg-config`, and development packages (`-dev`) for `gtk4` and `gtk4-layer-shell`:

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

## License

[MIT](LICENSE)
