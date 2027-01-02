# PhoneDrop

Kéo-thả file và liên kết web từ máy tính Linux sang điện thoại qua [KDE Connect](https://kdeconnect.kde.org/). Kéo nội dung chạm mép màn hình, lớp phủ hiện ra, thả vào vùng gửi là xong.

Dựa trên `wlr-layer-shell` (không hỗ trợ vùng cảm biến mép màn hình trên GNOME và X11).

## Yêu cầu

`gtk4`, `gtk4-layer-shell`, `kdeconnect` (đã ghép đôi với điện thoại)

Arch: `sudo pacman -S --needed gtk4 gtk4-layer-shell kdeconnect`  
Debian/Ubuntu: `sudo apt-get install -y libgtk-4-1 libgtk4-layer-shell0 kdeconnect`  
Fedora: `sudo dnf install -y gtk4 gtk4-layer-shell kde-connect`  
openSUSE: `sudo zypper install -y libgtk-4-1 libgtk4-layer-shell0 kdeconnect-kde`  

## Cài đặt & Cập nhật (Từ Binary Release)

```bash
curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/install.sh | bash
```

Nếu thiếu thư viện runtime (`gtk4`, `gtk4-layer-shell`), script tự nhận diện distro và hỏi xác nhận trước khi cài bằng `sudo`/`doas`.

Hoặc chạy `./install.sh` trực tiếp trong thư mục tarball đã giải nén từ GitHub Releases.

Xem trạng thái / log:

```bash
systemctl --user status phonedrop.service
journalctl --user -u phonedrop.service -f
```

## Tự build từ mã nguồn

Cần `git`, Rust/Cargo (`rustup`), `pkg-config` và các gói phát triển (`-dev`) cho `gtk4`, `gtk4-layer-shell`:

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

## License

[MIT](LICENSE)
