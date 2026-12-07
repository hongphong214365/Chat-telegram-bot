# Context memory implementation report

## What is implemented

- Four bot-wide modes: `recent`, `academic`, `rules`, and `member`; `/mode` lists each mode and the latest saved date, and `/mode <name>` switches modes.
- The selected mode's summary is included in the system prompt. On a mode switch, the bot summarizes the current in-memory conversations, saves the summary when B2 is enabled, then loads the selected mode's summary.
- Old chat turns are cleared from RAM after a successful mode switch so they do not leak into the newly selected mode; generation results that finish after a switch are discarded.
- The bot buffers passive group text without replying by default, provided Telegram privacy mode is disabled. Active replies are limited to mentions, replies to the bot, and commands.
- Conversation text has a global configurable byte cap (300 MiB by default); exceeding it summarizes the active mode and releases its in-memory buffer. Conversations are removed after 24 hours idle by default, and still retain a 40-message per-conversation limit.
- Changed summaries are snapshotted every 30 minutes, on mode switches, and during graceful shutdown (SIGTERM/Ctrl+C). The previous host-RAM and near-48-hour idle triggers have been removed.
- AI inputs default to a 3,000-character limit and every provider call has a configurable 512-token output cap. Long Telegram replies are split to fit Telegram's 4,096 UTF-16-unit message limit.
- The system prompt handles likely Vietnamese voice-dictation spelling and diacritic errors without calling them out.
- Optional report-only moderation checks passive messages against a local word list and a Gemini-preferred AI classifier in configurable batches. Reports contain username, UTC timestamp, and a short excerpt; the bot applies no penalties.
- Large histories are summarized in bounded text chunks, then compressed into one summary; an existing saved summary is included so later saves do not discard earlier context.
- Summary files use a text header (`mode`, UTC `Time`, and incrementing `Version`) followed by the concise AI summary. The object body is encrypted using AES-256-GCM before upload to Backblaze B2 through its S3-compatible API.
- B2 stores encrypted summaries only. Conversation history continues to be held in RAM and is sent to the configured chat provider only when generating a reply or creating a summary. Snapshots load from B2 on startup and are saved after changes at least every 30 minutes, on mode switches, and during graceful shutdown.

## Environment variables to provide

Set these in the bot host's environment (or the private `.env` file):

| Variable | Required | Description |
| --- | --- | --- |
| `CURRENT_MODE` | No | Initial mode at launch: `recent`, `academic`, `rules`, or `member`. Defaults to `recent`. |
| `GROUP_RESPOND_TO_ALL` | No | Defaults to `false`; passive group messages are buffered but not answered. |
| `CONVERSATION_MEMORY_MAX_BYTES` | No | Global limit on conversation text in RAM; defaults to 314,572,800 bytes (300 MiB). |
| `CONVERSATION_IDLE_TTL_SECS` | No | Idle conversation cleanup TTL; defaults to 86,400 seconds. |
| `AI_INPUT_MAX_CHARS` | No | Maximum AI-bound input length; defaults to 3,000 Unicode characters. |
| `AI_MAX_OUTPUT_TOKENS` | No | Maximum output tokens per provider request; defaults to 512. |
| `MODERATION_ENABLED` | No | Enables report-only passive-message moderation when built with the `moderation` feature; defaults to `false`. |
| `MODERATION_ADMIN_CHAT_ID` | When moderation is enabled | Telegram user or group chat ID that receives reports. A private admin must start the bot first. |
| `MODERATION_BATCH_SIZE` | No | Number of passive messages per moderation batch; defaults to 20. |
| `MODERATION_INTERVAL_SECS` | No | Maximum wait before reviewing a non-empty batch; defaults to 300 seconds. |
| `POINTS_ENABLED` | No | Enables reply quotas and invite bonuses in builds with the `points` feature; defaults to `false`. |
| `POINTS_OWNER_USER_ID` | When points are enabled | Positive Telegram user ID that receives the owner quota. |
| `POINTS_ADMIN_USER_IDS` | No | Comma-separated positive Telegram user IDs assigned the admin quota. |
| `POINTS_LONG_TIME_MEMBER_IDS` | No | Comma-separated positive Telegram user IDs assigned the long-time member quota. |
| `D1_ACCOUNT_ID` | When points are enabled | Cloudflare account ID for the D1 REST API. |
| `D1_DATABASE_ID` | When points are enabled | D1 database ID used for the points snapshot. |
| `D1_API_TOKEN` | When points are enabled | Cloudflare API token with permission to query this D1 database. |
| `B2_ENDPOINT` | To enable B2 | Bucket-region S3 endpoint, for example `https://s3.us-west-004.backblazeb2.com`. |
| `B2_REGION` | To enable B2 | Bucket region identifier used for S3 request signing, for example `us-west-004`. |
| `B2_KEY_ID` | To enable B2 | Backblaze application key ID with access to the bucket. |
| `B2_APPLICATION_KEY` | To enable B2 | Secret Backblaze application key. |
| `B2_BUCKET` | To enable B2 | Existing bucket name; the application key needs object read/write and listing permissions. |
| `MEMORY_ENCRYPTION_KEY` | To enable B2 | Base64-encoded key of exactly 32 random bytes for AES-256-GCM. |

Generate a key locally with `openssl rand -base64 32`. Keep it in the bot host's secret environment, do not commit it, and retain a secure backup: losing or changing the key makes existing snapshots unreadable. The Cloudflare Workers AI variables already in `.env.example` configure an AI provider and are separate from the B2 credentials above.

If all B2 variables are unset, the bot still runs and supports mode switching, but cloud snapshots and saved-date listings are unavailable. Partially configured B2 settings or a missing/invalid encryption key fail configuration rather than silently disabling encryption.

When points are enabled, both D1 and B2 configuration are required. State loads from D1 first and falls back to the AES-256-GCM encrypted JSON object `points/state.json.enc` in B2. Changed state is written to both stores about once per minute; failed requests are logged without terminating the bot. Reply quotas are `min(role cap, role base + points / 5)`, with base/cap values of 20/30 for new members, 70/100 for long-time members and admins, and 150/200 for the owner. Usage counts the current prompt and response, estimated at one token per four characters. `/invite` creates one personal link per inviter. An invited member qualifies after activity on three distinct UTC days and at least 72 hours since joining; bonuses are 5 points each, capped at three per inviter per day.

## Operational note

Telegram bots cannot initiate a private conversation with an arbitrary user when the process starts. Therefore the bot cannot send a fresh unsolicited mode picker at startup. The user can choose with `/mode`; `/start` points to that command. `CURRENT_MODE` allows a host operator to pick the initial mode before launch.

The memory byte cap and idle TTL are configurable for smaller hosts; the default text cap is 300 MiB and the default idle TTL is 24 hours.
