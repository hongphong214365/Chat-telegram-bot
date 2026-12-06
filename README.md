# Telegram chat bot

This bot uses Telegram's HTTP Bot API directly (long polling) and calls chat providers with `reqwest`; it does not use a Telegram SDK.

## Code layout

- `src/main.rs`: process startup and module declarations.
- `src/config.rs`: environment variables and provider configuration.
- `src/bot.rs`: update dispatch, commands, and response flow.
- `src/telegram.rs`: Telegram Bot API calls and update/message types.
- `src/providers.rs`: provider rotation and chat-completion requests.
- `src/conversation.rs`: per-user in-memory conversation history and limits.
- `src/modes.rs`: the four working modes and their prompts.
- `src/memory.rs`: summary file format and AES-256-GCM encryption.
- `src/storage.rs`: Cloudflare R2 object listing, loading, and saving.

## Run

1. Copy `.env.example` to `.env`.
2. Set `TELEGRAM_BOT_TOKEN`, `TELEGRAM_BOT_USERNAME`, and at least one provider API key. Multiple keys can be comma-separated.
3. Run `cargo run --release`.

Provider order is Google AI Studio, GroqCloud, NVIDIA NIM, z.ai, and Cloudflare Workers AI. OpenRouter and Requesty are tried only if every configured primary provider/key fails. Models and OpenAI-compatible API base URLs can be overridden in `.env`.

## Group setup and commands

- Add the bot to the group. To receive ordinary group messages, disable the bot's privacy mode in BotFather (`/setprivacy`), then remove and re-add the bot to the group. With `GROUP_RESPOND_TO_ALL=true` (default), it replies to each text message. Set it to `false` to respond only to direct mentions and replies to the bot.
- `/start` sends a greeting; `/stop` cancels that user's active response; `/reset` clears that user's in-memory conversation for the current chat.
- `/mode` lists modes and their latest saved times; `/mode academic` switches the bot-wide mode. Valid names are `recent`, `academic`, `rules`, and `member`.
- The bot replies to the source message. Conversation history is isolated per user and chat, stored only in RAM, and limited to the latest 40 messages per conversation and 5,000 conversations. Restarting the process clears all history.

Set `CURRENT_MODE` to choose the initial mode on restart. To persist summaries, configure all four `CLOUDFLARE_R2_*` values and `MEMORY_ENCRYPTION_KEY` as documented in `report.md`. Once enabled, the bot summarizes the active mode after 47 hours 58 minutes without user messages or when system RAM usage reaches 15.3 GB; mode switches also summarize before loading the target mode's saved summary. R2 stores only summaries, encrypted with AES-256-GCM; conversation history remains in RAM.

The working mode is shared by every user of this bot. Telegram does not allow a bot to proactively message a user after a process restart, so mode selection is exposed through `/mode` and the `/start` greeting rather than an unsolicited startup prompt.

Only configure API keys you are authorized to use. Keep `.env` private; it is excluded from version control.
