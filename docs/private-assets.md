# Sao lưu và khôi phục model riêng tư

Chạy từ thư mục gốc PK-Foto trên Windows với Node.js, tar.exe và Wrangler đã đăng nhập đúng tài khoản Cloudflare. Đặt WRANGLER_JS trỏ đến file bin/wrangler.js của Wrangler. Ví dụ với bản cài cục bộ trong node_modules

```powershell
$env:WRANGLER_JS = (Resolve-Path node_modules/wrangler/bin/wrangler.js).Path
node scripts/private-assets.mjs backup
Get-FileHash artifacts/private/inventory.json
```

Lệnh backup kiểm tra r2.dev và tên miền của pkfoto-models-private, đọc 94 file model_* từ thư mục LK Magic-WIN cùng cấp với PK-Foto và kiểm tra hai ONNX trong artifacts/ai. Chạy tối đa bốn tác vụ cùng lúc. Mỗi đối tượng được tải lại và đối chiếu SHA-256 trước khi công bố danh mục trong bucket riêng. Lưu mã SHA-256 của danh mục để dùng khi khôi phục trên máy khác. Chỉ dùng danh mục đã xác minh. Nếu bị ngắt, chạy lại backup sẽ gửi lại cả các gói đã có.

```powershell
node scripts/private-assets.mjs restore
node scripts/private-assets.mjs restore-lk <sha256>
node scripts/private-assets.mjs runtime
```

Thay <sha256> bằng 64 chữ số hex viết thường từ tên đối tượng inventory trên R2. restore lấy hai ONNX vào artifacts/ai, giữ nguyên file có sẵn và báo lỗi nếu hash khác. restore-lk giải nén vào thư mục mới artifacts/private/restored-<sha256> sau khi kiểm tra gói và từng file. runtime chỉ đối chiếu gói ZIP trên pkfoto-staging với artifacts/pkfoto-runtime.zip.

Giữ bucket riêng tách khỏi Worker staging và bộ cài. Không đưa thông tin đăng nhập Wrangler vào ứng dụng. Các file LK Magic chỉ dùng để lưu trữ. Quyền phân phối model cho khách hàng vẫn cần được xác minh.

## Bản sao đã xác minh ngày 23/12/2026

Danh mục gồm 13 gói tar chứa 94 file (1.117.351.984 byte trước đóng gói) và hai đối tượng ONNX độc lập. Lệnh khôi phục LK Magic cho bản này

```powershell
node scripts/private-assets.mjs restore-lk 73e2703812a0fec0fbe1ce0e3ae7fb1bcc0bc56374acc4bb3184d780378e42aa
```

## Worker nội bộ cho ONNX

Worker pkfoto-models-staging có binding WEIGHTS tới bucket riêng. Worker chỉ phục vụ hai đường dẫn /pkfoto/<sha256>.onnx trong danh sách cố định, yêu cầu Bearer token và tắt cache công khai. Binding R2 của Worker có quyền trên cả bucket, vì vậy không mở rộng bộ định tuyến để nhận khóa tùy ý. Worker pkfoto-assets-staging vẫn tách biệt.

Từ thư mục pkfoto trên máy Windows đã cấu hình, chạy

```powershell
cargo build --locked --manifest-path src-tauri/Cargo.toml
./scripts/models-staging.ps1
```

Mở **Phần cứng → Model AI chân dung**. Khi đã có hai file hợp lệ trong artifacts/ai, nút tải sẽ ẩn. Để kiểm tra tải thật mà không thay đổi các file này, dùng thư mục tạm của bài kiểm thử

```powershell
./scripts/models-staging.ps1 -Test
```

Token staging là bí mật dùng chung cho triển khai nội bộ. Bản cục bộ artifacts/private/models.dpapi gắn với tài khoản Windows hiện tại. Trình chạy giải mã vào biến môi trường PK_MODEL_TOKEN của tiến trình, khôi phục môi trường sau khi kết thúc. Không đóng gói bí mật hoặc truyền cho khách hàng. Khi đổi token, cập nhật secret MODEL_TOKEN của Worker và bản DPAPI cùng lúc.

Kiểm tra lại khả năng nạp 94 file gốc bằng Rust trên máy có LK Magic-WIN và runtime đã xác minh

```powershell
cargo test --offline --manifest-path src-tauri/photo-core/Cargo.toml --lib probe_lk_models -- --ignored --nocapture
```

## Kiểm thử trực tiếp trên Windows

Bản debug chạy kịch bản tự động trong WebView khi có cả PK_MODEL_UI_TEST và UUID hợp lệ trong PK_QA_RUN. Mỗi lượt dùng cache tạm riêng và bỏ qua thư mục model có sẵn. Các lệnh dưới đây sử dụng token DPAPI và inventory.json của máy staging.

```powershell
pwsh -NoProfile -File scripts/models-webview.ps1
node node_modules/@tauri-apps/cli/tauri.js build --debug --bundles nsis --config src-tauri/staging.json
pwsh -NoProfile -File scripts/models-nsis-test.ps1
```

Bài test NSIS cài vào thư mục tạm khi chưa có PK-Foto Staging, kiểm tra hash bốn gói, chạy lại bước chuẩn bị, mở ứng dụng sau khi bỏ token rồi gỡ bản thử. Thư mục QA được in ra để kiểm tra log và dọn sau khi chạy.

Để cài staging có tải hai ONNX, chạy `./scripts/models-staging.ps1 -Install` trên máy đã cấp token. Khi chạy EXE trực tiếp mà không có PK_MODEL_TOKEN và không có model công khai trong manifest, bộ cài chỉ tải màu và runtime. Không nhúng token vào bộ cài. Cần cơ chế cấp quyền riêng trước khi phát hành ra ngoài.

## Khả năng sử dụng LK Magic từ Rust

Cả 94 file có cùng bốn byte đầu A8 B7 13 E8. Rust không nạp được dưới dạng ONNX. Khi đọc như FlatBuffers thông thường, vị trí bảng gốc nằm ngoài file trong cả 94 trường hợp. Không suy ra định dạng bên trong từ chữ ký này. Tham khảo [schema MNN](https://github.com/alibaba/MNN/blob/master/schema/default/MNN.fbs) và [cấu trúc FlatBuffers](https://flatbuffers.dev/internals/).

Máy có aipic.dll và juno_ai_engine.dll ghi Baidu.com, Inc. trong metadata. Chưa thấy tài liệu API hay header SDK cho hai thư viện này trong bản cài. Ưu tiên xin SDK Windows x64 hỗ trợ đúng phiên bản dữ liệu, kèm quyền triển khai, ánh xạ model sang tính năng, quy cách đầu vào và quản lý bộ nhớ. Nếu có API C chính thức, thử một tính năng qua Rust FFI trong tiến trình tách biệt, đối chiếu ảnh chuẩn và đo VRAM trước khi mở rộng. Nếu có bản xuất ONNX chính thức, ưu tiên engine hiện có. Chưa triển khai gọi DLL của LK Magic.
