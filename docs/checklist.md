# PK-Foto — Checklist chuyển đổi từ LK Magic

Cập nhật ngày 22/12/2026 cho PK-Foto 0.1.0. **Ưu tiên Windows x64**, macOS chuyển sang giai đoạn sau. Xem [README](../README.md) để chạy và đóng gói ứng dụng.

Mục đã tick hoàn thành trong phạm vi ghi trên dòng đó. Các bước kiểm thử trên máy thật và phát hành được theo dõi riêng.

## Nền tảng và quản lý mã nguồn

- [x] Ghi yêu cầu Windows trước trong [.agent](../.agent/README.md) và tách luồng phát hành Windows khỏi Mac.

- [x] Tách PK-Foto thành thư mục cùng cấp với LK Magic-WIN, có Git riêng và nhánh master.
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
- [x] Điều chỉnh phơi sáng, tương phản, vùng sáng, vùng tối, nhiệt độ màu, sắc thái, độ bão hòa và độ rực màu (bảo vệ tông da), kèm biểu đồ màu RGB và xem so sánh Trước/Sau.
- [x] Cung cấp bốn lựa chọn màu và nút đặt lại.
- [x] Lưu, đặt tên, áp dụng, xóa, nhập/xuất JSON preset (chuẩn hóa khóa tương thích) và sao chép thiết lập cho toàn bộ ảnh.
- [x] Chọn thư mục đích, tùy chọn chất lượng JPEG (85%/90%/95%/100%) và xuất nền không ghi đè.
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
- [x] Bổ sung bộ nhận diện vùng khuôn mặt/chân dung thuần Rust (`pk-photo-core::portrait`) kèm lệnh `ai_detect_faces`, làm mịn da bảo toàn biên, tăng độ nét, xóa phông bokeh ngoài mặt nạ elip, phóng to/thu nhỏ (`Fit`/`50%`/`100%`/`200%`) và chuẩn hóa preset JSON. Đã kiểm thử đơn vị Rust và JS.
- [ ] Tương thích định dạng preset nhị phân/cũ của LK Magic, đối chiếu kết quả ghép màu với engine gốc.

## Đối chiếu tính năng LK Magic

