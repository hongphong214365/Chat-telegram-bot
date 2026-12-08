# Bot trò chuyện Telegram

Bot dùng trực tiếp HTTP Bot API của Telegram để nhận tin nhắn bằng long polling hoặc webhook có kiểm tra mã bí mật. Bot gọi các nhà cung cấp AI bằng `reqwest`, không dùng SDK Telegram.

## Cấu trúc mã nguồn

- `src/main.rs`: khởi động tiến trình.
- `src/config.rs`: đọc biến môi trường và cấu hình nhà cung cấp AI.
- `src/core/`: điều phối bot, Telegram API, nhà cung cấp AI, hội thoại, chế độ và bản tóm tắt đã mã hóa.
- `src/storage/`: truy cập Backblaze B2 và Cloudflare D1.
- `src/moderation/`: mô-đun tùy chọn để báo cáo tin nhắn có nội dung tục tĩu; không tự xử phạt.
- `src/points/`: mô-đun tùy chọn quản lý hạn mức trả lời và thưởng mời thành viên.

## Chạy trên máy cá nhân

1. Cài Rust theo phiên bản khai báo trong `Cargo.toml`.
2. Sao chép `.env.example` thành `.env`.
3. Điền `TELEGRAM_BOT_TOKEN`, `TELEGRAM_BOT_USERNAME` và khóa API của ít nhất một nhà cung cấp AI. Có thể điền nhiều khóa bằng cách phân cách bằng dấu phẩy.
4. Chạy `cargo run --release`.

Mặc định `MODE=polling`, phù hợp chạy trên máy tính hoặc điện thoại có môi trường chạy Rust. Để chạy trên máy chủ HTTP, đặt `MODE=webhook` và cấu hình `TELEGRAM_WEBHOOK_SECRET`. Xem [DEPLOY.md](DEPLOY.md) để làm theo hướng dẫn triển khai Render, đăng ký webhook và chuẩn bị máy chủ dự phòng.

Bot thử các nhà cung cấp chính theo thứ tự Google AI Studio, GroqCloud, NVIDIA NIM, z.ai và Cloudflare Workers AI. OpenRouter và Requesty chỉ được thử khi mọi nhà cung cấp chính hoặc khóa của họ đều thất bại. Có thể đổi tên mô hình và địa chỉ API tương thích OpenAI trong `.env`.

## Thiết lập nhóm và lệnh

- Thêm bot vào nhóm. Muốn bot nhận tin nhắn thông thường trong nhóm, mở BotFather, dùng `/setprivacy` để tắt Privacy Mode, sau đó xóa bot khỏi nhóm và thêm lại.
- Mặc định `GROUP_RESPOND_TO_ALL=false`: bot chỉ trả lời lệnh, tin nhắn nhắc tên bot và tin nhắn trả lời bot. Các tin nhắn văn bản khác vẫn được giữ tạm trong RAM làm ngữ cảnh. Đặt biến thành `true` nếu muốn bot trả lời mọi tin nhắn văn bản trong nhóm.
- `/start` gửi lời chào; `/stop` hủy yêu cầu đang xử lý của người dùng; `/reset` xóa lịch sử hội thoại RAM của người dùng đó trong nhóm hiện tại.
- `/mode` liệt kê các chế độ và thời điểm lưu gần nhất; `/mode academic` đổi chế độ dùng chung của bot. Các chế độ hợp lệ: `recent`, `academic`, `rules` và `member`.

Hội thoại được tách riêng theo từng người dùng và nhóm, lưu tối đa 40 tin nhắn cho mỗi hội thoại và 5.000 hội thoại. Tổng dung lượng văn bản trong RAM mặc định tối đa 300 MiB. Khi vượt ngưỡng, bot tóm tắt dữ liệu của chế độ hiện tại rồi giải phóng bộ đệm. Hội thoại không hoạt động sẽ được dọn sau 24 giờ. Có thể thay đổi các giới hạn này bằng `CONVERSATION_MEMORY_MAX_BYTES` và `CONVERSATION_IDLE_TTL_SECS`.

`AI_INPUT_MAX_CHARS` giới hạn nội dung gửi tới AI ở 3.000 ký tự Unicode; tin nhắn vượt mức được bot từ chối và yêu cầu gửi ngắn hơn. `AI_MAX_OUTPUT_TOKENS` giới hạn đầu ra của mỗi lần gọi AI, kể cả khi tóm tắt; mặc định là 512. Câu trả lời dài được chia thành nhiều tin nhắn, mỗi tin nhắn không quá 4.096 đơn vị UTF-16 theo giới hạn Telegram.

## Lưu trữ và các tính năng tùy chọn

Lịch sử hội thoại đầy đủ chỉ nằm trong RAM và sẽ mất khi tiến trình dừng. Nếu cần lưu tóm tắt giữa các lần khởi động, cấu hình Backblaze B2 cùng `MEMORY_ENCRYPTION_KEY`. Tóm tắt được mã hóa AES-256-GCM trước khi tải lên B2. Xem [report.md](report.md) để biết đầy đủ biến môi trường và quy trình thiết lập.

Kiểm duyệt tin nhắn không nhắm tới bot bị tắt theo mặc định. Để bật, dùng bản build có feature `moderation`, đặt `MODERATION_ENABLED=true` và cấu hình `MODERATION_ADMIN_CHAT_ID`. Bot gửi báo cáo cho quản trị viên; không tự động trừ điểm hay xử phạt.

Hạn mức và điểm mời cũng bị tắt theo mặc định. Bản Docker trong kho mã đã bật các feature `moderation` và `points`. Để bật điểm, cần cấu hình D1, B2 và `POINTS_OWNER_USER_ID`, sau đó đặt `POINTS_ENABLED=true`. Công thức hạn mức là `min(giới hạn vai trò, hạn mức cơ bản + điểm / 5)`. Hạn mức cơ bản/giới hạn lần lượt là 20/30 cho thành viên mới, 70/100 cho thành viên lâu năm và quản trị viên, 150/200 cho chủ bot. Mức sử dụng được ước tính từ độ dài văn bản: khoảng một token trên bốn ký tự. `/invite` tạo hoặc trả lại liên kết mời cá nhân; người được mời cần hoạt động trong ba ngày UTC khác nhau và đủ 72 giờ kể từ lúc tham gia để người mời nhận 5 điểm. Mỗi người mời được nhận tối đa ba thưởng mỗi ngày. Xem [report.md](report.md) và [DEPLOY.md](DEPLOY.md) để cấu hình chi tiết.

Chế độ hiện tại được dùng chung cho tất cả người dùng. Telegram không cho bot tự mở cuộc trò chuyện riêng với người dùng sau khi khởi động, vì vậy người dùng chọn chế độ bằng `/mode`; `/start` hướng dẫn họ tới lệnh này. `CURRENT_MODE` đặt chế độ ban đầu sau mỗi lần khởi động.

Chỉ cấu hình khóa API mà bạn được phép sử dụng. Không đưa `.env`, bot token, khóa API, `D1_API_TOKEN`, khóa Backblaze hoặc `MEMORY_ENCRYPTION_KEY` vào Git hay chia sẻ công khai. `.env` được loại trừ khỏi Git.
