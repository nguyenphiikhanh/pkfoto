# Tích hợp SDK ảnh cho PK-Foto Windows x64

## Kết quả rà soát

94 file model_* trong LK Magic-WIN còn nguyên chữ ký và dung lượng. Bài thử Rust ghi nhận 94 lỗi Protobuf và không có file nào mang cấu trúc đầu của FlatBuffers thông thường. Chưa xác định định dạng bên trong. Tham chiếu ở đây là metadata phiên bản Windows của DLL trong thư mục cài đặt, không dùng mã trích xuất từ app.asar.

| File | CompanyName | FileVersion |
|---|---|---|
| aipic.dll | Baidu.com, Inc. | 3,12,5,20 |
| juno_ai_engine.dll | Baidu.com, Inc. | 3,12,5,2 |

Thông tin nhà sản xuất chưa chứng minh hai DLL đó có giao diện công khai hoặc có thể dùng với 94 file. [Baidu Netdisk Open Platform](https://yun.baidu.com/union) giới thiệu hợp tác quy trình ảnh và chỉnh sửa. Chưa tìm thấy bộ SDK desktop công khai kèm header tương ứng. [API sửa ảnh Baidu](https://ai.baidu.com/ai-doc/IMAGEPROCESS/3mp3t14aw) là dịch vụ trực tuyến có thông báo ngừng cập nhật. Không chọn làm đường tích hợp model cục bộ.

## Phương án tích hợp

1. Đề nghị nhà cung cấp LK Magic xác nhận chủ sở hữu định dạng và phiên bản SDK tương thích. Xin gói Windows x64, tài liệu vòng đời, mẫu C/C++, một file mẫu có kết quả chuẩn, danh mục tính năng và điều kiện phân phối R2. Không gửi file của kho riêng.
2. Nếu có SDK C chính thức, sinh binding Rust từ header đúng phiên bản. Với SDK C++ thuần, viết lớp C mỏng bắt ngoại lệ và dùng hàm giải phóng của SDK. Chạy thử bằng tiến trình riêng để sự cố DLL không làm mất phiên sửa ảnh. Không phỏng đoán chữ ký hàm.
3. Đầu vào thử gồm ảnh RGBA8, kích thước, stride và không gian màu do SDK quy định. Kiểm tra trước giới hạn kích thước, hàng ảnh, alpha, hướng ảnh và cách trả bộ nhớ. So một tính năng trên cùng ảnh với kết quả chuẩn. Kiểm tra lặp, hủy, giải phóng VRAM, GPU không khả dụng và lỗi thiếu file.
4. Chỉ sau khi SDK đọc được dữ liệu mẫu, thử từng ID trên bản sao riêng, ghi rõ ID, hash, tính năng, phiên bản và kết quả. Nếu nhà cung cấp chỉ hỗ trợ xuất ONNX, dùng engine hiện tại với hợp đồng tensor và chuẩn hóa do họ cung cấp.

## Thư hỏi kỹ thuật bằng tiếng Trung, chưa gửi

您好！我们正在评估 Windows x64 本地人像修图方案，希望确认贵方是否提供可用于 Rust 桌面应用的离线 SDK。现有安装目录包含 aipic.dll（3.12.5.20）、juno_ai_engine.dll（3.12.5.2）及 94 个 model_* 文件。请问这些文件是否有正式支持的 SDK 或 ONNX 导出工具？能否提供兼容版本说明、C/C++ 头文件、示例工程、模型功能清单、GPU 要求、测试图片和参考输出？我们还希望了解商业授权以及通过私有 Cloudflare R2 分发模型和运行库的条件。谢谢！
