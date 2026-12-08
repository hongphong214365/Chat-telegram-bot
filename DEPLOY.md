# Hướng dẫn triển khai

Tài liệu này hướng dẫn triển khai bot lên Render bằng Docker và webhook Telegram. Hãy làm theo thứ tự, lưu các thông tin bí mật vào trình quản lý mật khẩu hoặc kho bí mật, không ghi chúng vào Git.

## 1. Chuẩn bị tài khoản và dịch vụ

Bạn cần:

- Tài khoản GitHub có quyền truy cập repository riêng `hongphong214365/Chat-telegram-bot`.
- Tài khoản Render có thể kết nối với GitHub.
- Một bot Telegram được tạo bởi `@BotFather`.
- Ít nhất một API key của nhà cung cấp AI.
- Một bucket Backblaze B2 nếu muốn giữ tóm tắt qua các lần khởi động; bắt buộc nếu bật tính năng điểm.
- Một database Cloudflare D1 và API token tương ứng chỉ khi bật tính năng điểm.

Bản Docker trong repository build với các feature `moderation` và `points`, nhưng cả hai tính năng vẫn mặc định tắt. Không cần cấu hình D1 nếu `POINTS_ENABLED` để `false`.

## 2. Tạo bot Telegram

1. Trong Telegram, mở `@BotFather` và gửi `/newbot` (hoặc dùng bot đã có).
2. Hoàn tất các câu hỏi để tạo bot. Lưu token BotFather trả về vào kho bí mật; không gửi token vào nhóm, issue, email không an toàn hoặc repository.
3. Ghi lại username bot, không gồm ký tự `@`; giá trị này sẽ là `TELEGRAM_BOT_USERNAME`.
4. Nếu bot cần nhận tin văn bản không nhắc tên trong nhóm, gửi `/setprivacy` cho BotFather, chọn bot rồi chọn `Disable`. Sau đó xóa bot khỏi nhóm và thêm lại.
5. Nếu dự định dùng `/invite`, thêm bot làm quản trị viên nhóm và cho phép quản lý liên kết mời.
6. Để bot gửi báo cáo tới tài khoản riêng, người nhận phải mở chat với bot và nhấn Start trước.

## 3. Tạo khóa API AI

1. Chọn một nhà cung cấp AI mà bạn đã có tài khoản và quyền sử dụng.
2. Tạo khóa API trong trang quản trị chính thức của nhà cung cấp.
3. Lưu khóa vào kho bí mật; trong Render, bạn sẽ thêm nó dưới tên biến tương ứng trong phần Environment.
4. Cần cấu hình ít nhất một khóa. Mô hình và tên biến của từng nhà cung cấp có trong `.env.example` và `report.md`. Google AI Studio/Gemini được ưu tiên cho kiểm duyệt khi đã cấu hình.
5. Không cần thêm biến của những nhà cung cấp bạn không sử dụng. Không để nguyên giá trị mẫu `replace_with_...` như một khóa thật.

## 4. Tạo bucket Backblaze B2 (khuyến nghị, bắt buộc cho điểm)

Nếu không cấu hình B2, bot vẫn chạy nhưng tóm tắt hội thoại không được lưu qua lần khởi động. Khi bật điểm, B2 bắt buộc làm bản dự phòng cho D1.

1. Trong Backblaze, tạo bucket riêng cho bot. Ghi lại tên bucket và khu vực.
2. Tạo Application Key giới hạn quyền vào bucket đó. Cấp quyền liệt kê, đọc và ghi object cần thiết. Lưu cả Key ID và Application Key; không công khai các giá trị này.
3. Lấy S3 Endpoint đúng với khu vực bucket. Ví dụ bucket ở `us-west-004` thường dùng `https://s3.us-west-004.backblazeb2.com`; khu vực ký request cũng là `us-west-004`.
4. Tạo khóa mã hóa trên máy đáng tin cậy bằng `openssl rand -base64 32`. Lưu nguyên chuỗi kết quả vào trình quản lý mật khẩu.
5. Khi nhập vào Render, tạo các biến `B2_ENDPOINT`, `B2_REGION`, `B2_KEY_ID`, `B2_APPLICATION_KEY`, `B2_BUCKET` và `MEMORY_ENCRYPTION_KEY`.