- [x] Quét riêng mã giải nén và bản đóng gói bằng rust-anything, ghi nhận khác biệt.
- [x] Chọn LK Magic Windows 3.12.10 đóng gói làm chuẩn. [Danh sách ban đầu](windows-inventory.md) gồm 372 tên IPC và 157 binding native.
- [ ] Kiểm tra các kênh động và xác minh hành vi trên LK Magic đang chạy.
- [x] Lập bảng kiểm kê DLL, model, ranh giới bản quyền và phương án thay thế Windows x64 / macOS ([kế hoạch thay thế engine](engine-migration-plan.md)).
- [ ] Xác minh pháp lý từng model/SDK thương mại (EDSDK, RAW) và chốt bộ model AI được phép phân phối.
- [x] Xây dựng bộ điều phối pipeline AI (`pk-photo-core::ai_pipeline`), lệnh Tauri (`ai_runtime_status`, `ai_detect_faces`, `ai_cancel_load`, `ai_invalidate_gpu`) và hiển thị telemetry runtime AI trong hộp thoại Phần cứng. Đã kiểm thử đơn vị lõi Rust.
- [x] Tích hợp chỉnh da, khuôn mặt và trang điểm bằng model AI thật (ONNX Runtime / DirectML): triển khai trọn bộ lõi thuần Rust (`pk-photo-core::retouch`) điều hướng bởi 4 model ONNX mã nguồn mở tải qua R2 (`UltraFace`, `PFLD 106`, `MODNet`, `BiSeNet 19 lớp`) gồm xóa mụn/khuyết điểm AI, tách tần số làm mịn & sáng da Studio, xóa quầng thâm/rãnh cười, tạo khối 3D, định hình khuôn mặt 6 trục + Liquify tự do, làm trắng răng, làm sáng mắt, son môi 5 tông, má hồng, chân mày và bóng tóc.
- [x] Tích hợp xử lý nền (matting AI), trang phục và các bộ lọc chuyên sâu: tách nền sợi tóc `MODNet` không viền halo (xóa phông bokeh, làm sạch phông nền trơn, thay nền ảnh thẻ Trắng/Xanh/Đỏ/Xám/Đen & ảnh nền tùy chọn), xóa nếp nhăn quần áo AI theo phân vùng `BiSeNet` (`cloth`) và 6 bộ lọc màu Studio (`Oxygen`, `Porcelain`, `Soft`, `Film`, `Vintage`, `Cinematic`).
- [x] Xây dựng mô-đun chụp kết nối máy ảnh (`pk-photo-core::camera`, `src-tauri/src/camera.rs`) hỗ trợ hot-folder tethered shooting ngay trên Windows/macOS cùng khung adapter cho Canon EDSDK / macOS ImageCaptureCore. Đã kiểm thử đơn vị lõi Rust.
- [ ] Tích hợp SDK máy ảnh thật (Canon EDSDK trên Windows, ImageCaptureCore/EDSDK trên macOS) và kiểm thử với thân máy thật.
- [x] Xác định kiến trúc ưu tiên cục bộ và ranh giới dịch vụ đám mây/đồng bộ ([đặc tả cloud-sync](cloud-sync-spec.md)), tách biệt hoàn toàn khỏi luồng cấp phép.
- [ ] Triển khai đăng nhập tài khoản và dịch vụ đám mây tùy chọn khi có phạm vi sản phẩm.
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
- [ ] Xác nhận Windows tải đúng từ R2 trên máy sạch, đo lượng tải và thử sai hash (đã có script QA `scripts/verify-windows-install.ps1`).
- [x] Hỗ trợ `--prepare-packs` cho macOS (`~/Library/Application Support/<identifier>`) kèm script `scripts/macos-prepare-packs.sh` dùng chung bộ xác minh và dọn cache với Windows.
- [ ] Kiểm thử tải gói khi cài đặt thật trên macOS.
- [x] Bổ sung cơ chế tách và đóng gói tài nguyên/model theo từng nền tảng (`assets-<target>.json` theo SHA-256 trong `scripts/stage.mjs` và `pk-photo-core::packs`). Đã kiểm thử đơn vị đóng gói và lõi Rust.
- [ ] Đóng gói model AI thật theo nền tảng khi tích hợp engine.
- [x] Viết công cụ kiểm tra và lập kế hoạch phát hành Cloudflare R2 (`scripts/publish-r2.mjs`) tự động loại `dev.json`, xác minh SHA-256, đặt `no-store` cho manifest và đẩy `latest.json` sau cùng. Đã kiểm thử đơn vị.
- [ ] Cấu hình domain HTTPS, bucket R2 thật và áp dụng chính sách không cache `latest.json`.
- [x] Biên dịch chéo NSIS x64 và tạo chữ ký updater thử nghiệm trên Linux. [Kích thước đo được](performance.md) là 2,37 MiB.
- [ ] Build MSVC, ký Authenticode và chạy thử cài đặt NSIS trên Windows x64 thật.
- [ ] Build, ký, notarize và cài thử DMG trên Mac Apple Silicon.
- [ ] Build, ký, notarize và cài thử DMG trên Mac Intel.
- [ ] Đo dung lượng bộ cài, lượng tải bổ sung và dung lượng sau cài trên từng nền tảng.
- [ ] Đưa tài nguyên và các bản phát hành lên R2, kiểm tra URL rồi công bố latest.json.

## Cập nhật bắt buộc

