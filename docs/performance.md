# PK-Foto và LK Magic trên Windows

Đo ngày 22/12/2026. Bản thử PK-Foto 0.1.0 ưu tiên Windows x64. Môi trường đo là Linux, Node.js 22.23.2, Rust 1.100.1 và rust-anything 6.3.0. Chưa có số đo tổng thể từ hai ứng dụng chạy trên Windows.

## Kết luận cho người dùng

PK-Foto có bộ cài nhỏ. Riêng bước ghi kết quả JPEG trong phép thử dưới đây mất thêm khoảng 78 ms cho 24 ảnh. Chưa có cơ sở kết luận ứng dụng nào mở nhanh hơn, dùng ít RAM hơn hay xử lý AI nhanh hơn. Hai bản hiện có phạm vi tính năng khác nhau.

### So sánh trực tiếp một bước xuất file

Dùng [chương trình so sánh](../scripts/compare-publish.mjs) với module `out/main/lk-export-subfolder-v1.cjs` từ [bản Windows gốc](windows-inventory.md) và hàm Rust `pk_photo_core::publish`. Mỗi lần ghi 24 bản JPEG tên tiếng Việt vào thư mục trống. Một ảnh 1500 × 1000, 1.054.256 byte, được dùng lại để giữ lượng dữ liệu cố định. Tổng 25.302.144 byte mỗi lô. Đã so từng byte của 24 file sau mỗi lượt.

| Thời gian mỗi lô | LK Magic | PK-Foto |
| --- | ---: | ---: |
| Trung vị 8 lượt | 95,09 ms | 172,66 ms |
| Thấp nhất | 83,18 ms | 164,60 ms |
| Cao nhất | 117,36 ms | 255,47 ms |

PK-Foto mất **1,82 lần** thời gian ở bước đo này. Đã bỏ hai lượt khởi động và đảo thứ tự chạy hai bên qua từng lượt. LK đọc file có sẵn từ vùng tạm, sao chép và cập nhật nhật ký. PK-Foto nhận JPEG đã mã hóa trong RAM, ghi file tạm, gọi `sync_all` cho từng ảnh rồi đưa vào tên đích mà không ghi đè. Mỗi bên bắt đầu từ đầu vào tự nhiên của bước cuối. Phép thử loại trừ phần tạo vùng tạm của LK, xử lý ảnh, mã hóa, đối thoại người dùng, IPC và lưu hàng đợi trong WebView. Hệ thống file, bộ nhớ đệm và cơ chế đồng bộ khác nhau có thể tác động lớn. Chưa tách riêng nguyên nhân chênh lệch.

Chạy từ thư mục PK-Foto trên Windows với một ảnh JPEG mẫu. Script kiểm tra hash của riêng module đã rà soát trước khi nạp và chỉ ghi ảnh thử vào thư mục tạm.

```powershell
cargo build --locked --release --manifest-path src-tauri/photo-core/Cargo.toml --example publish
node scripts/compare-publish.mjs "../LK Magic-WIN/resources/app.asar" "C:/Samples/photo.jpg" "src-tauri/photo-core/target/release/examples/publish.exe"
```

Ảnh thử ban đầu được tạo với Python 3.12 và Pillow, bằng `Image.frombytes("RGB", (1500, 1000), random.Random(21).randbytes(4500000)).save("sample.jpg", quality=82)`. Kích thước có thể khác giữa các phiên bản JPEG encoder.

### Đối chiếu bằng rust-anything

Tách các hàm portableBasename, stem, safeName từ module gốc vào thư mục thử tạm. Chạy analyze, bridge với N-API, refresh, record với so sánh thông báo lỗi, build, diff và bench với thời gian tối thiểu 600 ms mỗi bên. Cầu nối thử nghiệm xử lý quy tắc ép kiểu JavaScript cho đầu vào ngoài kiểu chuỗi. Bản desktop gọi [hàm Rust](../src-tauri/photo-core/src/names.rs) trực tiếp với chuỗi bên trong lệnh xuất.

- Lượt đầu khớp 242/272 ca. 30 ca còn lại liên quan đầu vào không phải chuỗi.
- Sau khi bổ sung chuyển kiểu ở cầu nối thử nghiệm, 272/272 ca khớp, gồm 30 ca báo lỗi. Phạm vi chỉ gồm hai hàm.

| Hàm | JS gốc | Phần Rust riêng theo công cụ | Rust qua N-API |
| --- | ---: | ---: | ---: |
| safeName | 2.027 ns | 34 ns | 3.273 ns |
| stem | 253 ns | 48 ns | 1.116 ns |

N-API dùng cho phép thử có chi phí lớn hơn phần xử lý tên file. Phép đo này không đại diện cho Tauri IPC hoặc tốc độ chỉnh ảnh. Không đóng gói N-API trong PK-Foto.

