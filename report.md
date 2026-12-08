# Báo cáo tính năng và sổ tay cấu hình

Tài liệu này mô tả hành vi hiện tại của bot, ý nghĩa các biến môi trường và cách chuẩn bị các dịch vụ bên ngoài. Nếu triển khai trên Render, hãy làm theo thứ tự ở [DEPLOY.md](DEPLOY.md); trang này là tài liệu tra cứu chi tiết để người khác có thể cấu hình lại sau này.

## Tổng quan tính năng

- Bot có bốn chế độ dùng chung: `recent`, `academic`, `rules` và `member`. `/mode` liệt kê chế độ cùng ngày lưu gần nhất; `/mode <tên>` chuyển chế độ.
- Bot tóm tắt hội thoại đang có trước khi chuyển chế độ, lưu tóm tắt nếu B2 được bật rồi tải tóm tắt của chế độ mới. Lịch sử cũ trong RAM được xóa sau khi chuyển thành công. Câu trả lời hoàn tất sau khi đổi chế độ sẽ bị bỏ qua.
- Khi tắt Privacy Mode của bot trong BotFather, bot nhận được tin nhắn văn bản thông thường trong nhóm. Mặc định bot chỉ trả lời lệnh, tin nhắn nhắc tên bot hoặc trả lời tin nhắn của bot; nội dung khác được lưu tạm trong RAM làm ngữ cảnh.
- Hội thoại được phân tách theo người dùng và nhóm, tối đa 40 tin nhắn cho mỗi hội thoại và 5.000 hội thoại. Tổng văn bản trong bộ đệm có giới hạn mặc định 300 MiB. Hội thoại không hoạt động mặc định 24 giờ sẽ được dọn.
- Khi bộ đệm vượt ngưỡng, bot tóm tắt dữ liệu của chế độ đang dùng và giải phóng bộ đệm. Tóm tắt thay đổi được lưu theo chu kỳ 30 phút, khi đổi chế độ và khi tiến trình nhận tín hiệu tắt mềm SIGTERM/Ctrl+C.
- Đầu vào AI mặc định tối đa 3.000 ký tự; mọi yêu cầu AI đều có giới hạn đầu ra mặc định 512 token. Câu trả lời dài được chia thành nhiều tin nhắn Telegram, mỗi tin tối đa 4.096 đơn vị UTF-16.
- System prompt hướng dẫn mô hình xử lý tiếng Việt nhập bằng giọng nói, tự suy ra lỗi chính tả hoặc dấu và không chỉ ra các lỗi đó.
- Tính năng kiểm duyệt tùy chọn xem xét tin nhắn thụ động theo lô, ưu tiên Google AI Studio/Gemini. Nếu phát hiện tin nhắn cần lưu ý, bot gửi báo cáo gồm tên người dùng hoặc ID, thời gian UTC và đoạn trích ngắn tới chat quản trị viên. Tính năng chỉ báo cáo, không tự động trừ điểm.
- Tóm tắt hội thoại lưu theo định dạng văn bản có các trường chế độ, thời gian UTC và phiên bản. Nội dung được mã hóa AES-256-GCM rồi lưu vào Backblaze B2 qua API tương thích S3.
- B2 chỉ lưu tóm tắt hội thoại đã mã hóa và bản dự phòng trạng thái điểm đã mã hóa. Hội thoại đầy đủ trong RAM được gửi tới nhà cung cấp AI khi bot cần trả lời hoặc tóm tắt.
- Tính năng điểm tùy chọn lưu trạng thái chính trong Cloudflare D1 và bản dự phòng JSON mã hóa trong B2. Trạng thái gồm điểm, mức dùng hạn mức theo ngày, liên kết mời và hoạt động của người được mời.

## Cách chuẩn bị dịch vụ và lấy thông tin cấu hình

### Telegram

