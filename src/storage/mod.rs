use std::error::Error;

use aws_config::{BehaviorVersion, Region};
use aws_credential_types::Credentials;
use aws_sdk_s3::{Client, primitives::ByteStream};
use chrono::{DateTime, Utc};
#[cfg(feature = "points")]
use reqwest::Client as HttpClient;
#[cfg(feature = "points")]
use serde_json::{Value, json};

#[derive(Clone)]
pub(crate) struct B2Settings {
    pub(crate) endpoint: String,
    pub(crate) region: String,
    pub(crate) key_id: String,
    pub(crate) application_key: String,
    pub(crate) bucket: String,
}

#[derive(Clone)]
pub(crate) struct StoredMode {
    pub(crate) key: String,
    pub(crate) last_modified: DateTime<Utc>,
}

#[derive(Clone)]
pub(crate) struct MemoryStore {
    client: Client,
    bucket: String,
}

#[cfg(feature = "points")]
#[derive(Clone)]
pub(crate) struct D1Settings {
    pub(crate) account_id: String,
    pub(crate) database_id: String,
    pub(crate) api_token: String,
}

#[cfg(feature = "points")]
#[derive(Clone)]
pub(crate) struct D1Store {
    http: HttpClient,
    endpoint: String,
    api_token: String,
}

#[cfg(feature = "points")]
impl D1Store {
    pub(crate) fn new(http: HttpClient, settings: D1Settings) -> Self {
        Self {
            http,
            endpoint: format!(
                "https://api.cloudflare.com/client/v4/accounts/{}/d1/database/{}/query",
                settings.account_id, settings.database_id
            ),
            api_token: settings.api_token,
        }
    }

    pub(crate) async fn initialize(&self) -> Result<(), Box<dyn Error + Send + Sync>> {
        self.query(
            "CREATE TABLE IF NOT EXISTS bot_state (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL)",
            &[],
        )
        .await?;
        Ok(())
    }

    pub(crate) async fn load_state(&self) -> Result<Option<String>, Box<dyn Error + Send + Sync>> {
        let rows = self
            .query(
                "SELECT value FROM bot_state WHERE key = ?",
                &[json!("points")],
            )
            .await?;
        let Some(value) = rows.first().and_then(|row| row.get("value")) else {
            return Ok(None);
        };
        let value = value
            .as_str()
            .ok_or("D1 returned a non-text points snapshot")?;
        Ok(Some(value.to_owned()))
    }

    pub(crate) async fn save_state(&self, state: &str) -> Result<(), Box<dyn Error + Send + Sync>> {
        self.query(
            "INSERT INTO bot_state (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            &[json!("points"), json!(state)],
        )
        .await?;
        Ok(())
    }

    async fn query(
        &self,
        sql: &str,
        params: &[Value],
    ) -> Result<Vec<Value>, Box<dyn Error + Send + Sync>> {
        let response = self
            .http
            .post(&self.endpoint)
            .bearer_auth(&self.api_token)
            .json(&json!({"sql": sql, "params": params}))
            .send()
            .await
            .map_err(|_| "Cloudflare D1 request failed")?;
        if !response.status().is_success() {
            return Err(format!("Cloudflare D1 returned HTTP {}", response.status()).into());
        }
        let payload = response
            .json::<Value>()
            .await
            .map_err(|_| "Cloudflare D1 returned an invalid response")?;
        if payload.get("success").and_then(Value::as_bool) != Some(true) {
            return Err("Cloudflare D1 reported an unsuccessful query".into());
        }
        let result = payload
            .get("result")
            .and_then(Value::as_array)
            .and_then(|results| results.first())
            .ok_or("Cloudflare D1 response did not contain a query result")?;
        let rows = result
            .get("results")
            .and_then(Value::as_array)
            .ok_or("Cloudflare D1 response did not contain query rows")?;
        Ok(rows.clone())
    }
}

impl MemoryStore {
    pub(crate) async fn new(settings: B2Settings) -> Self {
        let credentials = Credentials::new(
            settings.key_id,
            settings.application_key,
            None,
            None,
            "backblaze-b2",
        );
        let shared_config = aws_config::defaults(BehaviorVersion::latest())
            .region(Region::new(settings.region))
            .credentials_provider(credentials)
            .load()
            .await;
        let client = Client::from_conf(
            aws_sdk_s3::config::Builder::from(&shared_config)
                .endpoint_url(settings.endpoint)
                .force_path_style(true)
                .build(),
        );
        Self {
            client,
            bucket: settings.bucket,
        }
    }

    pub(crate) async fn list_objects(
        &self,
    ) -> Result<Vec<StoredMode>, Box<dyn Error + Send + Sync>> {
        let response = self
            .client
            .list_objects_v2()
            .bucket(&self.bucket)
            .prefix("modes/")
            .send()
            .await?;
        let mut objects = Vec::new();
        for object in response.contents() {
            let Some(key) = object.key() else {
                continue;
            };
            let Some(last_modified) = object.last_modified() else {
                continue;
            };
            let last_modified =
                DateTime::from_timestamp(last_modified.secs(), 0).unwrap_or_else(Utc::now);
            objects.push(StoredMode {
                key: key.to_owned(),
                last_modified,
            });
        }
        Ok(objects)
    }

    pub(crate) async fn load(
        &self,
        key: &str,
    ) -> Result<Option<Vec<u8>>, Box<dyn Error + Send + Sync>> {
        match self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
        {
            Ok(response) => Ok(Some(response.body.collect().await?.into_bytes().to_vec())),
            Err(error)
                if error
                    .as_service_error()
                    .is_some_and(|service| service.is_no_such_key()) =>
            {
                Ok(None)
            }
            Err(error) => Err(Box::new(error)),
        }
    }

    pub(crate) async fn save(
        &self,
        key: &str,
        encrypted: Vec<u8>,
    ) -> Result<(), Box<dyn Error + Send + Sync>> {
        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .body(ByteStream::from(encrypted))
            .content_type("application/octet-stream")
            .send()
            .await?;
        Ok(())
    }
}
