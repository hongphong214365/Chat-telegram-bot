use std::{error::Error, sync::Arc, time::Duration};

use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};
use tracing::warn;

#[derive(Clone)]
pub(crate) struct TelegramApi {
    http: Client,
    token: Arc<str>,
}

#[derive(Deserialize)]
struct TelegramResponse<T> {
    ok: bool,
    result: Option<T>,
}

#[derive(Deserialize)]
pub(crate) struct TelegramMessage {
    pub(crate) message_id: i64,
    #[cfg(any(feature = "moderation", feature = "points"))]
    #[serde(default)]
    pub(crate) date: i64,
    pub(crate) from: Option<TelegramUser>,
    pub(crate) chat: TelegramChat,
    pub(crate) text: Option<String>,
    pub(crate) caption: Option<String>,
    pub(crate) reply_to_message: Option<TelegramReply>,
    #[cfg(feature = "points")]
    #[serde(default)]
    pub(crate) new_chat_members: Vec<TelegramUser>,
    #[cfg(feature = "points")]
    pub(crate) invite_link: Option<TelegramChatInviteLink>,
}

#[derive(Deserialize)]
pub(crate) struct TelegramUser {
    pub(crate) id: i64,
    pub(crate) is_bot: bool,
    pub(crate) username: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct TelegramChat {
    pub(crate) id: i64,
    #[serde(rename = "type")]
    pub(crate) kind: String,
}

#[derive(Deserialize)]
pub(crate) struct TelegramReply {
    pub(crate) from: Option<TelegramUser>,
}

#[cfg(feature = "points")]
#[derive(Deserialize)]
pub(crate) struct TelegramChatInviteLink {
    pub(crate) invite_link: String,
}

#[derive(Deserialize)]
pub(crate) struct TelegramUpdate {
    pub(crate) update_id: i64,
    pub(crate) message: Option<TelegramMessage>,
}

impl TelegramApi {
    pub(crate) fn new(http: Client, token: impl Into<Arc<str>>) -> Self {
        Self {
            http,
            token: token.into(),
        }
    }

    pub(crate) async fn delete_webhook(&self) -> Result<(), Box<dyn Error>> {
        let response = self
            .http
            .post(self.url("deleteWebhook"))
            .json(&json!({"drop_pending_updates": false}))
            .send()
            .await
            .map_err(|_| "Telegram deleteWebhook request failed")?;
        if !response.status().is_success()
            || !response
                .json::<TelegramResponse<Value>>()
                .await
                .map_err(|_| "Telegram deleteWebhook response was invalid")?
                .ok
        {
            return Err("Telegram deleteWebhook failed; cannot start long polling".into());
        }
        Ok(())
    }

    pub(crate) async fn get_updates(
        &self,
        offset: i64,
    ) -> Result<Vec<TelegramUpdate>, Box<dyn Error + Send + Sync>> {
        let response = self
            .http
            .get(self.url("getUpdates"))
            .query(&[
                ("offset", offset.to_string()),
                ("timeout", "30".to_owned()),
                ("allowed_updates", r#"["message"]"#.to_owned()),
            ])
            .timeout(Duration::from_secs(40))
            .send()
            .await
            .map_err(|_| "Telegram getUpdates request failed")?;
        if response.status() != StatusCode::OK {
            return Err(format!("Telegram getUpdates returned {}", response.status()).into());
        }
        let payload = response
            .json::<TelegramResponse<Vec<TelegramUpdate>>>()
            .await
            .map_err(|_| "Telegram getUpdates response was invalid")?;
        if !payload.ok {
            return Err("Telegram getUpdates returned an unsuccessful response".into());
        }
        Ok(payload.result.unwrap_or_default())
    }

    pub(crate) async fn send_reply(&self, message: &TelegramMessage, text: &str) {
        self.send_text(message.chat.id, text, Some(message.message_id))
            .await;
    }

    pub(crate) async fn send_text(&self, chat_id: i64, text: &str, reply_to: Option<i64>) {
        for chunk in Self::split_telegram_text(text) {
            let mut payload = json!({
                "chat_id": chat_id,
                "text": chunk,
                "allow_sending_without_reply": true
            });
            if let Some(message_id) = reply_to {
                payload["reply_to_message_id"] = json!(message_id);
            }
            let result = self
                .http
                .post(self.url("sendMessage"))
                .json(&payload)
                .send()
                .await;
            if !matches!(result, Ok(response) if response.status().is_success()) {
                warn!("Telegram sendMessage request failed");
                return;
            }
        }
    }

    fn split_telegram_text(text: &str) -> Vec<&str> {
        const MAX_TELEGRAM_UTF16_UNITS: usize = 4_096;
        let mut chunks = Vec::new();
        let mut start = 0;
        let mut units = 0;
        for (index, character) in text.char_indices() {
            let character_units = character.len_utf16();
            if units + character_units > MAX_TELEGRAM_UTF16_UNITS {
                let chunk_end = text[start..index]
                    .rfind(char::is_whitespace)
                    .map_or(index, |relative| start + relative + 1);
                if chunk_end > start {
                    chunks.push(&text[start..chunk_end]);
                    start = chunk_end;
                    units = text[start..index].encode_utf16().map(|_| 1).sum::<usize>();
                }
            }
            units += character_units;
        }
        if start < text.len() {
            chunks.push(&text[start..]);
        }
        if chunks.is_empty() && !text.is_empty() {
            chunks.push(text);
        }
        chunks
    }

    pub(crate) async fn send_chat_action(&self, chat_id: i64, action: &str) {
        let result = self
            .http
            .post(self.url("sendChatAction"))
            .json(&json!({"chat_id": chat_id, "action": action}))
            .send()
            .await;
        if !matches!(result, Ok(response) if response.status().is_success()) {
            warn!("Telegram sendChatAction request failed");
        }
    }

    #[cfg(feature = "points")]
    pub(crate) async fn create_chat_invite_link(
        &self,
        chat_id: i64,
        name: &str,
    ) -> Result<String, Box<dyn Error + Send + Sync>> {
        let response = self
            .http
            .post(self.url("createChatInviteLink"))
            .json(&json!({"chat_id": chat_id, "name": name}))
            .send()
            .await
            .map_err(|_| "Telegram createChatInviteLink request failed")?;
        if !response.status().is_success() {
            return Err("Telegram createChatInviteLink failed".into());
        }
        let response = response
            .json::<TelegramResponse<TelegramChatInviteLink>>()
            .await
            .map_err(|_| "Telegram createChatInviteLink response was invalid")?;
        if !response.ok {
            return Err("Telegram createChatInviteLink was unsuccessful".into());
        }
        response
            .result
            .map(|link| link.invite_link)
            .ok_or_else(|| "Telegram returned no invite link".into())
    }

    fn url(&self, method: &str) -> String {
        format!("https://api.telegram.org/bot{}/{method}", self.token)
    }
}

#[cfg(test)]
mod tests {
    use super::TelegramApi;

    #[test]
    fn telegram_chunks_fit_utf16_limit_and_preserve_text() {
        let text = format!("{} ", "😃".repeat(4_200));
        let chunks = TelegramApi::split_telegram_text(&text);
        assert!(chunks.len() > 1);
        assert!(
            chunks
                .iter()
                .all(|chunk| chunk.encode_utf16().count() <= 4_096)
        );
        assert_eq!(chunks.concat(), text);
    }

    #[test]
    fn telegram_chunks_keep_short_text_whole() {
        assert_eq!(TelegramApi::split_telegram_text("hello"), ["hello"]);
    }
}