- [x] Ghi [đặc tả dọn dẹp sau cập nhật](../.agent/update-cleanup.md) yêu cầu mọi bản cập nhật dọn sạch file, gói/model cũ, file tạm và thư mục thừa, không làm phình dung lượng máy.
- [x] Kiểm tra phiên bản khi mở, khi trở lại giao diện/focus/thức dậy từ sleep (làm mới nền không ngắt xuất hàng loạt) và khi gia hạn phiên cấp phép (tối đa 15 phút).
- [x] Khóa giao diện khi có bản mới hoặc khi kiểm tra thất bại, cho phép thử lại.
- [x] Tích hợp Tauri Updater để xác minh chữ ký, cài tại chỗ và khởi động lại.
- [x] Cài đặt dọn dẹp tự động bộ nhớ đệm gói màu, model cũ, thư mục tạm `updates/` và thư mục rỗng (`pk-photo-core::cleanup`) sau khi xác minh gói hoạt động; không đi theo symlink/reparse point và giữ nguyên dữ liệu người dùng. Đã kiểm thử đơn vị lõi Rust và bổ sung bước kiểm tra trong `installer-smoke.ps1`.
- [x] Bổ sung công cụ kiểm tra điều kiện phát hành `scripts/release-preflight.mjs` (đồng bộ phiên bản, HTTPS sản phẩm, khóa ký updater, `.gitignore`, cảnh báo định danh tạm). Đã kiểm thử đơn vị.
- [ ] Tạo và sao lưu cặp khóa updater thật, cấu hình biến và secrets cho workflow.
- [x] Lưu cài đặt chỉnh ảnh, ảnh đang chọn và hàng đợi cục bộ, phục hồi khi mở lại nếu còn file nguồn.
- [ ] Xác minh khôi phục sau cập nhật thật, mất điện hoặc đầy dung lượng.
- [ ] Thử nâng cấp từ bản cũ trên Windows và hai kiến trúc Mac mà không gỡ ứng dụng, đối chiếu cây thư mục cài đặt và dữ liệu ứng dụng đảm bảo không còn file/thư mục thừa.
- [x] Kiểm thử đơn vị mất mạng, sai SHA-256, vượt giới hạn kích thước, tải gián đoạn và tự phục hồi cache hỏng không để lại file tạm (`pk-photo-core::packs`).
- [ ] Kiểm thử chữ ký updater sai, mất mạng và tải gián đoạn trong luồng nâng cấp thật trên Windows và macOS.

## Kiểm thử

- [x] Chạy 14 kiểm thử giao diện/màu/bộ lọc/chân dung/preset/lập lịch/gia hạn, 8 kiểm thử đóng gói/R2/preflight, 8 kiểm thử dịch vụ key, 26 kiểm thử lõi Rust (tên tiếng Việt, quyền ghi chỉ đọc, ICC/EXIF, tải gói & dọn cache, phần cứng, vòng đời/pipeline AI, nhận diện chân dung, camera tethered).
- [x] Chạy rust-anything diff trên safeName và stem với cầu nối thử nghiệm, khớp 272/272 ca.
- [x] Đo riêng bước ghi 24 JPEG, vòng lặp chỉnh màu 24 MP và độ trễ xem trước/xuất hợp tác (`tests/bench-preview.mjs`), xem [báo cáo](performance.md).
- [x] Kiểm tra giao diện, nhập hai ảnh, preset, xuất JPEG và khóa cập nhật trong Chromium với Tauri mô phỏng.
- [x] Chạy cargo check cho Windows x64 ở chế độ debug và release.
- [ ] Chạy kiểm tra native trên macOS. Lần kiểm tra chéo từ Linux dừng ở thư viện Objective-C.
- [x] Windows x64, 22/12/2026 – Chạy 14 kiểm thử chỉnh ảnh, 8 đóng gói, 8 dịch vụ key và 24 lõi Rust. Sửa thứ tự đóng SQLite trước khi xóa thư mục thử. Xác minh tên tiếng Việt, trùng tên và xuất bản sao đánh số khi file đích bị khóa độc quyền trên Windows (kiểm thử lõi với ảnh tổng hợp).
- [ ] Kiểm tra hộp thoại native, ảnh lớn, quyền ghi và hết dung lượng trong ứng dụng Windows.
- [ ] Đo CPU, RAM, GPU và tốc độ xuất hàng loạt trên Windows và macOS.

## Kích hoạt và thời hạn sử dụng

