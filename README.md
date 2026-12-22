# PK-Foto

Bản thử nghiệm Tauri 2, ưu tiên **Windows x64**. macOS Intel và Apple Silicon thuộc giai đoạn sau. Client Mac hiện chưa có lớp quản lý khóa thiết bị nên chưa thể kích hoạt.

- [Checklist chuyển đổi](docs/checklist.md)
- [Danh sách chức năng, IPC và API Windows gốc](docs/windows-inventory.md)
- [Kế hoạch thay thế DLL, SDK và model (Windows & macOS)](docs/engine-migration-plan.md)
- [Kiến trúc cục bộ & phạm vi đám mây](docs/cloud-sync-spec.md)
- [Kết quả đo và cách so sánh hiệu năng](docs/performance.md)
- [Cấp phép trên Windows](docs/licensing.md)
- [Đóng gói và phát hành NSIS](docs/windows-release.md)

## Chạy bản phát triển trên Windows

Cần Node.js 22.23 trở lên, npm, Rust stable từ 1.92, Visual Studio C++ Build Tools, Windows SDK và WebView2. Chạy từ thư mục chứa README.

1. Chạy `npm ci`.
2. Mở PowerShell, tạo key và khởi động server cục bộ theo [hướng dẫn cấp phép](docs/licensing.md). Giữ cửa sổ đó mở.
3. Chạy `npm run dev` trong terminal thứ hai. Nhập key đã tạo. Bản dev dùng bộ màu cục bộ và bỏ qua cập nhật. Vẫn cần xác minh key.

Các lệnh kiểm thử độc lập với server đang chạy, trừ kiểm thử giao diện native thủ công.

```powershell
npm test
node scripts/installer.test.mjs
node license-service/service.test.mjs
cargo test --locked --manifest-path src-tauri/photo-core/Cargo.toml
cargo test --locked --manifest-path src-tauri/Cargo.toml license::
```

Chạy `npm run pack` trước khi gọi Cargo trực tiếp trên bản debug nếu chưa chạy `npm test` hoặc `npm run dev`. Bài thử Chromium Linux tùy chọn nằm trong tests/editor-smoke.mjs, dùng playwright-core và @sparticuz/chromium, mô phỏng IPC.

## Kiểm tra phần cứng trên Windows

Sau khi kích hoạt, chọn **Hardware** hoặc **Phần cứng** ở thanh trên. Bấm **Làm mới** để đọc lại số luồng CPU khả dụng, lượng RAM còn trống, thông tin từng GPU (rời/tích hợp, ngân sách local và dùng chung) cùng cấu hình đề xuất cho từng tác vụ (xem trước, chỉnh chân dung AI, xử lý nền AI, xuất hàng loạt). Hạn mức dùng chung lấy từ RAM hệ thống. Ngân sách GPU còn lại tính theo tiến trình PK-Foto và thay đổi theo tải của Windows. Không cộng hai số này để ước tính kích thước model có thể tải. Khi driver không cung cấp dữ liệu, giao diện sẽ báo thiếu thông tin.

## Tính năng hiện có

