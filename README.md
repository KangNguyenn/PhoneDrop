# PhoneDrop

Kéo-thả file và liên kết web từ máy tính Linux sang điện thoại qua [KDE Connect](https://kdeconnect.kde.org/). Kéo nội dung chạm mép màn hình, lớp phủ hiện ra, thả vào vùng gửi là xong.

Không cần `sudo` và không cần quyền group `input`. Dựa trên `wlr-layer-shell` (ưu tiên Niri).

## Yêu cầu

- `gtk4` và `gtk4-layer-shell` (kèm file dev để build)
- `kdeconnect`, đã ghép đôi với điện thoại
- `git` (khi cài bằng curl), Rust/Cargo và `pkg-config` để build

Arch: `sudo pacman -S gtk4 gtk4-layer-shell kdeconnect git rust`
Debian/Ubuntu: `sudo apt install libgtk-4-dev libgtk4-layer-shell-dev kdeconnect git cargo pkg-config`

## Cài đặt & Cập nhật (1 lệnh)

```bash
curl -fsSL https://raw.githubusercontent.com/KangNguyenn/PhoneDrop/main/install.sh | bash
```

Hoặc từ bản clone: `./install.sh`. Chạy lại đúng lệnh này để cập nhật.

Script sẽ build, cài binary vào `~/.local/bin/phonedrop`, cài service systemd user `phonedrop.service`, rồi enable và restart. Script không tự chạy `sudo`. Biến tùy chọn: `PHONEDROP_REPO_URL`, `PHONEDROP_REF` (nhánh/tag).

Xem trạng thái / log:

```bash
systemctl --user status phonedrop.service
journalctl --user -u phonedrop.service -f
```

Nếu service không thấy màn hình: `systemctl --user import-environment WAYLAND_DISPLAY XDG_CURRENT_DESKTOP` rồi restart service.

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
| `PHONEDROP_LANG` | `vi` / `en` | `vi` |

Để đặt biến cho service, bỏ comment các dòng `Environment=` trong `~/.config/systemd/user/phonedrop.service`, rồi chạy `systemctl --user daemon-reload && systemctl --user restart phonedrop.service`.

Đặc tả chi tiết: [docs/](docs/).

## License

[MIT](LICENSE)