- [x] Ghi [đặc tả cấp phép và phương án tạo key](../.agent/licensing.md).
- [ ] Chốt thời điểm bắt đầu tính hạn, chính sách mất mạng và đổi máy.
- [x] Viết [dịch vụ Node.js và SQLite](licensing.md) tạo, tra cứu trạng thái, xác minh, gia hạn, thu hồi key, bật WAL, sao lưu trực tuyến `backup`, endpoint `/healthz` và tắt êm. Kiểm thử cục bộ.
- [x] Cung cấp bộ mẫu triển khai server cấp phép (`license-service/deploy/`: systemd hardened unit, Caddy TLS proxy ghi đè `X-Real-IP` và tắt log body, script sao lưu SQLite trực tuyến hàng ngày).
- [ ] Cấu hình HTTPS, sao lưu, bí mật vận hành và triển khai server thật.
- [x] Bổ sung màn hình kích hoạt bằng tiếng Anh và tiếng Việt trước khi dùng ứng dụng.
- [x] Ràng buộc một key với một thông tin xác thực Windows CNG, kiểm thử hai yêu cầu kích hoạt cạnh tranh, sao chép dữ liệu ứng dụng sang máy khác và cài lại không gia hạn trên SQLite.
- [ ] Xác minh trên hai máy Windows, chốt cách xử lý thiết bị không TPM và trường hợp mất thông tin xác thực.
- [x] Kiểm tra quyền sử dụng trong Rust và khóa thao tác khi hết hạn.
- [ ] Kiểm thử trên Windows theo các trường hợp trong đặc tả.
- [ ] Cài đặt và kiểm thử adapter cấp phép macOS.

## ONNX Windows x64

