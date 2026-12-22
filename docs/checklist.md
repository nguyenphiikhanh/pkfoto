# PK-Foto — Checklist chuyển đổi từ LK Magic

Cập nhật ngày 22/12/2026 theo bản 0.1.0, commit `a72d7b4`. Xem [README](../README.md) để chạy và đóng gói ứng dụng.

Mục đã tick hoàn thành trong phạm vi ghi trên dòng đó. Các bước kiểm thử trên máy thật và phát hành được theo dõi riêng.

## Nền tảng và quản lý mã nguồn

- [x] Tách PK-Foto thành thư mục cùng cấp với LK Magic-WIN, có Git riêng và nhánh main.
- [x] Khởi tạo ứng dụng Tauri 2 và Rust, dùng WebView hệ thống.
- [x] Đặt tên ứng dụng, tiêu đề cửa sổ và biểu tượng PK-Foto.
- [x] Tách giao diện, mã Rust, script đóng gói và kiểm thử thành các thư mục riêng.
- [x] Lưu lockfile và cấu hình Git bỏ qua gói CDN, model, bộ cài, khóa riêng và file build.
- [x] Dùng tiếng Anh cho chú thích trong mã nguồn.
- [x] Cung cấp giao diện tiếng Anh mặc định và tiếng Việt, lưu lựa chọn ngôn ngữ.
- [x] Tách chuỗi dịch và kiểm tra hai ngôn ngữ có cùng bộ khóa.
- [ ] Xác nhận định danh ứng dụng trước khi phát hành. Giá trị tạm là `app.pkfoto.desktop`.

## Chỉnh sửa và xuất ảnh

- [x] Nhập nhiều ảnh JPEG, PNG, WebP và xem trước bằng WebView.
- [x] Điều chỉnh phơi sáng, tương phản và độ bão hòa.
- [x] Cung cấp bốn lựa chọn màu và nút đặt lại.
- [x] Lưu, áp dụng, xóa preset và sao chép thiết lập cho toàn bộ ảnh.
- [x] Chọn thư mục đích và xuất JPEG tuần tự ở chất lượng 95%, tránh ghi đè.
- [ ] Hỗ trợ RAW, quản lý màu ICC và giữ metadata EXIF khi xuất.
- [ ] Bổ sung cắt ảnh, mặt nạ và lịch sử chỉnh sửa.
- [ ] Chuyển quy tắc đặt tên, tạo thư mục con và các định dạng xuất của LK Magic.
- [ ] Khôi phục hàng đợi xuất ảnh sau gián đoạn.
- [ ] Hỗ trợ preset cũ, ảnh mặt mẫu và thư viện màu tham chiếu tùy chỉnh.

## Đối chiếu tính năng LK Magic

- [x] Quét riêng mã giải nén và bản đóng gói bằng rust-anything, ghi nhận khác biệt.
- [ ] Chọn bản LK Magic làm chuẩn và lập danh sách tính năng, IPC, API native cần chuyển.
- [ ] Kiểm kê model, SDK, quyền phân phối và phương án thay thế DLL Windows trên macOS.
- [ ] Tích hợp chỉnh da, khuôn mặt và trang điểm bằng AI.
- [ ] Tích hợp xử lý nền, trang phục và các bộ lọc còn thiếu.
- [ ] Tích hợp kết nối máy ảnh trên Windows và macOS.
- [ ] Hoàn thiện đăng nhập và dịch vụ đám mây tương ứng.
- [ ] So sánh kết quả trên cùng bộ ảnh và quy trình thao tác với bản LK Magic chuẩn.

## Bộ cài nhẹ và CDN R2

- [x] Cấu hình tối ưu kích thước bản Rust release và tải WebView2 khi cần trên Windows.
- [x] Viết workflow GitHub Actions cho Windows x64, Mac Apple Silicon và Mac Intel.
- [x] Tạo bộ màu có tên theo hash, tải ở lần mở đầu tiên, kiểm tra SHA-256 và lưu cache.
- [x] Viết script gom bộ cài, gói cập nhật và tạo latest.json. Đã thử với dữ liệu mô phỏng.
- [ ] Tải các gói cần thiết từ R2 ngay trong quá trình cài đặt trên cả hai hệ điều hành.
- [ ] Tách model và tài nguyên lớn theo nền tảng khi tích hợp engine.
- [ ] Cấu hình domain HTTPS, bucket R2 và chính sách không cache latest.json.
- [ ] Build, ký và cài thử NSIS trên Windows x64.
- [ ] Build, ký, notarize và cài thử DMG trên Mac Apple Silicon.
- [ ] Build, ký, notarize và cài thử DMG trên Mac Intel.
- [ ] Đo dung lượng bộ cài, lượng tải bổ sung và dung lượng sau cài trên từng nền tảng.
- [ ] Đưa tài nguyên và các bản phát hành lên R2, kiểm tra URL rồi công bố latest.json.

## Cập nhật bắt buộc

- [x] Kiểm tra phiên bản lúc mở bản release và mỗi 15 phút khi không xuất ảnh.
- [x] Khóa giao diện khi có bản mới hoặc khi kiểm tra thất bại, cho phép thử lại.
- [x] Tích hợp Tauri Updater để xác minh chữ ký, cài tại chỗ và khởi động lại.
- [ ] Tạo và sao lưu cặp khóa updater, cấu hình biến và secrets cho workflow.
- [ ] Bảo toàn chỉnh sửa chưa lưu khi cập nhật bắt buộc. Hiện khởi động lại sẽ mất các chỉnh sửa này.
- [ ] Thử nâng cấp từ bản cũ trên Windows và hai kiến trúc Mac mà không gỡ ứng dụng.
- [ ] Kiểm thử mất mạng, chữ ký sai, tải gián đoạn và cache hỏng.

## Kiểm thử

- [x] Chạy 4 kiểm thử tự động về màu và ngôn ngữ.
- [x] Kiểm tra giao diện, nhập hai ảnh, preset, xuất JPEG và khóa cập nhật trong Chromium với Tauri mô phỏng.
- [x] Chạy cargo check cho Windows x64 ở chế độ debug và release.
- [ ] Chạy kiểm tra native trên macOS. Lần kiểm tra chéo từ Linux dừng ở thư viện Objective-C.
- [ ] Kiểm tra hộp thoại native, ảnh lớn, tên tiếng Việt, trùng tên, quyền ghi và hết dung lượng.
- [ ] Đo CPU, RAM, GPU và tốc độ xuất hàng loạt trên Windows và macOS.

## Kích hoạt và thời hạn sử dụng

- [x] Ghi [đặc tả cấp phép và phương án tạo key](../.agent/licensing.md).
- [ ] Chốt thời điểm bắt đầu tính hạn, chính sách mất mạng và đổi máy.
- [ ] Triển khai dịch vụ tạo, xác minh, gia hạn và thu hồi key.
- [ ] Bổ sung màn hình kích hoạt bằng tiếng Anh và tiếng Việt trước khi dùng ứng dụng.
- [ ] Ràng buộc mỗi key với một máy và xử lý hai yêu cầu kích hoạt đồng thời.
- [ ] Kiểm tra quyền sử dụng trong Rust và khóa thao tác khi hết hạn.
- [ ] Kiểm thử trên Windows và macOS theo các trường hợp trong đặc tả.
