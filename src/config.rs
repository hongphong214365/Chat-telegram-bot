use std::{env, error::Error, net::SocketAddr, str::FromStr};

#[cfg(feature = "points")]
use std::collections::HashSet;
use tracing::info;

#[cfg(feature = "points")]
use crate::storage::D1Settings;
use crate::{core::modes::Mode, storage::B2Settings};

const DEFAULT_CONVERSATION_MEMORY_MAX_BYTES: usize = 300 * 1024 * 1024;
const DEFAULT_INPUT_MAX_CHARS: usize = 3_000;
const DEFAULT_OUTPUT_MAX_TOKENS: u32 = 512;
const DEFAULT_CONVERSATION_IDLE_TTL_SECS: u64 = 24 * 60 * 60;

#[derive(Clone)]
pub(crate) struct Provider {
    pub(crate) name: &'static str,
    pub(crate) model: String,
    pub(crate) keys: Vec<String>,
    pub(crate) endpoint: String,
    pub(crate) kind: ProviderKind,
    pub(crate) fallback: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum ProviderKind {
    Gemini,
    OpenAiCompatible,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum RunMode {
    Polling,
    Webhook,
}

impl FromStr for RunMode {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "polling" => Ok(Self::Polling),
            "webhook" => Ok(Self::Webhook),
            _ => Err("MODE must be polling or webhook"),
        }
    }
}

pub(crate) struct Config {
    pub(crate) telegram_token: String,
    pub(crate) bot_username: String,
    pub(crate) group_respond_to_all: bool,
    pub(crate) conversation_memory_max_bytes: usize,
    pub(crate) conversation_idle_ttl_secs: u64,
    pub(crate) input_max_chars: usize,
    pub(crate) output_max_tokens: u32,
    pub(crate) run_mode: RunMode,
    pub(crate) webhook_secret: Option<String>,
    pub(crate) listen_address: SocketAddr,
    pub(crate) moderation_enabled: bool,
    #[cfg(feature = "moderation")]
    pub(crate) moderation_admin_chat_id: Option<i64>,
    #[cfg(feature = "moderation")]
    pub(crate) moderation_batch_size: usize,
    #[cfg(feature = "moderation")]
    pub(crate) moderation_interval_secs: u64,
    pub(crate) points_enabled: bool,
    #[cfg(feature = "points")]
    pub(crate) d1: Option<D1Settings>,
    #[cfg(feature = "points")]
    pub(crate) points_owner_user_id: Option<i64>,
    #[cfg(feature = "points")]
    pub(crate) points_admin_user_ids: HashSet<i64>,
    #[cfg(feature = "points")]
    pub(crate) points_long_time_member_ids: HashSet<i64>,
    pub(crate) providers: Vec<Provider>,
    pub(crate) b2: Option<B2Settings>,
    pub(crate) memory_encryption_key: Option<String>,
    pub(crate) initial_mode: Mode,
}

