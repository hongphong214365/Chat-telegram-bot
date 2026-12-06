# Context memory implementation report

## What is implemented

- Four bot-wide modes: `recent`, `academic`, `rules`, and `member`; `/mode` lists each mode and the latest saved date, and `/mode <name>` switches modes.
- The selected mode's summary is included in the system prompt. On a mode switch, the bot summarizes the current in-memory conversations, saves the summary when R2 is enabled, then loads the selected mode's summary.
- Old chat turns are cleared from RAM after a successful mode switch so they do not leak into the newly selected mode; generation results that finish after a switch are discarded.
- A background monitor snapshots the active mode after 47 hours 58 minutes without an incoming user message, or when used system RAM reaches 15.3 billion bytes. It polls once per minute.
- Large histories are summarized in bounded text chunks, then compressed into one summary; an existing saved summary is included so later saves do not discard earlier context.
- Summary files use a text header (`mode`, UTC `Time`, and incrementing `Version`) followed by the concise AI summary. The object body is encrypted using AES-256-GCM before upload to R2.
- R2 stores encrypted summaries only. Conversation history continues to be held in RAM and is sent to the configured chat provider only when generating a reply or creating a summary.

## Environment variables to provide

Set these in the bot host's environment (or the private `.env` file):

| Variable | Required | Description |
| --- | --- | --- |
| `CURRENT_MODE` | No | Initial mode at launch: `recent`, `academic`, `rules`, or `member`. Defaults to `recent`. |
| `CLOUDFLARE_R2_ACCOUNT_ID` | To enable R2 | Cloudflare account ID for the R2 endpoint. |
| `CLOUDFLARE_R2_ACCESS_KEY_ID` | To enable R2 | R2 S3 API access key ID. |
| `CLOUDFLARE_R2_SECRET_ACCESS_KEY` | To enable R2 | R2 S3 API secret access key. |
| `CLOUDFLARE_R2_BUCKET` | To enable R2 | Existing bucket name; token needs object read/write permissions. |
| `MEMORY_ENCRYPTION_KEY` | To enable R2 | Base64-encoded key of exactly 32 random bytes for AES-256-GCM. |

Generate a key locally with `openssl rand -base64 32`. Keep it in the bot host's secret environment, do not commit it, and retain a secure backup: losing or changing the key makes existing snapshots unreadable. The Cloudflare Workers AI variables already in `.env.example` configure an AI provider and are separate from the R2 S3 credentials above.

If all R2 variables are unset, the bot still runs and supports mode switching, but cloud snapshots and saved-date listings are unavailable. Partially configured R2 settings or a missing/invalid encryption key fail configuration rather than silently disabling encryption.

## Operational note

Telegram bots cannot initiate a private conversation with an arbitrary user when the process starts. Therefore the bot cannot send a fresh unsolicited mode picker at startup. The user can choose with `/mode`; `/start` points to that command. `CURRENT_MODE` allows a host operator to pick the initial mode before launch.

The 15.3 GB threshold is interpreted as 15,300,000,000 bytes of used system memory. The idle timer is 47 hours 58 minutes (two minutes before a 48-hour host sleep limit). These are code constants and can be changed if the deployment's RAM/sleep policy differs.