### Đo tối ưu nội bộ PK-Foto

So với PK-Foto tại commit `ff26e12`. Chạy `node tests/bench-adjust.mjs` trên ảnh RGBA tổng hợp 6000 × 4000, bảng màu ấm, phơi sáng +15, tương phản +12. Bỏ hai lượt đầu và lấy trung vị bảy lượt, đảo thứ tự hai phiên bản. Kết quả điểm ảnh khớp từng byte ở cả hai cấu hình.

| Độ bão hòa | PK-Foto trước | PK-Foto mới | Tỷ lệ thời gian cũ / mới |
| --- | ---: | ---: | ---: |
| Giữ nguyên | 765,29 ms | 80,69 ms | 9,48× |
| +30 | 903,76 ms | 872,42 ms | 1,04× |

Khi không đổi độ bão hòa, mỗi kênh có thể dùng bảng tra 256 giá trị. Khi đổi độ bão hòa, mỗi điểm ảnh cần phối hợp ba kênh. Phép thử chỉ đo vòng lặp xử lý màu. Mốc 9,48× chỉ so với PK-Foto cũ.

### Dung lượng

- NSIS x64 thử nghiệm có 2.481.988 byte (2,37 MiB), tệp thực thi 6.052.352 byte, WebView2Loader.dll 160.880 byte và bộ màu tải riêng 11.007 byte. Chưa đo lượt tải WebView2 nếu máy thiếu runtime. Bản thử dùng GNU cross-build, địa chỉ .invalid và khóa updater tạm, chưa ký Authenticode. Không dùng để phân phối.
- Workspace gốc có khoảng 2,49 GiB dữ liệu ứng dụng khi loại thư mục giải nén, báo cáo, CDN thử và metadata workspace. Riêng 94 file model chiếm 1.117.351.984 byte. Không có bộ cài gốc tương ứng và PK-Foto chưa tích hợp các model này. Không lấy dung lượng thư mục gốc chia cho bộ cài mới để tính phần trăm tiết kiệm.

### Cách kiểm thử trên Windows x64

1. Dùng cùng máy, phiên bản driver, nguồn điện, SSD và bộ 30 ảnh JPEG 24 MP. Ghi lại cấu hình và phiên bản ứng dụng. Chạy từng ứng dụng riêng, không bật AI. Cài và kích hoạt trước. Đo lần mở đầu và các lần mở sau riêng biệt.
2. Chạy [script lấy mẫu](../scripts/measure-windows.ps1) trên máy Windows với PID thực tế khi để yên, khi đổi ảnh và khi xuất. Ví dụ `./scripts/measure-windows.ps1 -RootProcessId 1234 -Seconds 60 -Csv pk-export.csv`. Nếu engine gốc chạy độc lập, truyền thêm PID của engine. Script chưa chạy thử trên Windows.
3. Script lấy mẫu theo cây tiến trình, ghi CPU theo tổng công suất máy, RAM riêng đang thường trú và mức cao nhất của một engine GPU trong một tiến trình. Cột GPU trống khi không có số liệu. Giá trị này không phải tổng GPU toàn máy.
4. Đo thời gian từ nhấn Xuất đến khi file cuối cùng sẵn sàng. Dùng cùng cỡ ảnh, chất lượng JPEG và ổ đĩa. Kiểm tra số lượng, kích thước và màu đầu ra. Chạy ít nhất năm lượt, đảo thứ tự và báo trung vị. Tách riêng kiểm thử RAW và từng tính năng AI sau khi đạt tương đương.

## UltraFace Windows x64, 23/12/2026

Rust release, RTX 2060, ORT DirectML 1.24.4, UltraFace RFB 320. PATH chỉ có Windows và System32. Dùng photo-retouching-DCdMoL-2.jpg trong assets tham chiếu, chuẩn bị RGBA 640 × 480 trước khi đo. Mỗi backend chạy trong tiến trình riêng. Sau lần đầu và 5 lượt làm nóng, đo 100 lần cùng ảnh, gồm thu nhỏ 320 × 240, chuẩn hóa, suy luận và lọc hộp trùng. Không gồm đọc JPEG, WebView, IPC hoặc xuất ảnh. Khởi tạo gồm kiểm tra hash, nạp runtime và tạo phiên. Profile riêng xác nhận CPUExecutionProvider và DmlExecutionProvider.

| Backend | Khởi tạo | Lần đầu | Trung vị | p95 |
|---|---:|---:|---:|---:|
| CPU | 94,36 ms | 10,66 ms | 10,08 ms | 11,34 ms |
| DirectML | 959,72 ms | 8,93 ms | 6,35 ms | 7,02 ms |

Điểm mặt đầu tiên 0,75946 trên cả hai, sai lệch tọa độ chuẩn hóa dưới 0,000001. Ảnh trống trả về 0 mặt. Đây là thời gian toàn hàm detect trên một ảnh, chưa đo riêng kernel, VRAM hoặc độ chính xác trên tập ảnh.

