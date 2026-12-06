use std::{error::Error, sync::Arc, time::Duration};

use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::{json, Value};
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
    pub(crate) from: Option<TelegramUser>,
    pub(crate) chat: TelegramChat,
    pub(crate) text: Option<String>,
    pub(crate) caption: Option<String>,
    pub(crate) reply_to_message: Option<TelegramReply>,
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
            .await?;
        if !response.status().is_success() || !response.json::<TelegramResponse<Value>>().await?.ok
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
            .await?;
        if response.status() != StatusCode::OK {
            return Err(format!("Telegram getUpdates returned {}", response.status()).into());
        }
        let payload = response
            .json::<TelegramResponse<Vec<TelegramUpdate>>>()
            .await?;
        if !payload.ok {
            return Err("Telegram getUpdates returned an unsuccessful response".into());
        }
        Ok(payload.result.unwrap_or_default())
    }

    pub(crate) async fn send_reply(&self, message: &TelegramMessage, text: &str) {
        let result = self
            .http
            .post(self.url("sendMessage"))
            .json(&json!({
                "chat_id": message.chat.id,
                "text": text,
                "reply_to_message_id": message.message_id,
                "allow_sending_without_reply": true
            }))
            .send()
            .await;
        if !matches!(result, Ok(response) if response.status().is_success()) {
            warn!("Telegram sendMessage request failed");
        }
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

    fn url(&self, method: &str) -> String {
        format!("https://api.telegram.org/bot{}/{method}", self.token)
    }
}