Sáu biến trên phải được điền đầy đủ để bật B2. Mất hoặc thay `MEMORY_ENCRYPTION_KEY` sẽ khiến các snapshot cũ trong bucket không thể giải mã. Sao lưu khóa ngoài Render và ngoài repository.

## 5. Tạo Cloudflare D1 (chỉ khi bật điểm)

Bỏ qua mục này nếu bạn không định bật `POINTS_ENABLED`.

1. Trong Cloudflare Dashboard, tạo database D1. Chọn đúng tài khoản Cloudflare.
2. Sao chép Account ID và Database ID từ trang tài khoản/database.
3. Tạo API Token có quyền chỉnh sửa D1 (đọc và ghi/chạy truy vấn) trong tài khoản đó; bot cần tạo bảng, đọc snapshot và ghi snapshot. Giới hạn phạm vi tài khoản/database nếu có tùy chọn. Token chỉ cần được lưu ở Render, không đưa vào mã nguồn.
4. Trong Render, thêm `D1_ACCOUNT_ID`, `D1_DATABASE_ID` và `D1_API_TOKEN`.
5. Bot tự tạo bảng `bot_state` khi khởi động. Không cần tạo bảng thủ công.

D1 lưu trạng thái điểm chính; bot cũng mã hóa snapshot JSON rồi lưu object `points/state.json.enc` ở B2. Khi khởi động, bot ưu tiên D1 và thử B2 nếu D1 không đọc được. Khi đang chạy, các thay đổi được ghi xuống cả hai nơi khoảng mỗi phút. Lỗi dịch vụ không làm tiến trình bot dừng nhưng có thể khiến dữ liệu chưa kịp lưu.

## 6. Tạo Web Service trên Render

1. Mở Render Dashboard và chọn tạo **New** → **Web Service**.
2. Kết nối GitHub nếu được yêu cầu, rồi chọn repository riêng `hongphong214365/Chat-telegram-bot`.
3. Chọn nhánh cần triển khai, thường là `main`.
4. Đặt tên dịch vụ dễ nhận biết, ví dụ `telegram-chat-bot`.
5. Chọn môi trường **Docker**. Không chọn môi trường Rust native; repository đã có `Dockerfile`.
6. Chọn gói phù hợp. Không cần gắn Persistent Disk: container không dùng đĩa cục bộ để lưu dữ liệu.
7. Tạo Web Service. Trong thiết lập này, Dockerfile tự build ứng dụng với các feature moderation và points; biến môi trường runtime sẽ quyết định có bật các tính năng đó hay không.

Render cấp `PORT` tự động. Ứng dụng lắng nghe trên cổng này và cung cấp `/health`. Không tự đặt `PORT` trừ khi Render yêu cầu trong cấu hình riêng.

## 7. Thêm biến môi trường trên Render

Trong trang dịch vụ Render, mở tab **Environment** (tên hiển thị có thể thay đổi theo phiên bản giao diện) và thêm các biến sau:

### Bắt buộc để khởi động

- `TELEGRAM_BOT_TOKEN`: token của BotFather.
- `TELEGRAM_BOT_USERNAME`: username bot, không có `@`.
- Ít nhất một khóa API AI, ví dụ `GOOGLE_AI_STUDIO_API_KEYS`.
- `MODE`: đặt `webhook`.
- `TELEGRAM_WEBHOOK_SECRET`: chuỗi ngẫu nhiên dài 1–256 ký tự, chỉ gồm chữ, số, dấu gạch dưới hoặc gạch nối. Ví dụ tạo một chuỗi ngẫu nhiên an toàn bằng trình tạo mật khẩu rồi lưu ở kho bí mật.

Không dùng ví dụ có thể đoán được làm secret thực tế. Dùng cùng một giá trị `TELEGRAM_WEBHOOK_SECRET` khi đăng ký webhook với Telegram ở bước kế tiếp.

### Khuyến nghị