1. Mở `@BotFather`, tạo bot bằng `/newbot` nếu chưa có.
2. Lưu token BotFather trả về làm `TELEGRAM_BOT_TOKEN`. Đây là bí mật; chỉ nhập vào biến môi trường bí mật của máy chủ, không đăng trong chat nhóm hay Git.
3. Lấy username của bot, bỏ ký tự `@`, đặt vào `TELEGRAM_BOT_USERNAME`.
4. Nếu bot phải đọc văn bản bình thường trong nhóm, mở BotFather, dùng `/setprivacy`, chọn bot và chọn `Disable`. Sau đó xóa bot khỏi nhóm rồi thêm lại để Telegram áp dụng quyền mới.
5. Để bot gửi tin nhắn riêng, người dùng phải mở chat với bot và nhấn Start trước. Nếu bot cần tạo liên kết mời, cấp cho bot quyền quản trị viên cho phép quản lý liên kết mời.

### Nhà cung cấp AI

1. Chọn ít nhất một nhà cung cấp có API mà bạn được quyền sử dụng; tạo API key ở trang quản trị chính thức của nhà cung cấp.
2. Điền một biến khóa trong `.env` hoặc phần biến môi trường của Render. Tên biến và mô hình tùy chọn có trong `.env.example`, ví dụ `GOOGLE_AI_STUDIO_API_KEYS` và `GEMINI_MODEL`, hoặc `GROQ_API_KEYS` và `GROQ_MODEL`.
3. Có thể cung cấp nhiều khóa của cùng một nhà cung cấp bằng cách phân cách bằng dấu phẩy. Bot xoay vòng khóa khi yêu cầu thất bại.
4. Google AI Studio, GroqCloud, NVIDIA NIM, z.ai và Cloudflare Workers AI là các nhà cung cấp chính. OpenRouter và Requesty là phương án dự phòng, chỉ được thử khi tất cả nhà cung cấp chính thất bại.
5. Chỉ giữ các biến của dịch vụ bạn đã cấu hình. Giá trị mẫu bắt đầu bằng `replace_with_` trong `.env.example` là chỗ đánh dấu để thay, không phải khóa dùng được.

### Backblaze B2

Cần B2 nếu muốn lưu tóm tắt sau khi khởi động lại, hoặc nếu bật điểm vì B2 là bản dự phòng của D1.

1. Trong bảng điều khiển Backblaze, tạo một bucket riêng cho bot. Ghi lại tên bucket và khu vực bucket.
2. Tạo Application Key chỉ có quyền cần thiết đối với bucket đó: liệt kê, đọc và ghi object. Ghi lại Key ID và Application Key ngay khi được cấp; khóa bí mật có thể không xem lại được.
3. Lấy S3 Endpoint tương ứng với khu vực bucket. Endpoint và khu vực phải khớp; ví dụ endpoint `https://s3.us-west-004.backblazeb2.com` thường đi cùng `us-west-004`.
4. Điền `B2_ENDPOINT`, `B2_REGION`, `B2_KEY_ID`, `B2_APPLICATION_KEY` và `B2_BUCKET`.
5. Tạo khóa mã hóa 32 byte ngẫu nhiên trên máy đáng tin cậy. Có thể dùng `openssl rand -base64 32`, sau đó điền kết quả vào `MEMORY_ENCRYPTION_KEY`. Giữ một bản sao lưu an toàn, tách khỏi máy chủ.
6. Nếu mất hoặc thay `MEMORY_ENCRYPTION_KEY`, dữ liệu B2 cũ vẫn còn nhưng bot không thể giải mã chúng. B2 được cấu hình một phần hoặc thiếu khóa mã hóa sẽ khiến bot từ chối khởi động, thay vì âm thầm lưu dữ liệu không mã hóa.

Nếu bỏ trống toàn bộ biến B2, bot vẫn có thể chạy và đổi chế độ, nhưng không lưu được tóm tắt lên đám mây. Nếu bật `POINTS_ENABLED`, B2 và khóa mã hóa là bắt buộc.

### Cloudflare D1 (chỉ khi bật điểm)

