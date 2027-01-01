# PhoneDrop

Kéo-thả file và liên kết từ máy tính Linux sang điện thoại — nhanh, qua [KDE Connect](https://kdeconnect.kde.org/).
*Drag and drop files and links from your Linux desktop to your phone via KDE Connect.*

![Overlay wireframe](docs/overlay-wireframe.png)

## Tính năng / Features

- Kéo file (hoặc link web) chạm mép màn hình → lớp phủ hiện ra: thả ở **vùng gửi** (25% sát mép) để gửi, thả ở **vùng hủy** (75%) để hủy.
- Hoạt động trên Wayland (`wlr-layer-shell`, ưu tiên Niri); không cần `sudo` hay group `input`.
- Biểu tượng khay hệ thống để chọn thiết bị KDE Connect nhận.
- Thông báo desktop khi gửi / thành công / thất bại.
- CLI điều khiển: `phonedrop show | hide | toggle | status | settings | quit`.
- Giao diện tiếng Việt / English.

## Yêu cầu / Requirements

- Linux (Wayland compositor hỗ trợ `wlr-layer-shell`)
- KDE Connect (`kdeconnectd`) đã ghép đôi với điện thoại
- GTK 4 và `gtk4-layer-shell` (thư viện dev khi build từ source)
- Rust toolchain ([rustup](https://rustup.rs)) nếu build từ source

Ví dụ trên Arch: `sudo pacman -S gtk4 gtk4-layer-shell kdeconnect`
Debian/Ubuntu: `sudo apt install libgtk-4-dev libgtk4-layer-shell-dev kdeconnect`

## Cài đặt / Install

```bash
git clone https://github.com/KangNguyenn/PhoneDrop.git
cd PhoneDrop
./install.sh                 # build + cài vào ~/.local
./install.sh --autostart     # kèm tự khởi động cùng phiên đăng nhập
```

Tùy chọn: `--prefix DIR` (mặc định `~/.local`), `--binary PATH` (dùng binary có sẵn).

Hoặc tải file `phonedrop-*-linux-x86_64.tar.gz` ở trang [Releases](https://github.com/KangNguyenn/PhoneDrop/releases), giải nén và chạy `./install.sh`.

Sau đó chạy `phonedrop` (đảm bảo `~/.local/bin` nằm trong `PATH`).

## Gỡ cài đặt / Uninstall

```bash
./uninstall.sh            # xóa binary, desktop entry, autostart
./uninstall.sh --purge    # xóa luôn cấu hình ~/.config/phonedrop
```

## Cấu hình / Configuration

Cờ CLI hoặc biến môi trường:

| Biến | Ý nghĩa | Mặc định |
|---|---|---|
| `PHONEDROP_EDGE` | `bottom`/`top`/`left`/`right`/`none` | `bottom` |
| `PHONEDROP_EDGE_DELAY_MS` | độ trễ kích hoạt (ms) | `150` |
| `PHONEDROP_OPACITY` | độ mờ lớp phủ 0.2–1.0 | `1.0` |
| `PHONEDROP_LANG` | `vi` / `en` | `vi` |

File cấu hình: `~/.config/phonedrop/config.toml`. Chi tiết xem [docs/](docs/).

## Build thủ công

```bash
cargo build --release
./target/release/phonedrop
```

## License

[MIT](LICENSE)