## UltraFace và PFLD 106, Windows 23/12/2026

Đo bản release trên RTX 2060 6 GiB với [ảnh mẫu](https://github.com/ageitgey/face_recognition/blob/master/examples/obama.jpg) giữ tỷ lệ 512 × 640. Mỗi backend có một luồng khởi tạo, làm nóng cả hai model rồi chờ hoàn tất trước khi đo. Sau ảnh thật đầu tiên và 5 lượt bổ sung, đo 100 lần. Profile riêng xác nhận provider cho từng model. Lần chạy cuối như sau.

| Thời gian (ms) | CPU | DirectML |
|---|---:|---:|
| Tạo phiên và làm nóng | 105,31 | 1668,27 |
| Ảnh đầu sau làm nóng | 17,45 | 11,54 |
| Phát hiện và 106 điểm, trung vị | 16,45 | 11,10 |
| Phát hiện và 106 điểm, p95 | 20,86 | 13,98 |
| Riêng 106 điểm, trung vị | 4,38 | 2,11 |

DXGI local của tiến trình đo 0 trước tải, 84.049.920 byte sau làm nóng và sau lô, 0 sau drop. Chưa lấy mẫu đỉnh. Chưa đo WebView, IPC, thời gian chờ khi bấm sớm hay chất lượng điểm theo nhãn chuẩn. UltraFace bỏ sót mặt trên banner photo-retouching-DCdMoL-2.jpg giữ tỷ lệ 640 × 159. Phép đo trước ép ảnh về 640 × 480 nên không so sánh trực tiếp.

## Retouch trên Windows ngày 23/12/2026

WebView2 debug, ANGLE Direct3D 11, NVIDIA RTX 2060. Ảnh sample.jpg 910 × 1137 được co giãn để đo tải tính toán. Phép đo trên bộ đệm RGBA gồm upload, lọc, đọc lại và chép kết quả. Không gồm phát hiện mặt, vẽ canvas, đọc RAW hay mã hóa JPEG. Làm mịn 75, tăng nét 15, mặt nạ lấy từ kết quả phát hiện của examples/face.rs. Tổng hợp hai lần chạy có cùng shader cuối, bỏ lần đầu của mỗi kích thước.

| Kích thước | Số lượt | CPU trung vị | GPU trung vị | Biên độ GPU | Tỉ lệ |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1200 × 1500 | 18 | 125,85 ms | 6,9 ms | 6,2–13,3 ms | 18,24× |
| 4000 × 6000 | 6 | 1490,05 ms | 155,6 ms | 87,2–198 ms | 9,58× |

Lần đầu ở 1,8 MP mất 125,8–131,7 ms. 24 MP có 7 giá trị kênh lệch trên 1 mức, lớn nhất 3/255. Bài 2111 × 2077 kiểm tra chia ô, không dùng mặt nạ và chia đôi ảnh, chênh lệch lớn nhất 3/255. Ở độ phân giải gốc, phát hiện 106 điểm và kiểm tra hai đường render cho kết quả RGBA giống nhau. Chưa đo chất lượng trên bộ ảnh nhiều tông da. Shader sử dụng ba texture 2048 × 2048 RGBA8, tổng dung lượng nội dung 48 MiB, lên lịch giải phóng khi không dùng trong 60 giây. Còn cần bộ đệm đầu ra trên RAM. Tự dùng CPU khi có xóa phông, dưới 65.536 pixel, trên 64 triệu pixel hoặc WebGL2 không khả dụng.

Rust release, 512 × 640, 100 lượt sau 5 lượt làm nóng. CPU 16,66 ms trung vị và 17,50 ms p95 cho phát hiện mặt cộng landmark. DirectML 10,25 ms và 11,78 ms. Riêng landmark 1,91 ms trung vị trên GPU. Khởi tạo và làm nóng DirectML 1,65 giây, CPU 110 ms. DXGI báo 84.049.920 byte bộ nhớ cục bộ trong tiến trình đo DirectML sau khi làm nóng, về 0 sau khi giải phóng. Không cộng số liệu này với WebView2 để suy ra VRAM toàn ứng dụng.

Chạy lại từ gốc dự án sau khi chuẩn bị sample.jpg và các ONNX trong artifacts/ai

```powershell
cargo build --offline --locked --manifest-path src-tauri/Cargo.toml
pwsh -NoProfile -File scripts/retouch-webview.ps1
cargo run --release --locked --offline --manifest-path src-tauri/photo-core/Cargo.toml --example face -- artifacts/ai/sample.jpg gpu
cargo run --release --locked --offline --manifest-path src-tauri/photo-core/Cargo.toml --example face -- artifacts/ai/sample.jpg cpu
```