1. Trong Cloudflare Dashboard, tạo một database D1 và chọn tài khoản phù hợp.
2. Sao chép Account ID vào `D1_ACCOUNT_ID`, Database ID vào `D1_DATABASE_ID`.
3. Tạo Cloudflare API Token có quyền chỉnh sửa D1 (đọc và ghi/chạy truy vấn) trong tài khoản đó, vì bot cần tạo bảng, đọc snapshot và ghi snapshot. Giới hạn token vào tài khoản/database cần thiết nếu bảng điều khiển cho phép. Đặt token vào `D1_API_TOKEN`.
4. Khi bot khởi động, nó tạo bảng `bot_state` nếu chưa có. Không cần tự tạo bảng. Dữ liệu trạng thái được lưu dưới khóa `points`.
5. D1 là nguồn chính; nếu D1 không truy cập được lúc khởi động, bot thử nạp snapshot đã mã hóa từ object `points/state.json.enc` trên B2. Khi lưu, bot thử cập nhật cả hai nơi khoảng mỗi phút. Lỗi lưu được ghi log nhưng không làm bot dừng.

### Điểm và hạn mức trả lời (tùy chọn)

Điểm bị tắt theo mặc định. Bản Docker đi kèm được build với các feature `moderation` và `points`; nếu tự build, thêm `--features points` (hoặc `--all-features`).

Đặt `POINTS_ENABLED=true`, cấu hình D1 và B2 như hướng dẫn trên, rồi điền:

- `POINTS_OWNER_USER_ID`: ID số dương của chủ bot. Bắt buộc khi bật điểm.
- `POINTS_ADMIN_USER_IDS`: danh sách ID số dương của quản trị viên, phân cách bằng dấu phẩy; có thể bỏ trống.
- `POINTS_LONG_TIME_MEMBER_IDS`: danh sách ID số dương của thành viên lâu năm, phân cách bằng dấu phẩy; có thể bỏ trống.

Lấy ID Telegram từ một nguồn bạn tin cậy, xác minh với đúng người trước khi thêm. Không nhầm ID người dùng với ID nhóm.

Hạn mức mỗi ngày được tính theo công thức `min(giới hạn vai trò, hạn mức cơ bản + điểm / 5)`:

- Thành viên mới: hạn mức cơ bản 20, tối đa 30.
- Thành viên lâu năm: hạn mức cơ bản 70, tối đa 100.
- Quản trị viên: hạn mức cơ bản 70, tối đa 100.
- Chủ bot: hạn mức cơ bản 150, tối đa 200.

Mức sử dụng được tính theo độ dài prompt và câu trả lời, ước tính một token trên bốn ký tự. Trước khi gọi AI, bot trừ phần prompt ước tính khỏi số token còn lại để giới hạn đầu ra; sau câu trả lời, bot ghi nhận cả prompt và đầu ra. Hạn mức được đặt lại theo ngày UTC. ID không được phân loại là chủ, quản trị viên hay thành viên lâu năm sẽ dùng vai trò thành viên mới.

Lệnh `/invite` tạo liên kết mời riêng cho người dùng trong nhóm nơi lệnh được gọi. Bot cần có quyền quản lý liên kết mời. Một thành viên được mời đủ điều kiện khi đã hoạt động trong ba ngày UTC khác nhau và đã qua ít nhất 72 giờ từ lúc tham gia. Người mời được 5 điểm cho mỗi lượt đủ điều kiện, tối đa ba lượt mỗi ngày UTC. Chỉ tin nhắn dịch vụ Telegram có cả người mới tham gia và `invite_link` tương ứng mới được ghi nhận là lượt mời.

### Kiểm duyệt báo cáo (tùy chọn)

Kiểm duyệt bị tắt theo mặc định. Dùng bản build có feature `moderation`, đặt `MODERATION_ENABLED=true` và điền `MODERATION_ADMIN_CHAT_ID`. Có thể dùng ID chat riêng của quản trị viên hoặc ID nhóm báo cáo; nếu là chat riêng, quản trị viên phải mở bot và nhấn Start trước.

- `MODERATION_BATCH_SIZE`: số tin nhắn thụ động trong một lô trước khi xem xét; mặc định 20.
- `MODERATION_INTERVAL_SECS`: thời gian tối đa chờ trước khi xem một lô chưa đủ số lượng; mặc định 300 giây.

