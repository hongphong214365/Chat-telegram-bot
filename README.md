# Telegram chat bot

This bot uses Telegram's HTTP Bot API directly (long polling or a secret-checked webhook) and calls chat providers with `reqwest`; it does not use a Telegram SDK.

## Code layout

- `src/main.rs`: process startup.
- `src/config.rs`: environment variables and provider configuration.
- `src/core/`: bot orchestration, Telegram API, providers, conversations, modes, and encrypted summaries.
- `src/storage/`: object-storage client and access.
- `src/moderation/`: optional report-only passive-message moderation.
- `src/points/`: optional daily reply quotas and invite bonuses.

## Run

1. Copy `.env.example` to `.env`.
2. Set `TELEGRAM_BOT_TOKEN`, `TELEGRAM_BOT_USERNAME`, and at least one provider API key. Multiple keys can be comma-separated.
3. Run `cargo run --release`.

Use `MODE=polling` for local hosts; set `MODE=webhook` and `TELEGRAM_WEBHOOK_SECRET` for an HTTP host. See [DEPLOY.md](DEPLOY.md) for Render, webhook registration, and backup-host steps.

Provider order is Google AI Studio, GroqCloud, NVIDIA NIM, z.ai, and Cloudflare Workers AI. OpenRouter and Requesty are tried only if every configured primary provider/key fails. Models and OpenAI-compatible API base URLs can be overridden in `.env`.

## Group setup and commands

- Add the bot to the group. To receive ordinary group messages, disable the bot's privacy mode in BotFather (`/setprivacy`), then remove and re-add the bot to the group. By default, `GROUP_RESPOND_TO_ALL=false`: it replies only to commands, direct mentions, and replies to the bot; other text is buffered in RAM as context. Set it to `true` to reply to every group text.
- `/start` sends a greeting; `/stop` cancels that user's active response; `/reset` clears that user's in-memory conversation for the current chat.
- `/mode` lists modes and their latest saved times; `/mode academic` switches the bot-wide mode. Valid names are `recent`, `academic`, `rules`, and `member`.
- The bot replies to the source message. Conversation history is isolated per user and chat, limited to 40 messages per conversation, 5,000 conversations, and 300 MiB of conversation text by default. `CONVERSATION_MEMORY_MAX_BYTES` changes the byte cap and `CONVERSATION_IDLE_TTL_SECS` changes the 24-hour idle cleanup. When the byte cap is exceeded, the active mode is summarized and its buffer is released. Changed summaries are saved every 30 minutes and on graceful shutdown when object storage is configured.

`AI_INPUT_MAX_CHARS` limits each AI-bound message to 3,000 Unicode characters; longer addressed messages receive a length notice. `AI_MAX_OUTPUT_TOKENS` caps every provider response (including summaries), defaulting to 512. Telegram replies are split into messages no longer than 4,096 UTF-16 units. Set `CURRENT_MODE` to choose the initial mode on restart. To persist summaries, configure `B2_ENDPOINT`, `B2_REGION`, `B2_KEY_ID`, `B2_APPLICATION_KEY`, `B2_BUCKET`, and `MEMORY_ENCRYPTION_KEY` as documented in `report.md`. Conversation history remains in RAM; encrypted summaries are the only data persisted.

The report-only passive-message moderation worker is off by default. To enable it in a Docker build, set `MODERATION_ENABLED=true` and `MODERATION_ADMIN_CHAT_ID`; batching defaults to 20 messages or 5 minutes. Local profanity matches and Gemini-preferred AI results are reported to the configured admin chat only; there are no automatic penalties.

Points and reply quotas are also off by default. Build with the `points` feature (the included Dockerfile enables it), configure `POINTS_ENABLED=true`, D1 credentials, B2, and the owner ID. Daily quotas use `min(role cap, role base + points / 5)`: new members base/cap 20/30, long-time members and admins 70/100, and the owner 150/200. Quota usage estimates the current prompt and answer at one token per four characters. Set admin and long-time member IDs as comma-separated Telegram user IDs. `/invite` creates or returns a personal link; a referred member earns the inviter 5 points after activity on three distinct UTC days and 72 hours since joining, with at most three bonuses per inviter per day. D1 is primary; an AES-256-GCM encrypted JSON snapshot in B2 is the fallback. See `report.md` for the environment variables.

The working mode is shared by every user of this bot. Telegram does not allow a bot to proactively message a user after a process restart, so mode selection is exposed through `/mode` and the `/start` greeting rather than an unsolicited startup prompt.

Only configure API keys you are authorized to use. Keep `.env` private; it is excluded from version control.
