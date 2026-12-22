# PK-Foto — Checklist chuyển đổi từ LK Magic

Cập nhật ngày 22/12/2026 cho PK-Foto 0.1.0. **Ưu tiên Windows x64**, macOS chuyển sang giai đoạn sau. Xem [README](../README.md) để chạy và đóng gói ứng dụng.

Mục đã tick hoàn thành trong phạm vi ghi trên dòng đó. Các bước kiểm thử trên máy thật và phát hành được theo dõi riêng.

## Nền tảng và quản lý mã nguồn

- [x] Ghi yêu cầu Windows trước trong [.agent](../.agent/README.md) và tách luồng phát hành Windows khỏi Mac.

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
- [x] Thêm bộ đọc TIFF, BMP và đường đọc RAW qua codec WIC trên Windows.
- [ ] Kiểm thử RAW với file máy ảnh thật và các bộ codec Windows, kiểm tra hướng ảnh, độ sâu màu và độ phân giải (đã bổ sung đọc hướng EXIF và ICC từ WIC trong `raw.rs`).
- [x] Bổ sung chuyển đổi ICC về sRGB (`moxcms`), nhúng hồ sơ sRGB ICC cho JPEG/PNG/TIFF và giữ metadata EXIF đã chuẩn hóa (đặt lại hướng ảnh, cập nhật kích thước, bỏ thumbnail cũ) cho JPEG/PNG. Đã kiểm thử đơn vị lõi Rust.
- [ ] Kiểm chứng màu ICC (Adobe RGB, Display P3) và EXIF trên ảnh máy ảnh thật sau khi xuất trên Windows.
- [x] Cắt ảnh không phá hủy, mặt nạ elip và hoàn tác/làm lại tối đa 40 bước trong phiên.
- [x] Giữ tên gốc, tránh trùng bằng hậu tố (2), (3), tạo thư mục PK-Foto tại đích hoặc cạnh từng ảnh gốc.
- [x] Xuất JPEG, PNG, BMP và TIFF. Ghi file tạm rồi công bố file hoàn chỉnh, không ghi đè.
- [ ] So sánh lựa chọn xuất, quy tắc tên còn lại và chất lượng các định dạng với LK Magic trên Windows.
- [x] Khôi phục các tác vụ còn chờ sau khi tải lại, yêu cầu chọn lại thư mục đích. Đã thử với IPC mô phỏng.
- [x] Lưu, áp dụng và xóa tối đa 300 mẫu màu cục bộ. Ghép màu bằng thống kê RGB.
- [x] Xuất JPEG hiện tại với hậu tố _FaceMau, tránh trùng tên.
- [ ] Tương thích preset cũ, nhận diện khuôn mặt và đối chiếu kết quả ghép màu với engine gốc.

## Đối chiếu tính năng LK Magic

- [x] Quét riêng mã giải nén và bản đóng gói bằng rust-anything, ghi nhận khác biệt.
- [x] Chọn LK Magic Windows 3.12.10 đóng gói làm chuẩn. [Danh sách ban đầu](windows-inventory.md) gồm 372 tên IPC và 157 binding native.
- [ ] Kiểm tra các kênh động và xác minh hành vi trên LK Magic đang chạy.
- [ ] Kiểm kê model, SDK, quyền phân phối và phương án thay thế DLL Windows trên macOS.
- [ ] Tích hợp chỉnh da, khuôn mặt và trang điểm bằng AI.
- [ ] Tích hợp xử lý nền, trang phục và các bộ lọc còn thiếu.
- [ ] Tích hợp kết nối máy ảnh trên Windows và macOS.
- [ ] Hoàn thiện đăng nhập và dịch vụ đám mây tương ứng.
- [ ] So sánh kết quả trên cùng bộ ảnh và quy trình thao tác với bản LK Magic chuẩn.

## Hiệu năng AI và GPU trên Windows x64