Bot không trả lời tin nhắn thụ động chỉ vì chúng được kiểm duyệt. Chức năng chỉ gửi báo cáo cho quản trị viên, không xóa tin nhắn, cảnh cáo hay trừ điểm.

## Danh sách biến môi trường

Các tên biến dưới đây phải được giữ nguyên. Với triển khai trên máy cá nhân, đặt chúng trong `.env` cục bộ. Trên Render, thêm chúng trong phần Environment của dịch vụ. Không commit hoặc gửi giá trị bí mật cho người khác.

### Chạy bot và giới hạn bộ nhớ

- `TELEGRAM_BOT_TOKEN` — bắt buộc; token do BotFather cấp.
- `TELEGRAM_BOT_USERNAME` — bắt buộc; username bot, không có ký tự `@`.
- `MODE` — không bắt buộc; `polling` hoặc `webhook`, mặc định `polling`.
- `TELEGRAM_WEBHOOK_SECRET` — bắt buộc ở chế độ webhook; chuỗi ngẫu nhiên dài 1–256 ký tự, chỉ gồm chữ ASCII, số, `_` hoặc `-`.
- `PORT` — cổng HTTP; Render tự cung cấp. Mặc định cục bộ là `10000`.
- `GROUP_RESPOND_TO_ALL` — không bắt buộc; mặc định `false`. Đặt `true` để bot trả lời mọi tin nhắn văn bản trong nhóm.
- `CURRENT_MODE` — không bắt buộc; chế độ ban đầu: `recent`, `academic`, `rules` hoặc `member`. Mặc định `recent`.
- `CONVERSATION_MEMORY_MAX_BYTES` — không bắt buộc; tổng dung lượng văn bản hội thoại trong RAM. Mặc định `314572800` byte (300 MiB).
- `CONVERSATION_IDLE_TTL_SECS` — không bắt buộc; thời gian không hoạt động trước khi dọn hội thoại. Mặc định `86400` giây (24 giờ).
- `AI_INPUT_MAX_CHARS` — không bắt buộc; số ký tự tối đa mỗi đầu vào AI. Mặc định `3000`.
- `AI_MAX_OUTPUT_TOKENS` — không bắt buộc; số token đầu ra tối đa mỗi lần gọi AI. Mặc định `512`.

### Nhà cung cấp AI

Các khóa API và mô hình mẫu đều được liệt kê trong `.env.example`. Chỉ cần cấu hình ít nhất một khóa dùng được.

- Google AI Studio: `GOOGLE_AI_STUDIO_API_KEYS` hoặc `GOOGLE_AI_STUDIO_API_KEY`; tùy chọn `GEMINI_MODEL`.
- GroqCloud: `GROQ_API_KEYS` hoặc `GROQ_API_KEY`; tùy chọn `GROQ_MODEL` và `GROQ_API_BASE_URL`.
- NVIDIA NIM: `NVIDIA_NIM_API_KEYS`, `NVIDIA_API_KEYS`, `NVIDIA_NIM_API_KEY` hoặc `NVIDIA_API_KEY`; tùy chọn `NVIDIA_NIM_MODEL` và `NVIDIA_NIM_API_BASE_URL`.
- z.ai: `ZAI_API_KEYS` hoặc `ZAI_API_KEY`; tùy chọn `ZAI_MODEL` và `ZAI_API_BASE_URL`.
- Cloudflare Workers AI: `CLOUDFLARE_ACCOUNT_ID` (cũng chấp nhận `CF_ACCOUNT_ID`), `CLOUDFLARE_API_TOKEN` (cũng chấp nhận `CF_API_TOKEN`); tùy chọn `CLOUDFLARE_MODEL`.
- OpenRouter dự phòng: `OPENROUTER_API_KEYS` hoặc `OPENROUTER_API_KEY`; tùy chọn `OPENROUTER_MODEL` và `OPENROUTER_API_BASE_URL`.
- Requesty dự phòng: `REQUESTY_API_KEYS` hoặc `REQUESTY_API_KEY`; tùy chọn `REQUESTY_MODEL` và `REQUESTY_API_BASE_URL`.