impl Config {
    pub(crate) fn from_env() -> Result<Self, Box<dyn Error>> {
        let telegram_token = required_env("TELEGRAM_BOT_TOKEN")?;
        let bot_username = env::var("TELEGRAM_BOT_USERNAME")
            .unwrap_or_default()
            .trim()
            .trim_start_matches('@')
            .to_owned();
        if bot_username.is_empty() {
            return Err("Set TELEGRAM_BOT_USERNAME in .env (without @)".into());
        }

        let b2 = load_b2_settings()?;
        let memory_encryption_key = if b2.is_some() {
            Some(required_env("MEMORY_ENCRYPTION_KEY")?)
        } else {
            None
        };
        let initial_mode = env::var("CURRENT_MODE")
            .unwrap_or_else(|_| "recent".to_owned())
            .parse::<Mode>()
            .map_err(|_| "CURRENT_MODE must be one of: recent, academic, rules, member")?;
        let run_mode = env::var("MODE")
            .unwrap_or_else(|_| "polling".to_owned())
            .parse::<RunMode>()?;
        let webhook_secret = if run_mode == RunMode::Webhook {
            let secret = required_env("TELEGRAM_WEBHOOK_SECRET")?;
            if secret.is_empty()
                || secret.len() > 256
                || !secret
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
            {
                return Err(
                    "TELEGRAM_WEBHOOK_SECRET must be 1-256 characters using A-Z, a-z, 0-9, _ or -"
                        .into(),
                );
            }
            Some(secret)
        } else {
            None
        };
        let port = env_positive_u64("PORT", 10_000)?
            .try_into()
            .map_err(|_| "PORT must be between 1 and 65535")?;
        let moderation_enabled = env_bool("MODERATION_ENABLED", false);
        #[cfg(feature = "moderation")]
        let moderation_admin_chat_id = if moderation_enabled {
            let chat_id = required_env("MODERATION_ADMIN_CHAT_ID")?
                .parse::<i64>()
                .map_err(|_| "MODERATION_ADMIN_CHAT_ID must be a Telegram chat ID")?;
            if chat_id == 0 {
                return Err("MODERATION_ADMIN_CHAT_ID must not be zero".into());
            }
            Some(chat_id)
        } else {
            None
        };
        #[cfg(feature = "moderation")]
        let moderation_batch_size = env_positive_usize("MODERATION_BATCH_SIZE", 20)?;
        #[cfg(feature = "moderation")]
        let moderation_interval_secs = env_positive_u64("MODERATION_INTERVAL_SECS", 5 * 60)?;
        let points_enabled = env_bool("POINTS_ENABLED", false);
        #[cfg(feature = "points")]
        let d1 = if points_enabled {
            if b2.is_none() {
                return Err(
                    "Configure Backblaze B2 to keep the points JSON fallback snapshot".into(),
                );
            }
            Some(load_d1_settings()?)
        } else {
            None
        };
        #[cfg(feature = "points")]
        let points_owner_user_id = if points_enabled {
            let user_id = required_env("POINTS_OWNER_USER_ID")?
                .parse::<i64>()
                .map_err(|_| "POINTS_OWNER_USER_ID must be a Telegram user ID")?;
            if user_id <= 0 {
                return Err("POINTS_OWNER_USER_ID must be a positive Telegram user ID".into());
            }
            Some(user_id)
        } else {
            None
        };
        #[cfg(feature = "points")]
        let points_admin_user_ids = load_user_id_set("POINTS_ADMIN_USER_IDS")?;
        #[cfg(feature = "points")]
        let points_long_time_member_ids = load_user_id_set("POINTS_LONG_TIME_MEMBER_IDS")?;

        Ok(Self {
            telegram_token,
            bot_username,
            group_respond_to_all: env_bool("GROUP_RESPOND_TO_ALL", false),
            conversation_memory_max_bytes: env_positive_usize(
                "CONVERSATION_MEMORY_MAX_BYTES",
                DEFAULT_CONVERSATION_MEMORY_MAX_BYTES,
            )?,
            conversation_idle_ttl_secs: env_positive_u64(
                "CONVERSATION_IDLE_TTL_SECS",
                DEFAULT_CONVERSATION_IDLE_TTL_SECS,
            )?,
            input_max_chars: env_positive_usize("AI_INPUT_MAX_CHARS", DEFAULT_INPUT_MAX_CHARS)?,
            output_max_tokens: env_positive_u64(
                "AI_MAX_OUTPUT_TOKENS",
                u64::from(DEFAULT_OUTPUT_MAX_TOKENS),
            )?
            .try_into()
            .map_err(|_| "AI_MAX_OUTPUT_TOKENS exceeds the supported range")?,
            run_mode,
            webhook_secret,
            listen_address: SocketAddr::from(([0, 0, 0, 0], port)),
            moderation_enabled,
            #[cfg(feature = "moderation")]
            moderation_admin_chat_id,
            #[cfg(feature = "moderation")]
            moderation_batch_size,
            #[cfg(feature = "moderation")]
            moderation_interval_secs,
            points_enabled,
            #[cfg(feature = "points")]
            d1,
            #[cfg(feature = "points")]
            points_owner_user_id,
            #[cfg(feature = "points")]
            points_admin_user_ids,
            #[cfg(feature = "points")]
            points_long_time_member_ids,
            providers: load_providers()?,
            b2,
            memory_encryption_key,
            initial_mode,
        })
    }
}

