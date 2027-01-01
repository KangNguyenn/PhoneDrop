# PhoneDrop – Đặc tả tính năng Prototype

**Phiên bản:** 0.2
**Mục tiêu:** Gửi file và liên kết từ máy tính Linux sang điện thoại bằng thao tác kéo-thả nhanh.

## 1. Trải nghiệm chính

1. Người dùng bắt đầu kéo một hoặc nhiều file từ trình quản lý file, hoặc kéo một liên kết web từ trình duyệt.
2. Người dùng đưa con trỏ đang kéo chạm vào dải cảm biến mép màn hình (mặc định nằm chính giữa cạnh dưới `bottom`, cao 2–3px, rộng ~30% chiều ngang; tùy chỉnh được qua `PHONEDROP_EDGE=bottom|top|left|right|none`) và giữ ngắn khoảng `150 ms` (`PHONEDROP_EDGE_DELAY_MS`) để tránh bung nhầm khi lướt qua. Di chuột bình thường không kéo dữ liệu sẽ tuyệt đối không bung lớp phủ.
3. Lớp phủ toàn màn hình hiện ra gồm 2 vùng rõ rệt theo quy tắc **25% gần mép kích hoạt để Gửi, 75% xa mép kích hoạt để Hủy** (tham khảo `docs/overlay-wireframe.png` cho mặc định `bottom`):
   - **Vùng gửi (25% sát mép kích hoạt — mặc định phía dưới):** Hiển thị biểu tượng gửi và tên thiết bị điện thoại đang được chọn. Vì con trỏ đang nằm sẵn trong vùng này khi lớp phủ bung ra, vùng này sáng trạng thái sẵn sàng ngay lập tức.
   - **Vùng hủy (75% phần còn lại — mặc định phía trên):** Hiển thị viền/biểu tượng màu đỏ kèm nhãn "Hủy" / "Hủy (không gửi)" (chỉ hủy thao tác gửi, tuyệt đối không xóa file gốc).
4. Người dùng thực hiện một trong hai hướng:
   - **Gửi:** Nhả chuột ngay tại **Vùng gửi** để bắt đầu truyền đến điện thoại mà không cần nhích chuột thêm.
   - **Hủy:** Kéo chuột ngược sang **Vùng hủy** rồi thả, **hoặc** hủy phiên kéo (`Esc` / kéo rời khỏi lớp phủ).
5. Ngay sau khi thả chuột hoặc hủy kéo, lớp phủ tự động thu gọn về lại dải cảm biến siêu mỏng 2–3px. Nếu đã thả vào Vùng gửi, quá trình truyền tải tiếp tục chạy nền cho đến khi hoàn tất hoặc thất bại.

## 2. Tính năng trong Prototype

- **Kích hoạt & thu gọn lớp phủ:** Tự động bung từ dải cảm biến mép màn hình (`wlr-layer-shell`) khi phát hiện kéo-thả có MIME hợp lệ sau độ trễ dwell ngắn và tự thu gọn ngay khi thả/hủy; hỗ trợ thêm lệnh CLI IPC (`phonedrop show | hide | toggle | status | quit`) làm phương án dự phòng cho GNOME/X11 hoặc phím tắt compositor thủ công. Không cần `sudo` hay quyền group `input`.
- **Nhận nội dung kéo-thả:**
  - Nhận một hoặc nhiều file thường được kéo từ trình quản lý file.
  - Nhận liên kết web (`http://`, `https://`) được kéo từ trình duyệt.
  - Đổi trạng thái hiển thị (highlight) rõ ràng khi con trỏ kéo đi vào Vùng gửi (25% sát mép) hoặc Vùng hủy (75% xa mép).
- **Quản lý thiết bị nhận:**
  - Hiển thị biểu tượng trên khay hệ thống (System Tray) liệt kê các thiết bị KDE Connect đã ghép đôi và đang kết nối.
  - Cho phép người dùng chọn 1 thiết bị nhận mặc định từ menu khay hệ thống và hiển thị rõ tên thiết bị đó trên Vùng gửi của lớp phủ.
- **Truyền tải & phản hồi nền:**
  - Gửi file và liên kết sang điện thoại đã chọn thông qua KDE Connect mà không bị gián đoạn khi lớp phủ thu gọn lại.
  - Hiển thị phản hồi qua thông báo hệ thống (Desktop Notification) khi: tiếp nhận/đang gửi, gửi thành công, gửi thất bại, hoặc từ chối nội dung không hợp lệ.

## 3. Quy tắc sử dụng & xử lý biên

- Chỉ gửi đến thiết bị đã được ghép đôi và đang trực tuyến trên KDE Connect.
- Không tự động kết nối hoặc ghép đôi thiết bị mới.
- **Kiểm tra nội dung hợp lệ:**
  - Chấp nhận file thông thường (`regular file`). Nếu người dùng thả thư mục hoặc trộn lẫn file với thư mục, bỏ qua thư mục (hoặc từ chối nếu không có file hợp lệ nào) và thông báo rõ.
  - Chấp nhận liên kết có scheme `http://` hoặc `https://`. Từ chối đoạn văn bản thuần không phải URL và thông báo cho người dùng.
- Không tự ý mở file hoặc đọc nội dung bên trong file.
- Không lưu lịch sử file, liên kết hoặc nội dung đã gửi mặc định.
- Khi chưa chọn thiết bị nhận, thiết bị mất kết nối hoặc daemon KDE Connect chưa chạy: không gửi và hiển thị thông báo hướng dẫn ngắn gọn.

## 4. Ngoài phạm vi Prototype

- Đồng bộ hai chiều hoặc nhận file từ điện thoại về máy tính.
- Quản lý, duyệt, tìm kiếm hoặc nén thư mục trước khi gửi.
- Lưu trữ file trung gian hoặc quản lý thư viện/lịch sử gửi.
- Hỗ trợ giao thức truyền file khác ngoài KDE Connect.
- Giao diện cài đặt phức tạp hoặc tùy biến chủ đề nâng cao.
- Tự viết GNOME Shell extension hoặc KWin script riêng ở phiên bản v0.2.

## 5. Tiêu chí hoàn thành

Prototype đạt yêu cầu khi người dùng trên Linux (ưu tiên Niri, không cần `sudo` hay group `input`) có thể kéo 1 file, nhiều file hoặc 1 liên kết web chạm dải cảm biến mép màn hình (giữ ~150 ms) hoặc bật qua CLI toggle dự phòng để mở lớp phủ 2 vùng (25% Gửi sát mép / 75% Hủy xa mép); hủy được bằng cả 2 cách (thả vào Vùng hủy hoặc bấm `Esc` / kéo rời khỏi lớp phủ); nhả chuột ngay tại Vùng gửi để chuyển sang đúng điện thoại qua KDE Connect; lớp phủ tự thu gọn ngay về dải cảm biến mà quá trình gửi nền vẫn hoàn tất kèm thông báo trạng thái.