- [x] Ghi [đặc tả tải model, quản lý bộ nhớ và đo độ mượt](../.agent/ai-performance.md).
- [x] Cài đặt nhận diện CPU, RAM, DXGI GPU (rời/tích hợp, ngân sách local/non-local, thứ tự ưu tiên hiệu năng cao) và lập cấu hình theo từng tác vụ (xem trước, chỉnh chân dung, tách nền, xuất hàng loạt), hiển thị trong hộp thoại Phần cứng. Đã kiểm thử đơn vị lõi Rust và `cargo check --tests` Windows x64.
- [ ] Xác minh nhận diện DXGI và cấu hình chọn được trên các cấu hình Windows thật (GPU tích hợp, laptop hai GPU, GPU rời).
- [x] Xây dựng lõi quản lý vòng đời model AI (`pk-photo-core::ai_runtime`): hợp nhất yêu cầu tải trùng (singleflight), tái sử dụng phiên và bể bộ đệm, tách cache đĩa khỏi GPU, giới hạn bộ nhớ và giải phóng LRU phiên nhàn rỗi không ảnh hưởng tác vụ đang chạy, phục hồi có giới hạn khi thiếu VRAM/mất GPU sang CPU. Đã kiểm thử đơn vị đa luồng với backend mô phỏng.
- [ ] Tích hợp runtime AI thật (ONNX Runtime / DirectML) tải và làm nóng model ở luồng nền, đo truyền CPU–GPU và tải lại thực tế trên Windows x64.
- [x] Ưu tiên bản xem trước mới nhất khi kéo thanh chỉnh, chuyển ảnh và xuất hàng loạt: hợp nhất bản xem trước theo mã phiên bản (`web/scheduler.mjs`), xuất hàng loạt chạy nền không khóa giao diện và nhường giữa các dải xử lý ảnh (`drawAsync`) cùng ưu tiên đọc ảnh trong Rust (`media.rs`), hỗ trợ tạm dừng/tiếp tục. Đã kiểm thử đơn vị JS và `cargo check --tests` Windows x64.
- [ ] Kiểm thử thiếu VRAM, mất GPU và chuyển sang CPU khi hỗ trợ trên phần cứng Windows thật, bảo toàn chỉnh sửa và hàng đợi.
- [ ] Đo lần tải đầu, lần dùng lại, độ trễ p95, khung hình bị bỏ, bộ nhớ đỉnh và tốc độ xuất trên các nhóm phần cứng Windows.
- [ ] Xác lập ngưỡng hiệu năng theo tính năng và cấu hình máy, đối chiếu chất lượng ảnh xuất và đo với LK Magic trên tác vụ tương đương.

## Bộ cài nhẹ và CDN R2

- [x] Cấu hình tối ưu kích thước bản Rust release và tải WebView2 khi cần trên Windows.
- [x] Viết workflow GitHub Actions cho Windows x64, Mac Apple Silicon và Mac Intel.
- [x] Tạo bộ màu có tên theo hash, tải ở lần mở đầu tiên, kiểm tra SHA-256 và lưu cache.
- [x] Viết script gom bộ cài, gói cập nhật và tạo latest.json. Đã thử với dữ liệu mô phỏng.
- [x] Thêm hook NSIS gọi --prepare-packs, xác minh bộ màu theo hash trong lúc cài và thử lại khi mở.
- [ ] Xác nhận Windows tải đúng từ R2 trên máy sạch, đo lượng tải và thử sai hash.
- [ ] Tải gói khi cài trên macOS.
- [ ] Tách model và tài nguyên lớn theo nền tảng khi tích hợp engine.
- [ ] Cấu hình domain HTTPS, bucket R2 và chính sách không cache latest.json.
- [x] Biên dịch chéo NSIS x64 và tạo chữ ký updater thử nghiệm trên Linux. [Kích thước đo được](performance.md) là 2,37 MiB.
- [ ] Build MSVC, ký Authenticode và chạy thử cài đặt NSIS trên Windows x64 thật.
- [ ] Build, ký, notarize và cài thử DMG trên Mac Apple Silicon.
- [ ] Build, ký, notarize và cài thử DMG trên Mac Intel.
- [ ] Đo dung lượng bộ cài, lượng tải bổ sung và dung lượng sau cài trên từng nền tảng.
- [ ] Đưa tài nguyên và các bản phát hành lên R2, kiểm tra URL rồi công bố latest.json.

## Cập nhật bắt buộc

