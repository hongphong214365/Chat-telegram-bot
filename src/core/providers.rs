use std::sync::atomic::{AtomicUsize, Ordering};

use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    config::{Provider, ProviderKind},
    core::conversation::ChatMessage,
};

#[derive(Deserialize)]
struct GeminiResponse {
    candidates: Option<Vec<GeminiCandidate>>,
}

#[derive(Deserialize)]
struct GeminiCandidate {
    content: Option<GeminiContentResponse>,
}

#[derive(Deserialize)]
struct GeminiContentResponse {
    parts: Option<Vec<GeminiPartResponse>>,
}

#[derive(Deserialize)]
struct GeminiPartResponse {
    text: Option<String>,
}

pub(crate) async fn ask(
    http: &Client,
    providers: &[Provider],
    next_provider: &AtomicUsize,
    history: &[ChatMessage],
    system_prompt: &str,
    max_output_tokens: u32,
) -> Result<String, ()> {
    let mut primary = Vec::new();
    let mut fallback = Vec::new();
    for provider in providers {
        for key in &provider.keys {
            if provider.fallback {
                fallback.push((provider, key));
            } else {
                primary.push((provider, key));
            }
        }
    }

    if let Some(answer) = try_provider_set(
        http,
        &primary,
        next_provider,
        history,
        system_prompt,
        max_output_tokens,
    )
    .await
    {
        return Ok(answer);
    }
    if let Some(answer) = try_provider_set(
        http,
        &fallback,
        next_provider,
        history,
        system_prompt,
        max_output_tokens,
    )
    .await
    {
        return Ok(answer);
    }
    Err(())
}

async fn try_provider_set(
    http: &Client,
    candidates: &[(&Provider, &String)],
    next_provider: &AtomicUsize,
    history: &[ChatMessage],
    system_prompt: &str,
    max_output_tokens: u32,
) -> Option<String> {
    if candidates.is_empty() {
        return None;
    }
    let first = next_provider.fetch_add(1, Ordering::Relaxed) % candidates.len();
    for offset in 0..candidates.len() {
        let (provider, key) = candidates[(first + offset) % candidates.len()];
        if let Some(answer) = call(
            http,
            provider,
            key,
            history,
            system_prompt,
            max_output_tokens,
        )
        .await
        {
            return Some(answer);
        }
    }
    None
}

async fn call(
    http: &Client,
    provider: &Provider,
    key: &str,
    history: &[ChatMessage],
    system_prompt: &str,
    max_output_tokens: u32,
) -> Option<String> {
    let response = match provider.kind {
        ProviderKind::Gemini => {
            let contents = history
                .iter()
                .map(|message| {
                    json!({
                        "role": if message.role == "assistant" { "model" } else { "user" },
                        "parts": [{"text": message.content}]
                    })
                })
                .collect::<Vec<_>>();
            http.post(&provider.endpoint)
                .query(&[("key", key)])
                .json(&json!({
                    "systemInstruction": {
                        "parts": [{"text": system_prompt}]
                    },
                    "contents": contents,
                    "generationConfig": {
                        "maxOutputTokens": max_output_tokens
                    }
                }))
                .send()
                .await
        }
        ProviderKind::OpenAiCompatible => {
            let mut messages = vec![json!({
                "role": "system",
                "content": system_prompt
            })];
            messages.extend(
                history
                    .iter()
                    .map(|message| json!({"role": message.role, "content": message.content})),
            );
            http.post(&provider.endpoint)
                .bearer_auth(key)
                .json(&json!({
                    "model": provider.model,
                    "messages": messages,
                    "temperature": 0.7,
                    "max_tokens": max_output_tokens
                }))
                .send()
                .await
        }
    };

    let response = match response {
        Ok(response) if response.status() == StatusCode::OK => response,
        _ => return None,
    };
    let body = response.json::<Value>().await.ok()?;
    let text = match provider.kind {
        ProviderKind::Gemini => {
            let parsed = serde_json::from_value::<GeminiResponse>(body).ok()?;
            parsed
                .candidates?
                .into_iter()
                .next()?
                .content?
                .parts?
                .into_iter()
                .filter_map(|part| part.text)
                .collect::<Vec<_>>()
                .join("")
        }
        ProviderKind::OpenAiCompatible => {
            let content = body
                .get("choices")?
                .as_array()?
                .first()?
                .get("message")?
                .get("content")?;
            match content {
                Value::String(text) => text.clone(),
                Value::Array(parts) => parts
                    .iter()
                    .filter_map(|part| part.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join(""),
                _ => String::new(),
            }
        }
    };
    (!text.trim().is_empty()).then_some(text)
}
