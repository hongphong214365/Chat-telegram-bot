use std::error::Error;

use aws_config::{BehaviorVersion, Region};
use aws_credential_types::Credentials;
use aws_sdk_s3::{primitives::ByteStream, Client};
use chrono::{DateTime, Utc};

use crate::{memory::MemorySnapshot, modes::Mode};

#[derive(Clone)]
pub(crate) struct R2Settings {
    pub(crate) account_id: String,
    pub(crate) access_key_id: String,
    pub(crate) secret_access_key: String,
    pub(crate) bucket: String,
}

#[derive(Clone)]
pub(crate) struct StoredMode {
    pub(crate) mode: Mode,
    pub(crate) saved_at: DateTime<Utc>,
}

#[derive(Clone)]
pub(crate) struct MemoryStore {
    client: Client,
    bucket: String,
}

impl MemoryStore {
    pub(crate) async fn new(settings: R2Settings) -> Self {
        let credentials = Credentials::new(
            settings.access_key_id,
            settings.secret_access_key,
            None,
            None,
            "cloudflare-r2",
        );
        let shared_config = aws_config::defaults(BehaviorVersion::latest())
            .region(Region::new("auto"))
            .credentials_provider(credentials)
            .load()
            .await;
        let client = Client::from_conf(
            aws_sdk_s3::config::Builder::from(&shared_config)
                .endpoint_url(format!(
                    "https://{}.r2.cloudflarestorage.com",
                    settings.account_id
                ))
                .force_path_style(true)
                .build(),
        );
        Self {
            client,
            bucket: settings.bucket,
        }
    }

    pub(crate) async fn list_modes(&self) -> Result<Vec<StoredMode>, Box<dyn Error + Send + Sync>> {
        let response = self
            .client
            .list_objects_v2()
            .bucket(&self.bucket)
            .prefix("modes/")
            .send()
            .await?;
        let mut modes = Vec::new();
        for object in response.contents() {
            let Some(key) = object.key() else {
                continue;
            };
            let Some(mode_id) = key
                .strip_prefix("modes/")
                .and_then(|tail| tail.strip_suffix("/memory.txt.enc"))
            else {
                continue;
            };
            let Ok(mode) = mode_id.parse::<Mode>() else {
                continue;
            };
            let Some(last_modified) = object.last_modified() else {
                continue;
            };
            let saved_at =
                DateTime::from_timestamp(last_modified.secs(), 0).unwrap_or_else(Utc::now);
            modes.push(StoredMode { mode, saved_at });
        }
        modes.sort_by_key(|stored| stored.mode.as_str());
        Ok(modes)
    }

    pub(crate) async fn load(
        &self,
        mode: Mode,
    ) -> Result<Option<Vec<u8>>, Box<dyn Error + Send + Sync>> {
        let key = crate::memory::object_key(mode);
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
        snapshot: &MemorySnapshot,
        encrypted: Vec<u8>,
    ) -> Result<(), Box<dyn Error + Send + Sync>> {
        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(crate::memory::object_key(snapshot.mode))
            .body(ByteStream::from(encrypted))
            .content_type("application/octet-stream")
            .send()
            .await?;
        Ok(())
    }
}
