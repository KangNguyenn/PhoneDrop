# PhoneDrop

Kéo-thả file và liên kết web từ máy tính Linux sang điện thoại qua [KDE Connect](https://kdeconnect.kde.org/). Kéo nội dung chạm mép màn hình, lớp phủ hiện ra, thả vào vùng gửi là xong.

Không cần `sudo` và không cần quyền group `input`. Dựa trên `wlr-layer-shell` (không hỗ trợ GNOME).

## Yêu cầu

- Runtime: `gtk4`, `gtk4-layer-shell`, `kdeconnect` (đã ghép đôi với điện thoại)
- Công cụ tải: `curl` (hoặc `wget`) và `tar`

Arch: `sudo pacman -S --needed gtk4 gtk4-layer-shell kdeconnect`
Debian/Ubuntu: `sudo apt-get install -y libgtk-4-1 libgtk4-layer-shell0 kdeconnect`
Fedora: `sudo dnf install -y gtk4 gtk4-layer-shell kde-connect`
openSUSE: `sudo zypper install -y libgtk-4-1 libgtk4-layer-shell0 kdeconnect-kde`

*(Không cần Rust/Cargo hay các gói `-dev` khi cài từ bản phát hành sẵn.)*

## Cài đặt & Cập nhật (1 lệnh)

```bash
curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/install.sh | bash
```

Chạy lại đúng lệnh này để cập nhật lên bản mới nhất.

Script sẽ tự tải binary dựng sẵn (`linux-x86_64`) từ GitHub Releases (kèm kiểm tra `SHA256SUMS`), cài vào `~/.local/bin/phonedrop`, cài service systemd user `phonedrop.service`, rồi enable và restart. Nếu thiếu thư viện runtime (`gtk4`, `gtk4-layer-shell`), script tự nhận diện distro (`arch`, `debian`, `fedora`, `opensuse`) và hỏi xác nhận qua `/dev/tty` trước khi cài bằng `sudo`/`doas`.

Tùy chọn:
- Tự động cài dependencies không cần hỏi: `curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/install.sh | bash -s -- --install-deps` (hoặc đặt `PHONEDROP_INSTALL_DEPS=1`).
- Cài một phiên bản cụ thể: `curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/install.sh | PHONEDROP_VERSION=v0.2.0 bash`.
- Tự build từ mã nguồn (dùng cho kiến trúc khác `x86_64` hoặc máy distro cũ; cần `git`, Rust/Cargo, `pkg-config` và các gói `-dev`):
  ```bash
  curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/install.sh | bash -s -- --from-source
  ```
  Biến tùy chọn khi build từ nguồn: `PHONEDROP_REPO_URL`, `PHONEDROP_REF` (nhánh/tag).
- Hoặc chạy `./install.sh` trực tiếp trong thư mục tarball đã giải nén từ GitHub Releases (cài thẳng không cần tải lại).

Xem trạng thái / log:

```bash
systemctl --user status phonedrop.service
journalctl --user -u phonedrop.service -f
```

Nếu service không thấy màn hình: `systemctl --user import-environment WAYLAND_DISPLAY XDG_CURRENT_DESKTOP` rồi restart service.

## Tự build từ mã nguồn

Cần `git`, Rust/Cargo (`rustup`), `pkg-config` và các gói phát triển (`-dev`) cho `gtk4`, `gtk4-layer-shell`:

- Arch: `sudo pacman -S --needed git rust pkgconf gtk4 gtk4-layer-shell`
- Debian/Ubuntu: `sudo apt-get install -y git cargo pkg-config libgtk-4-dev libgtk4-layer-shell-dev`
- Fedora: `sudo dnf install -y git cargo pkgconf-pkg-config gtk4-devel gtk4-layer-shell-devel`
- openSUSE: `sudo zypper install -y git cargo pkg-config gtk4-devel gtk4-layer-shell-devel`

### Cách 1: Dùng script `update.sh` (tự clone/pull, build, cài đặt & dọn dẹp)

Chạy trực tiếp từ GitHub (tự clone vào thư mục tạm, build, cài đặt và xóa thư mục tạm):

```bash
curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/update.sh | bash
```

Hoặc nếu đã clone repo sẵn, chạy trong thư mục repo (tự `git pull --ff-only`, build, cài đặt và `cargo clean`):

```bash
./update.sh
```

Tùy chọn cho `update.sh`:
- `--dir <path>`: dùng thư mục repo có sẵn hoặc clone vào `<path>` cố định.
- `--ref <branch|tag>`: build nhánh hoặc tag cụ thể (mặc định: nhánh hiện tại / `main`).
- `--allow-dirty`: build thư mục đang có thay đổi chưa commit mà không `git pull`.
- `--keep-build`: giữ lại thư mục `target/` (không chạy `cargo clean`).

### Cách 2: Build thủ công bằng Cargo

```bash
git clone https://github.com/KangNguyenn/PhoneDrop.git
cd PhoneDrop
cargo build --release
install -Dm755 target/release/phonedrop ~/.local/bin/phonedrop
install -Dm644 contrib/phonedrop.service ~/.config/systemd/user/phonedrop.service
systemctl --user daemon-reload && systemctl --user enable --now phonedrop.service
cargo clean
```

## Gỡ cài đặt

```bash
./install.sh --uninstall
# hoặc
curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/install.sh | bash -s -- --uninstall
```

Cấu hình trong `~/.config/phonedrop/` được giữ lại.

## Sử dụng

1. Chọn thiết bị nhận ở biểu tượng khay hệ thống.
2. Kéo file hoặc link `http(s)` chạm mép màn hình khoảng 150 ms.
3. Thả ở vùng gửi (25% sát mép) để gửi; thả ở vùng hủy (75%) hoặc nhấn `Esc` để hủy.

CLI:

- `phonedrop show | hide | toggle | status | settings`: điều khiển daemon đang chạy qua IPC (dự phòng khi không dùng được cảm biến mép).
- `phonedrop start | stop`: khởi động / dừng daemon qua systemd user (`systemctl --user start|stop phonedrop.service`).
- `phonedrop enable | disable`: bật / tắt tự khởi động dịch vụ qua systemd user (`systemctl --user enable|disable phonedrop.service`).

## Cấu hình

Cờ CLI, biến môi trường, hoặc `~/.config/phonedrop/config.toml`:

| Biến | Ý nghĩa | Mặc định |
|---|---|---|
| `PHONEDROP_EDGE` | `bottom` / `top` / `left` / `right` / `none` | `bottom` |
| `PHONEDROP_EDGE_DELAY_MS` | độ trễ kích hoạt (ms) | `150` |
| `PHONEDROP_OPACITY` | độ mờ lớp phủ 0.2–1.0 | `1.0` |
| `PHONEDROP_LANG` | `vi` / `en` | `en` |

Để đặt biến cho service, bỏ comment các dòng `Environment=` trong `~/.config/systemd/user/phonedrop.service`, rồi chạy `systemctl --user daemon-reload && systemctl --user restart phonedrop.service`.

Đặc tả chi tiết: [docs/](docs/).

## License

[MIT](LICENSE)
