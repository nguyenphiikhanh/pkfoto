# PK-Foto

Bản thử nghiệm Tauri 2 cho Windows x64, macOS Intel và Apple Silicon. Kho độc lập với LK Magic. Tên định danh tạm thời là `app.pkfoto.desktop`. Xác nhận quyền sử dụng định danh trước bản phát hành đầu tiên.

## Phát triển

Cần Node 22, npm, Rust stable từ 1.92 và công cụ native của Tauri. Trên Windows dùng MSVC và WebView2. Trên macOS dùng Xcode Command Line Tools.

```sh
npm ci
npm test
npm run dev
```

Chạy từ thư mục chứa README. Lệnh dev tạo bộ màu cục bộ và bỏ qua cập nhật. Khi chạy Cargo trực tiếp, chạy `npm run pack` trước. Dữ liệu trong cdn/ được tạo lại từ scripts/pack.mjs.

- web/ chứa giao diện, bộ chỉnh màu Canvas và chuỗi giao diện. Thêm ngôn ngữ trong text.mjs, danh sách chọn trong index.html và kiểm thử khóa dịch.
- src-tauri/src/lib.rs xử lý cập nhật, tải bộ màu và xuất file vào thư mục người dùng chọn.
- tests/ kiểm tra màu và bản dịch. scripts/ chứa công cụ đóng gói. .github/workflows/desktop.yml chạy thủ công.
- Giữ lockfile trong Git. Không commit khóa ký, dữ liệu ảnh khách hàng, DLL, model hoặc gói CDN. Đặt tài nguyên lớn trong cdn/ và bộ cài trong artifacts/.

## Phát hành

1. Tăng đồng bộ version trong package.json, package-lock.json, src-tauri/Cargo.toml, Cargo.lock và tauri.conf.json. Kiểm thử trên từng hệ điều hành.
2. Tạo cặp khóa updater một lần với `npx tauri signer generate -w ~/.tauri/pk-foto.key` trong shell hỗ trợ mở rộng dấu ngã. Sao lưu khóa riêng an toàn. Giữ nguyên cặp khóa giữa các phiên bản.
3. Cấu hình biến PK_CDN là origin HTTPS công khai của R2, không có dấu gạch chéo cuối. PK_PUBLIC_KEY chứa nội dung file .pub. Lưu TAURI_SIGNING_PRIVATE_KEY và TAURI_SIGNING_PRIVATE_KEY_PASSWORD trong kho secrets. Không để thông tin ghi R2 trong ứng dụng.
4. Chạy workflow Desktop hoặc `npm run build` trên từng máy đích. Khi gom thủ công đặt các file updater và .sig tương ứng, cùng DMG của Mac, vào artifacts/windows-x86_64, artifacts/darwin-aarch64 và artifacts/darwin-x86_64. Chạy `node scripts/stage.mjs` với PK_CDN.
5. Kiểm tra chữ ký hệ điều hành, notarization macOS và cài thử. Workflow hiện chỉ ký gói updater. Tải nội dung artifact r2 lên origin, hoặc dùng cdn/ ngoại trừ dev.json. Đưa file JSON theo hash và releases/ lên trước. Kiểm tra URL rồi mới thay latest.json ở gốc. Cấu hình bỏ cache latest.json và giữ các gói cũ. Cần có manifest ngay cả cho lần phát hành đầu tiên.
6. Thử nâng cấp từ phiên bản cũ, chữ ký sai, mất mạng và cache hỏng. Kiểm thử ảnh lớn, tên tiếng Việt, trùng tên, quyền ghi và kiểm tra ảnh sau xuất. Đo dung lượng bộ cài thực tế trước khi đặt mục tiêu dung lượng.

Bản release yêu cầu kết nối khi mở và kiểm tra lại mỗi 15 phút khi không xuất ảnh. Nếu có bản mới hoặc kiểm tra lỗi, giao diện bị khóa. Người dùng chọn cài và khởi động lại hoặc đóng app. Chỉnh sửa trong bộ nhớ mất khi khởi động lại. Preset và ngôn ngữ được lưu cục bộ. Bộ màu được tải lần mở đầu tiên, kiểm tra SHA-256 theo hash nhúng trong bản build và cache ở thư mục dữ liệu ứng dụng. Chưa có bước tải tài nguyên R2 ngay trong trình cài đặt.

## Phạm vi chuyển đổi

| Nhóm | Hiện có | Việc còn lại |
| --- | --- | --- |
| Ảnh | JPEG, PNG, WebP tùy WebView, xem trước, chỉnh phơi sáng, tương phản, bão hòa, 4 bộ màu | RAW, quản lý ICC, crop, mask, lịch sử |
| Xuất | JPEG chất lượng 95%, xử lý tuần tự, thư mục chọn bằng hộp thoại, tránh ghi đè | Quy tắc thư mục con, EXIF, phục hồi hàng đợi, định dạng khác |
| Preset | Lưu, dùng, xóa, áp dụng hàng loạt | Tương thích preset cũ, mặt mẫu, màu tham chiếu tùy chỉnh |
| AI | Chưa tích hợp | Kiểm kê model, hợp đồng dữ liệu và quyền phân phối cho da, khuôn mặt, trang phục, nền và các bộ lọc |
| Thiết bị và dịch vụ | Chưa tích hợp | SDK máy ảnh từng OS, đăng nhập, cấp phép PK-Foto, dịch vụ đám mây |

Đầu ra được vẽ lại trên nền trắng và không giữ metadata gốc. Ảnh rất lớn có thể vượt giới hạn Canvas. Không đóng gói mã Electron hay thư viện LK Magic. Cần xác định bản LK chuẩn và bộ ảnh đối chiếu để kiểm thử tính năng tương đương. DLL Windows cần bản tương thích macOS hoặc engine thay thế.
