# PhoneDrop – Technical Specification (v0.2)

## 1. Mục tiêu nền tảng & tương thích
- **Hệ điều hành:** Linux (Wayland-first, fallback X11).
- **Compositor kiểm thử chính:** Niri.
- **Mục tiêu tương thích v0.2:**
  - Nhóm hỗ trợ `zwlr_layer_shell_v1`: Niri, Hyprland, Sway, River, LabWC, KDE Plasma Wayland.
  - Nhóm fallback cửa sổ XDG tiêu chuẩn: GNOME Wayland và các môi trường X11.

## 2. Tech Stack & Dependencies (Rust + GTK4)
Ứng dụng chạy dưới dạng **một tiến trình daemon duy nhất** (ưu tiên gọn nhẹ ~15–25 MB RAM và mở lớp phủ gần như tức thì bằng cách giữ sẵn cửa sổ ẩn).

- **Ngôn ngữ:** Rust (edition 2021).
- **UI & Layer Shell:** `gtk4`, `gtk4-layer-shell` (yêu cầu thư viện hệ thống `gtk4` và `gtk4-layer-shell`).
  - *Lưu ý kỹ thuật quan trọng:* `libgtk4-layer-shell` phải được liên kết trước `libwayland-client` (ép thứ tự qua `build.rs`) để tránh lỗi khởi tạo surface; cần kiểm tra `gtk4_layer_shell::is_supported()` lúc khởi động để tự fallback sang cửa sổ XDG nếu compositor không hỗ trợ.
- **Cơ chế kích hoạt dải cảm biến mép (`wlr-layer-shell` 2 surface độc lập):** Không cần `sudo` hay quyền group `input`. Tránh dùng `gdk_surface_set_input_region` trên cửa sổ toàn màn hình vì GTK 4.24 ghi đè vùng input khi render và không tự commit khi cửa sổ tĩnh. Thay vào đó tách làm 2 surface trong cùng tiến trình daemon:
  1. `phonedrop-sensor`: dải cảm biến thật cao `2–3px` × rộng `30%` neo duy nhất 1 cạnh kích hoạt (`Layer::Overlay`, `exclusive_zone(-1)`, `KeyboardMode::None`, `PHONEDROP_EDGE=bottom|top|left|right|none`, mặc định `bottom`; `PHONEDROP_EDGE_DELAY_MS=150`), phần còn lại màn hình hoàn toàn không có surface.
  2. `phonedrop-overlay`: lớp phủ toàn màn hình 4 cạnh (25% Gửi sát mép / 75% Hủy xa mép) được **unmap hoàn toàn (`set_visible(false)`)** khi nghỉ; chỉ hiện lên khi `DropTargetAsync` (với `ContentFormats` tường minh) trên `phonedrop-sensor` xác nhận kéo MIME hợp lệ đủ dwell delay (hoặc qua IPC), dùng chung handler thả file/URL để nhả chuột gửi ngay không cần nhích chuột, và hỗ trợ nhấp Vùng hủy / phím `Esc` để đóng khi mở bằng `toggle`.
- **Validate URL:** Crate `url` để kiểm tra nghiêm ngặt liên kết `http://` / `https://`.
- **IPC điều khiển ngoài:** Unix Domain Socket tại `$XDG_RUNTIME_DIR/phonedrop.sock` + subcommand CLI (`phonedrop show | hide | toggle | status | quit`) làm phương án dự phòng cho GNOME/X11, test nhanh và keybind thủ công của compositor.
- **Async Runtime & D-Bus:** `tokio` chạy trên thread nền cho Unix Socket, D-Bus và Tray; giao tiếp về luồng UI chính của GTK4 thông qua `async_channel` và `glib::spawn_future_local`.
- **KDE Connect:** Giao tiếp trực tiếp qua D-Bus (`zbus`) với service `org.kde.kdeconnect` (bọc sau một `TransferBackend` trait để dễ kiểm thử/bảo trì).
- **System Tray:** Crate `ksni` (chuẩn `StatusNotifierItem`, tương thích Waybar, KDE Plasma, GNOME AppIndicator).
- **Thông báo hệ thống:** D-Bus `org.freedesktop.Notifications` (qua `notify-rust` hoặc `zbus`).

## 3. Kiến trúc Module

```text
src/
├── main.rs            # Parse CLI args (daemon vs IPC client fast-path), khởi tạo tracing & runtime
├── config.rs          # Đọc cấu hình tối giản (PHONEDROP_EDGE, PHONEDROP_EDGE_DELAY_MS, socket path)
├── ipc.rs             # Unix Socket server/client (show, hide, toggle, status, quit)
├── ui/
│   ├── overlay.rs     # 2-surface GTK4 + gtk4-layer-shell (phonedrop-sensor 3px×30% + phonedrop-overlay unmap khi nghỉ, fallback XDG), bố cục 25% Gửi sát mép / 75% Hủy xa mép, CSS hover
│   └── drop_parser.rs # Tách & validate dữ liệu kéo-thả (text/uri-list, text/x-moz-url UTF-16LE/UTF-8, text/plain) với crate url
├── kdeconnect/
│   ├── mod.rs         # Trait TransferBackend, struct DeviceInfo, TransferResult
│   └── dbus.rs        # Gọi org.kde.kdeconnect: liệt kê thiết bị paired & reachable, gửi file/URL bất đồng bộ
├── tray.rs            # StatusNotifierItem (ksni): chọn thiết bị mặc định, hiển thị trạng thái, nút Thoát
└── notify.rs          # Gửi Desktop Notification (đang gửi, thành công, lỗi, nội dung không hợp lệ)
```
