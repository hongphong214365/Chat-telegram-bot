# Deploying

## Render

1. Create a Render **Web Service** from the private GitHub repository and choose **Docker** as the runtime. No persistent disk is needed.
2. Set `MODE=webhook`, `TELEGRAM_WEBHOOK_SECRET` to a random URL-safe value, and the required Telegram/provider/B2 variables in Render's environment settings. Render supplies `PORT`.
3. After the service is live, set `WEBHOOK_URL` in your local shell to `https://<service>.onrender.com/telegram/webhook`, and set the same `TELEGRAM_WEBHOOK_SECRET` and bot token there. Register the URL with Telegram:

   ```sh
   curl -sS -X POST "https://api.telegram.org/bot${TELEGRAM_BOT_TOKEN}/setWebhook" \
     -F "url=${WEBHOOK_URL}" \
     -F "secret_token=${TELEGRAM_WEBHOOK_SECRET}"
   ```

   The bot checks Telegram's `X-Telegram-Bot-Api-Secret-Token` header. The `/health` endpoint returns `ok`; an external uptime monitor can ping `https://<service>.onrender.com/health`.
4. To remove the webhook before switching to polling, call Telegram's `deleteWebhook` method, then start exactly one polling instance.

## Backup host

You can deploy the same image and environment to a backup host in advance, but do **not** call `setWebhook` for it until failover. At failover, point Telegram's webhook URL at the backup `/telegram/webhook` endpoint. Only one webhook destination can be registered for a bot token. Never run two polling instances with the same token, or run polling at the same time as another active instance; polling startup removes the webhook.

## Local polling

Set `MODE=polling` (the default) and run `cargo run --release`. Polling works on a PC or phone host and does not require the HTTP server. Do not run it alongside the webhook deployment for the same token.