### Lưu trữ B2 và khóa mã hóa

- `B2_ENDPOINT` — endpoint S3 của khu vực bucket.
- `B2_REGION` — mã khu vực S3.
- `B2_KEY_ID` — Backblaze Application Key ID.
- `B2_APPLICATION_KEY` — bí mật của Backblaze Application Key.
- `B2_BUCKET` — tên bucket.
- `MEMORY_ENCRYPTION_KEY` — khóa Base64 giải mã thành đúng 32 byte, dùng AES-256-GCM.

Cần cấu hình đủ cả sáu biến để bật B2. Lệnh tạo khóa ví dụ: `openssl rand -base64 32`. Không thay khóa sau khi đã ghi dữ liệu nếu chưa có kế hoạch di chuyển và mã hóa lại dữ liệu cũ.

### D1 và điểm

- `POINTS_ENABLED` — không bắt buộc; mặc định `false`.
- `POINTS_OWNER_USER_ID` — bắt buộc khi bật điểm; ID người dùng số dương của chủ bot.
- `POINTS_ADMIN_USER_IDS` — không bắt buộc; danh sách ID quản trị viên, phân cách bằng dấu phẩy.
- `POINTS_LONG_TIME_MEMBER_IDS` — không bắt buộc; danh sách ID thành viên lâu năm, phân cách bằng dấu phẩy.
- `D1_ACCOUNT_ID` — Account ID Cloudflare.
- `D1_DATABASE_ID` — ID database D1.
- `D1_API_TOKEN` — API token có quyền chỉnh sửa D1 để bot tạo bảng, đọc và ghi trạng thái trong database đã chọn.

Khi `POINTS_ENABLED=true`, phải cấu hình đủ các biến D1, toàn bộ cấu hình B2 và khóa mã hóa. Bỏ qua cấu hình D1/B2 không làm bot chạy ở chế độ điểm một phần; bot cần cả D1 lẫn B2 cho trạng thái chính và dự phòng.

### Kiểm duyệt

- `MODERATION_ENABLED` — không bắt buộc; mặc định `false`.
- `MODERATION_ADMIN_CHAT_ID` — bắt buộc khi bật kiểm duyệt trong bản build có feature moderation; ID người dùng hoặc nhóm nhận báo cáo.
- `MODERATION_BATCH_SIZE` — không bắt buộc; mặc định `20`.
- `MODERATION_INTERVAL_SECS` — không bắt buộc; mặc định `300`.

## Riêng tư, lưu trữ và vận hành

Toàn bộ lịch sử hội thoại không được lưu lâu dài: nó chỉ tồn tại trong RAM. Tóm tắt chế độ đã mã hóa được lưu trên B2. Trạng thái điểm được lưu trên D1 và bản sao JSON đã mã hóa trên B2. Nhà cung cấp AI nhận nội dung cần thiết khi bot trả lời hoặc tóm tắt; hãy chỉ đưa bot vào nhóm mà bạn có quyền xử lý dữ liệu.

Telegram không cho bot tự nhắn riêng cho người dùng chưa từng mở chat với bot. Vì vậy, người dùng phải chủ động nhấn Start trước khi bot có thể gửi tin riêng như báo cáo kiểm duyệt.

Render gói miễn phí không có đĩa lưu trữ bền vững và có thể đưa dịch vụ vào trạng thái ngủ khi không có lưu lượng. Dữ liệu cần giữ sau khi khởi động lại phải nằm trong B2/D1; không dựa vào filesystem của container hoặc RAM. `/health` dành cho kiểm tra trạng thái HTTP, nhưng ping định kỳ không phải cam kết rằng dịch vụ miễn phí luôn thức.

Giữ `.env` ngoài Git. Không ghi token, API key, `D1_API_TOKEN`, Backblaze Application Key hoặc `MEMORY_ENCRYPTION_KEY` vào log. Hãy sao lưu khóa mã hóa ở nơi an toàn độc lập với Render; nếu mất khóa, các snapshot B2 hiện có không thể đọc được.