- [x] Ghi [đặc tả dọn dẹp sau cập nhật](../.agent/update-cleanup.md) yêu cầu mọi bản cập nhật dọn sạch file, gói/model cũ, file tạm và thư mục thừa, không làm phình dung lượng máy.
- [x] Kiểm tra phiên bản khi mở, khi trở lại giao diện và khi gia hạn phiên cấp phép (tối đa 15 phút).
- [x] Khóa giao diện khi có bản mới hoặc khi kiểm tra thất bại, cho phép thử lại.
- [x] Tích hợp Tauri Updater để xác minh chữ ký, cài tại chỗ và khởi động lại.
- [x] Cài đặt dọn dẹp tự động bộ nhớ đệm gói màu, model cũ, thư mục tạm `updates/` và thư mục rỗng (`pk-photo-core::cleanup`) sau khi xác minh gói hoạt động; không đi theo symlink/reparse point và giữ nguyên dữ liệu người dùng. Đã kiểm thử đơn vị lõi Rust và bổ sung bước kiểm tra trong `installer-smoke.ps1`.
- [ ] Tạo và sao lưu cặp khóa updater, cấu hình biến và secrets cho workflow.
- [x] Lưu cài đặt chỉnh ảnh, ảnh đang chọn và hàng đợi cục bộ, phục hồi khi mở lại nếu còn file nguồn.
- [ ] Xác minh khôi phục sau cập nhật thật, mất điện hoặc đầy dung lượng.
- [ ] Thử nâng cấp từ bản cũ trên Windows và hai kiến trúc Mac mà không gỡ ứng dụng, đối chiếu cây thư mục cài đặt và dữ liệu ứng dụng đảm bảo không còn file/thư mục thừa.
- [ ] Kiểm thử mất mạng, chữ ký sai, tải gián đoạn và cache hỏng.

## Kiểm thử

- [x] Chạy 10 kiểm thử giao diện/màu/lập lịch, 5 kiểm thử đóng gói, 6 kiểm thử dịch vụ key, 17 kiểm thử lõi Rust.
- [x] Chạy rust-anything diff trên safeName và stem với cầu nối thử nghiệm, khớp 272/272 ca.
- [x] Đo riêng bước ghi 24 JPEG và vòng lặp chỉnh màu 24 MP, xem [báo cáo](performance.md).
- [x] Kiểm tra giao diện, nhập hai ảnh, preset, xuất JPEG và khóa cập nhật trong Chromium với Tauri mô phỏng.
- [x] Chạy cargo check cho Windows x64 ở chế độ debug và release.
- [ ] Chạy kiểm tra native trên macOS. Lần kiểm tra chéo từ Linux dừng ở thư viện Objective-C.
- [ ] Kiểm tra hộp thoại native, ảnh lớn, tên tiếng Việt, trùng tên, quyền ghi và hết dung lượng.
- [ ] Đo CPU, RAM, GPU và tốc độ xuất hàng loạt trên Windows và macOS.

## Kích hoạt và thời hạn sử dụng

- [x] Ghi [đặc tả cấp phép và phương án tạo key](../.agent/licensing.md).
- [ ] Chốt thời điểm bắt đầu tính hạn, chính sách mất mạng và đổi máy.
- [x] Viết [dịch vụ Node.js và SQLite](licensing.md) tạo, xác minh, gia hạn và thu hồi key. Kiểm thử cục bộ.
- [ ] Cấu hình HTTPS, sao lưu, bí mật vận hành và triển khai server thật.
- [x] Bổ sung màn hình kích hoạt bằng tiếng Anh và tiếng Việt trước khi dùng ứng dụng.
- [x] Ràng buộc một key với một thông tin xác thực Windows CNG, kiểm thử hai yêu cầu kích hoạt cạnh tranh trên SQLite.
- [ ] Xác minh trên hai máy Windows, chốt cách xử lý thiết bị không TPM và trường hợp mất thông tin xác thực.
- [x] Kiểm tra quyền sử dụng trong Rust và khóa thao tác khi hết hạn.
- [ ] Kiểm thử trên Windows theo các trường hợp trong đặc tả.
- [ ] Cài đặt và kiểm thử adapter cấp phép macOS.