fn load_b2_settings() -> Result<Option<B2Settings>, Box<dyn Error>> {
    let names = [
        "B2_ENDPOINT",
        "B2_REGION",
        "B2_KEY_ID",
        "B2_APPLICATION_KEY",
        "B2_BUCKET",
    ];
    let values = names
        .iter()
        .map(|name| env_value(&[name]))
        .collect::<Vec<_>>();
    if values.iter().all(Option::is_none) {
        return Ok(None);
    }
    if values.iter().any(Option::is_none) {
        return Err(
            "Configure B2_ENDPOINT, B2_REGION, B2_KEY_ID, B2_APPLICATION_KEY, and B2_BUCKET together".into(),
        );
    }
    let mut values = values.into_iter().map(Option::unwrap);
    Ok(Some(B2Settings {
        endpoint: values.next().unwrap(),
        region: values.next().unwrap(),
        key_id: values.next().unwrap(),
        application_key: values.next().unwrap(),
        bucket: values.next().unwrap(),
    }))
}

#[cfg(feature = "points")]
fn load_d1_settings() -> Result<D1Settings, Box<dyn Error>> {
    Ok(D1Settings {
        account_id: required_env_value("D1_ACCOUNT_ID")?,
        database_id: required_env_value("D1_DATABASE_ID")?,
        api_token: required_env_value("D1_API_TOKEN")?,
    })
}

#[cfg(feature = "points")]
fn load_user_id_set(name: &str) -> Result<HashSet<i64>, Box<dyn Error>> {
    let Some(value) = env_value(&[name]) else {
        return Ok(HashSet::new());
    };
    value
        .split(',')
        .map(|id| {
            let id = id.trim().parse::<i64>().map_err(|_| {
                format!("{name} must be a comma-separated list of Telegram user IDs")
            })?;
            if id <= 0 {
                return Err(format!("{name} must contain only positive Telegram user IDs").into());
            }
            Ok(id)
        })
        .collect()
}

fn load_providers() -> Result<Vec<Provider>, Box<dyn Error>> {
    let mut providers = Vec::new();
    let gemini_keys = read_key_list(&["GOOGLE_AI_STUDIO_API_KEYS", "GEMINI_API_KEYS"])
        .or_else(|| read_key_list(&["GOOGLE_AI_STUDIO_API_KEY", "GEMINI_API_KEY"]));
    if let Some(keys) = gemini_keys {
        let model = env::var("GEMINI_MODEL").unwrap_or_else(|_| "gemini-2.5-flash".to_owned());
        providers.push(Provider {
            name: "Google AI Studio",
            keys,
            endpoint: format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
            ),
            model,
            kind: ProviderKind::Gemini,
            fallback: false,
        });
    }

    add_openai_provider(
        &mut providers,
        "GroqCloud",
        &["GROQ_API_KEYS", "GROQ_API_KEY"],
        (
            "GROQ_API_BASE_URL",
            "https://api.groq.com/openai/v1/chat/completions",
        ),
        ("GROQ_MODEL", "llama-3.3-70b-versatile"),
        false,
    );
    add_openai_provider(
        &mut providers,
        "NVIDIA NIM",
        &[
            "NVIDIA_NIM_API_KEYS",
            "NVIDIA_API_KEYS",
            "NVIDIA_NIM_API_KEY",
            "NVIDIA_API_KEY",
        ],
        (
            "NVIDIA_NIM_API_BASE_URL",
            "https://integrate.api.nvidia.com/v1/chat/completions",
        ),
        ("NVIDIA_NIM_MODEL", "meta/llama-3.3-70b-instruct"),
        false,
    );
    add_openai_provider(
        &mut providers,
        "z.ai",
        &["ZAI_API_KEYS", "ZAI_API_KEY"],
        (
            "ZAI_API_BASE_URL",
            "https://api.z.ai/api/paas/v4/chat/completions",
        ),
        ("ZAI_MODEL", "glm-4.5-air"),
        false,
    );
    if let (Some(account_id), Some(token)) = (
        env_value(&["CLOUDFLARE_ACCOUNT_ID", "CF_ACCOUNT_ID"]),
        read_key_list(&["CLOUDFLARE_API_TOKEN", "CF_API_TOKEN"]),
    ) {
        providers.push(Provider {
            name: "Cloudflare Workers AI",
            keys: token,
            model: env::var("CLOUDFLARE_MODEL")
                .unwrap_or_else(|_| "@cf/meta/llama-3.3-70b-instruct-fp8-fast".to_owned()),
            endpoint: format!(
                "https://api.cloudflare.com/client/v4/accounts/{account_id}/ai/v1/chat/completions"
            ),
            kind: ProviderKind::OpenAiCompatible,
            fallback: false,
        });
    }

    add_openai_provider(
        &mut providers,
        "OpenRouter",
        &["OPENROUTER_API_KEYS", "OPENROUTER_API_KEY"],
        (
            "OPENROUTER_API_BASE_URL",
            "https://openrouter.ai/api/v1/chat/completions",
        ),
        ("OPENROUTER_MODEL", "meta-llama/llama-3.3-70b-instruct:free"),
        true,
    );
    add_openai_provider(
        &mut providers,
        "Requesty",
        &["REQUESTY_API_KEYS", "REQUESTY_API_KEY"],
        (
            "REQUESTY_API_BASE_URL",
            "https://router.requesty.ai/v1/chat/completions",
        ),
        ("REQUESTY_MODEL", "meta-llama/llama-3.3-70b-instruct"),
        true,
    );

    if providers.is_empty() {
        return Err("Configure at least one provider API key in .env".into());
    }
    info!(
        "Enabled chat providers: {}",
        providers
            .iter()
            .map(|provider| provider.name)
            .collect::<Vec<_>>()
            .join(", ")
    );
    Ok(providers)
}