- `GROUP_RESPOND_TO_ALL=false` để bot chỉ trả lời khi được nhắc, khi ai đó trả lời bot, hoặc khi có lệnh.
- `CONVERSATION_MEMORY_MAX_BYTES=314572800` để giữ giới hạn văn bản RAM mặc định 300 MiB.
- `CONVERSATION_IDLE_TTL_SECS=86400` để dọn hội thoại sau 24 giờ không hoạt động.
- `AI_INPUT_MAX_CHARS=3000`.
- `AI_MAX_OUTPUT_TOKENS=512`.
- `CURRENT_MODE=recent`.
- Toàn bộ biến B2 và `MEMORY_ENCRYPTION_KEY` nếu cần lưu tóm tắt sau lần khởi động lại.

### Chỉ khi bật kiểm duyệt

Đặt `MODERATION_ENABLED=true` và thêm `MODERATION_ADMIN_CHAT_ID`. ID có thể là ID người nhận riêng hoặc ID nhóm báo cáo. Người nhận riêng phải nhấn Start với bot. `MODERATION_BATCH_SIZE` mặc định là `20`; `MODERATION_INTERVAL_SECS` mặc định là `300`.

### Chỉ khi bật điểm

Trước tiên phải hoàn tất cấu hình B2 và D1. Sau đó đặt:

- `POINTS_ENABLED=true`.
- `POINTS_OWNER_USER_ID` thành ID người dùng số dương của chủ bot.
- Tùy chọn: `POINTS_ADMIN_USER_IDS` và `POINTS_LONG_TIME_MEMBER_IDS`, mỗi biến là danh sách ID số dương phân cách bằng dấu phẩy.
- `D1_ACCOUNT_ID`, `D1_DATABASE_ID` và `D1_API_TOKEN`.

ID quản trị viên và thành viên lâu năm chưa được bot tự phát hiện; bạn phải duy trì danh sách này trong cấu hình. Xem [report.md](report.md) để hiểu cách tính hạn mức và thưởng mời.

Sau khi thêm biến, lưu thay đổi. Nếu Render yêu cầu triển khai lại, chọn **Deploy latest commit** hoặc chức năng tương đương. Mở **Events** và **Logs** để xác nhận build thành công và dịch vụ khởi động. Bot không ghi token hoặc API key ra log.

## 8. Đăng ký webhook Telegram

Chỉ đăng ký webhook sau khi dịch vụ Render đã chạy và bạn đã xác nhận URL `https://<ten-dich-vu>.onrender.com/health` trả về `ok`.

Đặt URL webhook thành `https://<ten-dich-vu>.onrender.com/telegram/webhook`. Gọi Telegram `setWebhook` từ máy cá nhân đáng tin cậy. Ví dụ PowerShell, sau khi đặt token và secret trong biến môi trường của terminal hiện tại:

```powershell
$webhookUrl = "https://<ten-dich-vu>.onrender.com/telegram/webhook"
$body = @{
    url = $webhookUrl
    secret_token = $env:TELEGRAM_WEBHOOK_SECRET
}
Invoke-RestMethod `
    -Method Post `
    -Uri "https://api.telegram.org/bot$($env:TELEGRAM_BOT_TOKEN)/setWebhook" `
    -Body $body
```

Thay `<ten-dich-vu>` bằng hostname Render thật. Trước khi chạy, đặt `$env:TELEGRAM_BOT_TOKEN` và `$env:TELEGRAM_WEBHOOK_SECRET` trong terminal mà không ghi giá trị vào file trong repository. Phản hồi Telegram cần có `ok = True`. Không dán phản hồi chứa token hoặc URL nhạy cảm vào nơi công khai.

Telegram gửi update tới `/telegram/webhook`. Bot kiểm tra header `X-Telegram-Bot-Api-Secret-Token` phải khớp với `TELEGRAM_WEBHOOK_SECRET`; yêu cầu sai secret bị từ chối. Kiểm tra trạng thái webhook bằng API `getWebhookInfo` nếu cần, nhưng không công khai token trong URL gọi API.

## 9. Kiểm tra sau triển khai

1. Mở `https://<ten-dich-vu>.onrender.com/health`; khi dịch vụ đang chạy, nội dung phản hồi là `ok`.
2. Trong Telegram, gửi `/start` cho bot hoặc nhắc tên bot trong nhóm.
3. Nếu bot không đọc tin thông thường trong nhóm, kiểm tra Privacy Mode của BotFather và việc đã xóa rồi thêm lại bot sau khi tắt chế độ này.
4. Nếu bot không phản hồi, xem Render **Logs** để tìm lỗi khởi động hoặc lỗi nhà cung cấp. Không đưa token vào log hay gửi log chứa thông tin bí mật.
5. Nếu bật B2, dùng `/mode` để xem thời điểm lưu khi đã có hoạt động cần tóm tắt. Nếu bật điểm, kiểm tra log khởi động để biết D1/B2 có sẵn sàng; đừng đưa API token lên đầu ra công khai.
6. Với kiểm duyệt hoặc báo cáo riêng, người nhận cần mở chat và nhấn Start trước khi bot gửi tin.

