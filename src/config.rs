use std::{env, error::Error};

use tracing::info;

use crate::{modes::Mode, storage::R2Settings};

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

pub(crate) struct Config {
    pub(crate) telegram_token: String,
    pub(crate) bot_username: String,
    pub(crate) group_respond_to_all: bool,
    pub(crate) providers: Vec<Provider>,
    pub(crate) r2: Option<R2Settings>,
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

        let r2 = load_r2_settings()?;
        let memory_encryption_key = if r2.is_some() {
            Some(required_env("MEMORY_ENCRYPTION_KEY")?)
        } else {
            None
        };
        let initial_mode = env::var("CURRENT_MODE")
            .unwrap_or_else(|_| "recent".to_owned())
            .parse::<Mode>()
            .map_err(|_| "CURRENT_MODE must be one of: recent, academic, rules, member")?;

        Ok(Self {
            telegram_token,
            bot_username,
            group_respond_to_all: env_bool("GROUP_RESPOND_TO_ALL", true),
            providers: load_providers()?,
            r2,
            memory_encryption_key,
            initial_mode,
        })
    }
}

fn load_r2_settings() -> Result<Option<R2Settings>, Box<dyn Error>> {
    let names = [
        "CLOUDFLARE_R2_ACCOUNT_ID",
        "CLOUDFLARE_R2_ACCESS_KEY_ID",
        "CLOUDFLARE_R2_SECRET_ACCESS_KEY",
        "CLOUDFLARE_R2_BUCKET",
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
            "Configure CLOUDFLARE_R2_ACCOUNT_ID, CLOUDFLARE_R2_ACCESS_KEY_ID, CLOUDFLARE_R2_SECRET_ACCESS_KEY, and CLOUDFLARE_R2_BUCKET together".into(),
        );
    }
    let mut values = values.into_iter().map(Option::unwrap);
    Ok(Some(R2Settings {
        account_id: values.next().unwrap(),
        access_key_id: values.next().unwrap(),
        secret_access_key: values.next().unwrap(),
        bucket: values.next().unwrap(),
    }))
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
        "GROQ_API_BASE_URL",
        "GROQ_MODEL",
        "https://api.groq.com/openai/v1/chat/completions",
        "llama-3.3-70b-versatile",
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
        "NVIDIA_NIM_API_BASE_URL",
        "NVIDIA_NIM_MODEL",
        "https://integrate.api.nvidia.com/v1/chat/completions",
        "meta/llama-3.3-70b-instruct",
        false,
    );
    add_openai_provider(
        &mut providers,
        "z.ai",
        &["ZAI_API_KEYS", "ZAI_API_KEY"],
        "ZAI_API_BASE_URL",
        "ZAI_MODEL",
        "https://api.z.ai/api/paas/v4/chat/completions",
        "glm-4.5-air",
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
        "OPENROUTER_API_BASE_URL",
        "OPENROUTER_MODEL",
        "https://openrouter.ai/api/v1/chat/completions",
        "meta-llama/llama-3.3-70b-instruct:free",
        true,
    );
    add_openai_provider(
        &mut providers,
        "Requesty",
        &["REQUESTY_API_KEYS", "REQUESTY_API_KEY"],
        "REQUESTY_API_BASE_URL",
        "REQUESTY_MODEL",
        "https://router.requesty.ai/v1/chat/completions",
        "meta-llama/llama-3.3-70b-instruct",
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
    endpoint_var: &str,
    model_var: &str,
    default_endpoint: &str,
    default_model: &str,
    fallback: bool,
) {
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

fn required_env(name: &str) -> Result<String, Box<dyn Error>> {
    env::var(name).map_err(|_| format!("Set {name} in .env").into())
}