- Nhập và xem trước JPEG, PNG, WebP, BMP, TIFF. TIFF và RAW (qua codec WIC trên Windows) tự áp dụng hướng EXIF và chuyển đổi hồ sơ ICC RGB về sRGB (`moxcms`). Luồng RAW hiện dùng ảnh RGBA 8 bit, chưa có quy trình phát triển RAW chuyên dụng.
- Cắt ảnh và tạo mặt nạ elip bằng thao tác kéo hoặc nút **Tự chọn khuôn mặt** (`ai_detect_faces`). Chỉnh phơi sáng, tương phản, vùng sáng, vùng tối, nhiệt độ màu, sắc thái, độ bão hòa, độ rực màu (bảo vệ tông da), làm mịn da bảo toàn biên, độ nét, xóa phông nền bokeh, dùng bốn bảng màu, xem biểu đồ màu RGB, phóng to/thu nhỏ, so sánh Trước/Sau (`\`), chụp kết nối qua thư mục hot-folder, lưu/đặt tên/nhập-xuất JSON preset, hoàn tác và làm lại.
- Lưu tối đa 300 mẫu màu dưới dạng ảnh thu nhỏ và thống kê kênh màu trong IndexedDB. Hiệu ứng chuyển màu sử dụng thống kê RGB. Có thể xuất JPEG mẫu với hậu tố _FaceMau.
- Xuất hàng loạt chạy nền không khóa trình chỉnh sửa (tự nhường cho thao tác xem trước và hỗ trợ tạm dừng/tiếp tục), hỗ trợ JPEG (chọn chất lượng 85%–100%, mặc định 95%), PNG, TIFF và BMP, chọn thư mục đích hoặc thư mục PK-Foto cạnh ảnh gốc, đánh số trùng từ (2). Khi xuất, JPEG/PNG giữ metadata EXIF đã chuẩn hóa (đặt lại hướng ảnh về 1, cập nhật kích thước, bỏ thumbnail cũ) và nhúng hồ sơ sRGB ICC (JPEG/PNG/TIFF).
- Phục hồi ảnh đang chọn, thiết lập chỉnh sửa và hàng đợi khi mở lại. Giữ file nguồn tại vị trí cũ. Lịch sử hoàn tác chỉ có trong phiên hiện tại. Khi tiếp tục xuất, chọn lại thư mục đích nếu cần. Nếu ứng dụng bị dừng sau khi ghi file và trước khi lưu tiến độ, có thể xuất thêm một bản đánh số.
- Mặc định tiếng Anh, tùy chọn tiếng Việt. Khi thêm ngôn ngữ, cập nhật web/text.mjs, hai danh sách chọn ngôn ngữ và kiểm thử khóa dịch.

## Cấu trúc và dữ liệu

- web/ chứa trình chỉnh sửa, bộ lập lịch xem trước ưu tiên tương tác và giao diện kích hoạt. src-tauri/src/ quản lý lệnh native, quyền sử dụng, cập nhật, chẩn đoán phần cứng DXGI và đọc ảnh RAW qua WIC. src-tauri/photo-core/ chứa mã xử lý tệp, quản lý ICC/EXIF, lập cấu hình phần cứng và lõi quản lý vòng đời model AI.
- license-service/ chạy trên máy chủ riêng. Không đưa khóa bí mật, cơ sở dữ liệu hay quyền ghi R2 vào desktop.
- scripts/ tạo gói màu, cấu hình build, manifest và công cụ đo. Giữ lockfile trong Git. cdn/, artifacts/ và thư mục target được bỏ qua.
- Đường dẫn ảnh nằm trong photos.json ở thư mục dữ liệu cục bộ. WebView lưu ID, tên ảnh, thiết lập, preset và tiến độ. Xóa danh sách sẽ bỏ liên kết nguồn và hàng đợi, giữ ảnh gốc, preset và thư viện màu.

## Điều kiện phát hành

Workflow Desktop mặc định build Windows. Cần cấu hình PK_CDN, PK_LICENSE_URL, PK_PUBLIC_KEY và bí mật ký updater. Tăng đồng bộ phiên bản package.json, lockfile, Cargo.toml và tauri.conf.json. Xác nhận định danh tạm `app.pkfoto.desktop` trước khi phát hành (`--prepare-packs` tự đọc định danh trực tiếp từ `tauri.conf.json`).

Bộ cài NSIS gọi trình tải bộ màu và dọn dẹp cache/gói cũ không còn dùng sau khi xác minh hash, phần khởi động thử lại nếu cần. Bản release yêu cầu kết nối để kiểm tra cập nhật và key. Khi có bản mới, ứng dụng yêu cầu cài tại chỗ, dọn sạch thành phần thừa và khởi động lại. Không dùng bản thử với địa chỉ .invalid hoặc khóa ký tạm để phân phối.

Các chức năng AI, kết nối máy ảnh, đăng nhập đám mây và tương thích preset gốc đang chờ tích hợp. DLL và model của LK Magic không được đóng gói trong PK-Foto.