Gói Render miễn phí có thể đưa dịch vụ vào trạng thái ngủ sau thời gian không có lưu lượng và không có đĩa bền vững. Ping `/health` không đảm bảo dịch vụ luôn thức. Khi dịch vụ ngủ hoặc khởi động lại, có thể có độ trễ trước phản hồi đầu tiên; dữ liệu cần tồn tại phải được lưu vào B2/D1, không dựa vào RAM hoặc filesystem container.

## 10. Cập nhật phiên bản

Đẩy commit mới lên nhánh đã kết nối với Render. Nếu bật tự động triển khai, Render sẽ build commit mới; nếu không, vào trang dịch vụ và chọn triển khai commit mới nhất. Kiểm tra build log, trạng thái dịch vụ, `/health` và gửi một tin thử trong Telegram.

Trước thay đổi lớn, giữ bản sao cấu hình bí mật ở kho mật khẩu và đảm bảo giữ nguyên `MEMORY_ENCRYPTION_KEY`. Không đổi endpoint/khu vực B2, database D1 hoặc khóa mã hóa nếu chưa có kế hoạch chuyển dữ liệu.

## 11. Chuẩn bị máy chủ dự phòng và chuyển đổi

Có thể triển khai cùng image trên máy chủ dự phòng trước khi cần dùng. Cấu hình token, secret và dịch vụ lưu trữ an toàn, nhưng **không** gọi `setWebhook` cho máy dự phòng trong lúc webhook chính đang hoạt động. Mỗi bot token chỉ có một URL webhook tại một thời điểm.

Khi chuyển sang dự phòng:

1. Đảm bảo dịch vụ dự phòng đã chạy và `/health` trả về `ok`.
2. Cập nhật webhook của Telegram sang URL `https://<host-du-phong>/telegram/webhook`, dùng cùng `TELEGRAM_WEBHOOK_SECRET` đã cấu hình trên dịch vụ dự phòng.
3. Kiểm tra bot nhận được tin nhắn trên máy dự phòng.
4. Tránh chạy hai polling instance đồng thời với cùng bot token. Chế độ polling khi khởi động sẽ gọi `deleteWebhook`, vì vậy không bật polling trên một host khi webhook hoặc polling instance khác đang dùng token đó.

Nếu chuyển từ webhook sang polling, dừng hoặc tắt dịch vụ webhook trước, sau đó chạy một polling instance duy nhất. Polling hoạt động trên máy tính/điện thoại bằng `MODE=polling` và `cargo run --release`.

## 12. Bảo mật và khôi phục

- Không commit `.env`, bot token, khóa nhà cung cấp AI, `D1_API_TOKEN`, Backblaze Application Key hoặc `MEMORY_ENCRYPTION_KEY`.
- Giới hạn quyền của Backblaze Application Key và Cloudflare API Token ở mức cần thiết.
- Lưu riêng `MEMORY_ENCRYPTION_KEY`. Nếu khóa mất, dữ liệu snapshot B2 được mã hóa bằng khóa đó không thể khôi phục.
- Tóm tắt hội thoại trong B2 được mã hóa AES-256-GCM. Snapshot điểm ở B2 cũng được mã hóa. D1 là bản chính của trạng thái điểm nên cần bảo vệ bằng quyền Cloudflare và token giới hạn.
- Không dựa vào bộ nhớ RAM hoặc filesystem của container Render để giữ dữ liệu sau lần khởi động lại.
- Nếu nghi token bị lộ, thu hồi hoặc tạo token mới tại nhà cung cấp tương ứng, cập nhật Render Environment và triển khai lại. Không chép token mới vào tài liệu này.