fn add_openai_provider(
    providers: &mut Vec<Provider>,
    name: &'static str,
    key_vars: &[&str],
    endpoint: (&str, &str),
    model: (&str, &str),
    fallback: bool,
) {
    let (endpoint_var, default_endpoint) = endpoint;
    let (model_var, default_model) = model;
    let Some(keys) = read_key_list(key_vars) else {
        return;
    };
    let endpoint = env::var(endpoint_var)
        .unwrap_or_else(|_| default_endpoint.to_owned())
        .trim_end_matches('/')
        .to_owned();
    let endpoint = if endpoint.ends_with("/chat/completions") {
        endpoint
    } else {
        format!("{}/chat/completions", endpoint.trim_end_matches("/v1"))
    };
    providers.push(Provider {
        name,
        keys,
        model: env::var(model_var).unwrap_or_else(|_| default_model.to_owned()),
        endpoint,
        kind: ProviderKind::OpenAiCompatible,
        fallback,
    });
}

fn read_key_list(names: &[&str]) -> Option<Vec<String>> {
    names.iter().find_map(|name| {
        let keys = env::var(name)
            .ok()?
            .split(',')
            .map(str::trim)
            .filter(|key| !key.is_empty() && !key.starts_with("replace_with_"))
            .map(str::to_owned)
            .collect::<Vec<_>>();
        (!keys.is_empty()).then_some(keys)
    })
}

fn env_value(names: &[&str]) -> Option<String> {
    names
        .iter()
        .find_map(|name| env::var(name).ok())
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty() && !value.starts_with("replace_with_"))
}

fn env_bool(name: &str, default: bool) -> bool {
    env::var(name)
        .ok()
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(default)
}

fn env_positive_usize(name: &str, default: usize) -> Result<usize, Box<dyn Error>> {
    let value = env::var(name).unwrap_or_else(|_| default.to_string());
    let parsed = value
        .parse::<usize>()
        .map_err(|_| format!("{name} must be a positive integer"))?;
    if parsed == 0 {
        return Err(format!("{name} must be greater than zero").into());
    }
    Ok(parsed)
}

fn env_positive_u64(name: &str, default: u64) -> Result<u64, Box<dyn Error>> {
    let value = env::var(name).unwrap_or_else(|_| default.to_string());
    let parsed = value
        .parse::<u64>()
        .map_err(|_| format!("{name} must be a positive integer"))?;
    if parsed == 0 {
        return Err(format!("{name} must be greater than zero").into());
    }
    Ok(parsed)
}

fn required_env(name: &str) -> Result<String, Box<dyn Error>> {
    env::var(name).map_err(|_| format!("Set {name} in .env").into())
}

#[cfg(feature = "points")]
fn required_env_value(name: &str) -> Result<String, Box<dyn Error>> {
    env_value(&[name]).ok_or_else(|| format!("Set a non-placeholder value for {name}").into())
}