- [x] Chuyển UltraFace sang Rust, bỏ worker Python. Tauri debug cargo check đạt. Đã kiểm tra script tải riêng 3 DLL và model với SHA-256 khớp.
- [x] Benchmark Rust release CPU và DirectML trên RTX 2060, xác minh bằng profiler và PATH không có Python. Xem performance.md.
- [ ] Thử UI và bản cài thực tế, đo VRAM và chuyển CPU khi mất GPU, tích hợp bộ quản lý phiên, xác nhận quyền phân phối và phát hành gói qua R2.
- [x] 23/12/2026 – Rust tải nền UltraFace và PFLD sau khởi tạo, dùng 106 điểm mặt đầu để căn mặt nạ. DXGI kiểm tra ngân sách trước tải và thu hồi phiên nhàn rỗi. Đạt 25 kiểm thử Rust, 14 JS, cargo check Windows và benchmark hai provider trong performance.md.
- [ ] Thử thu hồi tự động sau 120 giây trong desktop, đo VRAM đỉnh, xử lý mặt nhỏ trên ảnh rộng và đánh giá sai số landmark trên tập có nhãn.
- [x] R2 pkfoto-staging (APAC) qua Wrangler --remote, scripts/r2-smoke.ps1. Gói màu 11.007 byte và dữ liệu ngẫu nhiên 16 MiB đều khớp SHA-256 và đã xóa trên R2. Một lượt -Benchmark gồm thời gian CLI, PUT 5,768 s, GET 5,103 s. Chưa đo từ ứng dụng.
- [x] Windows debug bỏ key tạm thời. Worker pkfoto-assets-staging và hai gói công khai trên R2. Test Rust staging_r2 đạt với cache trống, đọc lại, khôi phục gói màu hỏng, warm DirectML và kiểm tra 404/405. Lần cuối tải màu 501 ms và ZIP 16.308.420 byte 2,175 s, đọc cache ZIP 196 ms chưa gồm giải nén.
- [ ] Kiểm thử giao diện desktop và cài mới, tích hợp dịch vụ quản trị license trước khi phát hành. Model chưa phân phối qua Worker.
- [x] Windows debug – kiểm tra trực tiếp cửa sổ PK-Foto không hỏi key, hiện thanh tải runtime và trạng thái sẵn sàng. Worker staging đọc manifest R2, hỗ trợ Range. Kiểm thử Rust online giữ 4.210.661 byte, tải tiếp 12.097.759 byte trong 1,682 s, xác minh hash, cache, phục hồi màu lỗi, HTTP 404/405/416 và warm AI. Test manifest sai và 14 test JS đạt.
- [x] Windows debug – scripts/restart-download.ps1 đã đóng và mở lại PK-Foto với cache riêng, xác minh offset, SHA-256, dọn runtime cũ và .part lỗi thời, giữ file kiểm chứng. Lượt thử giữ 1.703.936 byte, tải tiếp 14.604.484 byte trong 1,746 s.
- [x] Worker staging hỗ trợ các mục models.face và models.landmark, chỉ tải khi gọi chọn mặt. node tests/model-stream.mjs chạy Worker tại localhost với R2 mô phỏng và hai model thật. Mỗi model được tải một lần và DirectML trả 106 điểm.
- [x] NSIS staging x64 tích hợp Download Manager. [GitHub Actions 51132182776](https://github.com/nguyenphiikhanh/pkfoto/actions/runs/51132182776) cài mới trên Windows Server 2025 với cache trống trong 6,167 giây. Bộ cài CI 5.283.225 byte. Xác minh SHA-256 gói màu 11.007 byte và runtime 16.308.420 byte, ba DLL và lần chạy lại không ghi đè cache.
- [x] Giới hạn hai model song song. Test model-stream với Worker loopback và hai model thật đạt đỉnh 2 kết nối, một lượt mỗi model và DirectML thành công.
- [ ] Xác minh cài mới Windows 10/11 trên bản release ký thật, giao diện tiếng Việt và tải model thật từ R2 sau khi có quyền phân phối.
- [x] Cải thiện skinSmooth hiện có bằng chọn da YCbCr, làm mịn chroma có hướng dẫn và bù luminance để giữ sắc độ sáng tối. Không đổi giao diện. Kiểm thử nhiễu da, tương phản vùng sáng tối, thứ tự màu và alpha đạt. Bộ edit 15/15.
- [ ] SkinSmooth vẫn là xử lý ảnh cổ điển. Chưa có Face Parsing hoặc model skin-retouch được cấp quyền thương mại. Cần đánh giá model hợp pháp và đối chiếu ảnh chân dung thật trước khi gọi là AI retouch.

## Kiểm tra R2 ngày 23/12/2026

- [x] [Sao lưu riêng và khôi phục](private-assets.md) 94 file LK Magic từ 13 gói trên pkfoto-models-private. SHA-256 của 94 file khớp bản gốc. Đã tải lại và kiểm tra hai ONNX. Không gắn bucket này vào Worker.
- [x] Kiểm tra ZIP runtime staging trùng bản cục bộ. Rust tải tiếp 11.950.303 byte trong 5,26 giây sau khi giữ 4.358.117 byte, phục hồi gói màu lỗi và warm DirectML với model cục bộ.

## P0 — Worker ONNX và workspace

- [x] Triển khai pkfoto-models-staging với binding riêng và danh sách hai SHA-256. Worker tài nguyên công khai không thay đổi. Kiểm tra token thiếu/sai 403 và đường dẫn kho lưu trữ 404.
- [x] Rust tải hai model thật qua Worker, tiếp tục từ 65.536 byte, xác minh SHA-256 và chạy DirectML trả 106 điểm trên dữ liệu thử. Xem [trình chạy staging](private-assets.md).
- [x] Thêm quản lý model trong Phần cứng, trạng thái từng model, tải phần còn thiếu và hiển thị tiến độ. Build debug Windows và kiểm thử giao diện mô phỏng EN/VI đạt.
- [x] Thử nạp trực tiếp 94 file LK Magic bằng ONNX Runtime từ Rust. 94 lỗi đọc Protobuf, ONNX đối chứng nạp thành công.
- [ ] Kiểm tra thao tác thực tế trên WebView Windows sạch, không có sẵn các ONNX.
- [ ] Xác định định dạng từ tài liệu hoặc SDK của nhà cung cấp trước khi tích hợp LK Magic. Chưa mở phân phối công khai.

## P0 — Kiểm thử ứng dụng và NSIS trên máy Windows hiện tại

- [x] WebView2 debug với cache trống, không dùng ONNX có sẵn. Tải hai model từ Phần cứng, xác minh SHA-256, đóng mở lại và xác nhận thời gian ghi cache không đổi.
- [x] NSIS staging 6.064.454 byte. Ba lượt cài riêng biệt 8.020, 8.252 và 7.100 ms. Kiểm tra bốn gói và dùng lại cache. Lượt cuối mở WebView đã cài khi không còn token, cả hai model báo đã xác minh. Đã gỡ bản thử.
- [x] Rust kiểm tra 94 file LK Magic, không nạp được trực tiếp bằng ONNX Runtime và không có bảng gốc FlatBuffers hợp lệ ở dạng tiêu chuẩn. Xem [phương án SDK](private-assets.md).
- [ ] Kiểm thử Windows sạch với bộ cài release có chữ ký và quyền tải model được cấp cho máy mới.

## P0 — Retouch GPU và quản lý cache ngày 23/12/2026

- [x] WebGL2 làm mịn và tăng nét theo mặt nạ, chia ô có vùng đệm, dự phòng CPU. [Đo GPU và DirectML](performance.md) trong WebView2 và Rust release. Kiểm tra ảnh gốc 910 × 1137 giữa preview và render bất đồng bộ đạt.
- [x] Phần cứng hiển thị dung lượng, mã SHA-256 rút gọn, trạng thái lỗi và nút xóa có xác nhận khi có quyền tải lại. Kiểm tra WebView xóa riêng UltraFace, chỉ tải lại một file rồi mở lại. Rust kiểm tra cache lỗi và giữ nguyên file ngoài danh sách.
- [x] NSIS debug 6.075.280 byte, cài trong 7,437 giây trên máy hiện tại, xác minh bốn gói. Mở lại không có token và gỡ staging thành công.
- [x] [Phương án SDK Windows và thư hỏi nhà cung cấp](lk-sdk.md). Chưa gửi thư.
- [ ] SDK có hợp đồng đầu vào, mẫu đối chứng và quyền sử dụng 94 file. Đánh giá chất lượng trên ảnh gốc độ phân giải cao và nhiều tông da.

## P1 — Bộ tính năng LK Magic bằng Rust + 4 model ONNX trên R2 (24/12/2026)

- [x] Tải, xác minh SHA-256 và đưa lên Cloudflare R2 (`pkfoto-staging` & `pkfoto-models-private`) cùng hai Worker (`pkfoto-assets-staging`, `pkfoto-models-staging`) đầy đủ 4 model mã nguồn mở: `face.onnx` (UltraFace, 1,21 MiB), `landmark.onnx` (PFLD 106, 5,51 MiB), `matting.onnx` (MODNet Apache-2.0, 24,69 MiB) và `parsing.onnx` (BiSeNet 19 lớp MIT, 50,15 MiB).
- [x] Kiểm thử tải trực tiếp cả 4 model từ R2 (`download::live_r2_four_models`) vào cache trống trong 12,90 giây (giới hạn 2 luồng tải song song, xác minh SHA-256 từng file và tái sử dụng cache lần 2) cùng bài kiểm thử stream loopback (`tests/model-stream.mjs`) và DirectML RTX 2060 (UltraFace 12,8 ms, PFLD 3,4 ms, MODNet 51,1 ms, BiSeNet 39,4 ms).
- [x] Xây dựng lõi chỉnh sửa chân dung Studio thuần Rust (`pk-photo-core::retouch`) + lệnh IPC nhị phân `ai_analyze_portrait`, `ai_retouch_frame`, `ai_set_custom_bg`, `ai_clear_analysis` và giao diện đầy đủ EN/VI (gồm thanh dọc 7 biểu tượng cam có mục Trang phục, công cụ Nắn bóp tay Liquify, bảng chọn tông son, thay nền Studio/Ảnh thẻ và quản lý 4 model R2 trong Phần cứng). Đạt 29/29 kiểm thử lõi Rust, 5/5 kiểm thử Tauri lib, 16/16 kiểm thử JS `edit.test.mjs`, 2/2 `models-ui.test.mjs`, 8/8 `installer.test.mjs` và xác minh ảnh thực tế trên `sample.jpg`.
