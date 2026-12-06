use std::{
    collections::HashMap,
    error::Error,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use chrono::Utc;
use reqwest::Client;
use sysinfo::System;
use tokio::{
    sync::{oneshot, Mutex, OwnedMutexGuard, RwLock},
    task::AbortHandle,
    time::sleep,
};
use tracing::{info, warn};

use crate::{
    config::{Config, Provider},
    conversation::{
        self, prune_conversations, ChatMessage, ConversationKey, Conversations, HISTORY_MESSAGES,
    },
    memory::{self, MemorySnapshot},
    modes::Mode,
    providers,
    storage::MemoryStore,
    telegram::{TelegramApi, TelegramMessage, TelegramUpdate},
};

const MAX_TELEGRAM_CHARS: usize = 4_000;
const MAX_SUMMARY_INPUT_CHARS: usize = 18_000;
const SUMMARY_SYSTEM_PROMPT: &str = "Tóm tắt ngắn gọn, súc tích các dữ kiện, sở thích, quy tắc và việc đang làm có ích cho những cuộc trò chuyện sau. Giữ nguyên tên riêng và phân biệt điều chắc chắn với điều chưa rõ. Chỉ trả về phần tóm tắt, không thêm tiêu đề.";
const MEMORY_IDLE_LIMIT: Duration = Duration::from_secs(47 * 60 * 60 + 58 * 60);
const MEMORY_POLL_INTERVAL: Duration = Duration::from_secs(60);
const RAM_THRESHOLD_BYTES: u64 = 15_300_000_000;
const START_GREETING: &str = "Xin chào! Hãy đặt câu hỏi để bắt đầu nhé. Dùng /mode để chọn chế độ và /reset để xóa lịch sử riêng của bạn.";

struct ActiveRequest {
    id: u64,
    abort: AbortHandle,
}

#[derive(Clone)]
struct AppState {
    http: Client,
    telegram: TelegramApi,
    bot_username: Arc<str>,
    providers: Arc<Vec<Provider>>,
    next_provider: Arc<AtomicUsize>,
    conversations: Arc<Conversations>,
    turn_locks: Arc<Mutex<HashMap<ConversationKey, Arc<Mutex<()>>>>>,
    active_requests: Arc<Mutex<HashMap<ConversationKey, Vec<ActiveRequest>>>>,
    next_request_id: Arc<AtomicU64>,
    activity_revision: Arc<AtomicU64>,
    last_snapshot_revision: Arc<AtomicU64>,
    last_activity: Arc<Mutex<Instant>>,
    current_mode: Arc<Mutex<Mode>>,
    mode_summary: Arc<Mutex<Option<String>>>,
    mode_epoch: Arc<AtomicU64>,
    mode_transition: Arc<RwLock<()>>,
    memory_store: Option<Arc<MemoryStore>>,
    memory_key: Option<Arc<[u8; 32]>>,
    group_respond_to_all: bool,
}

pub(crate) async fn run() -> Result<(), Box<dyn Error>> {
    let config = Config::from_env()?;
    let http = Client::builder().timeout(Duration::from_secs(90)).build()?;
    let telegram = TelegramApi::new(http.clone(), config.telegram_token);
    let memory_key = config
        .memory_encryption_key
        .as_deref()
        .map(|value| {
            memory::encryption_key_from_env(value).map_err(|error| {
                std::io::Error::new(std::io::ErrorKind::InvalidInput, error.to_string())
            })
        })
        .transpose()?
        .map(Arc::new);
    let memory_store = match config.r2 {
        Some(settings) => Some(Arc::new(MemoryStore::new(settings).await)),
        None => {
            warn!("Cloud memory storage is disabled; configure Cloudflare R2 to persist mode summaries");
            None
        }
    };
    let state = AppState {
        http,
        telegram,
        bot_username: Arc::from(config.bot_username),
        providers: Arc::new(config.providers),
        next_provider: Arc::new(AtomicUsize::new(0)),
        conversations: Arc::new(Mutex::new(HashMap::new())),
        turn_locks: Arc::new(Mutex::new(HashMap::new())),
        active_requests: Arc::new(Mutex::new(HashMap::new())),
        next_request_id: Arc::new(AtomicU64::new(1)),
        activity_revision: Arc::new(AtomicU64::new(0)),
        last_snapshot_revision: Arc::new(AtomicU64::new(0)),
        last_activity: Arc::new(Mutex::new(Instant::now())),
        current_mode: Arc::new(Mutex::new(config.initial_mode)),
        mode_summary: Arc::new(Mutex::new(None)),
        mode_epoch: Arc::new(AtomicU64::new(0)),
        mode_transition: Arc::new(RwLock::new(())),
        memory_store,
        memory_key,
        group_respond_to_all: config.group_respond_to_all,
    };

    if let Err(error) = load_mode_summary(&state, config.initial_mode).await {
        warn!("Could not load the saved mode summary: {error}");
    }
    state.telegram.delete_webhook().await?;
    info!(
        "Starting Telegram Bot API polling with {} configured provider keys",
        state
            .providers
            .iter()
            .map(|provider| provider.keys.len())
            .sum::<usize>()
    );
    tokio::spawn(monitor_memory(state.clone()));
    poll_updates(state).await;
    Ok(())
}

async fn poll_updates(state: AppState) {
    let mut offset = 0_i64;
    loop {
        match state.telegram.get_updates(offset).await {
            Ok(updates) => dispatch_updates(&state, updates, &mut offset),
            Err(error) => {
                warn!("Telegram getUpdates failed: {error}");
                sleep(Duration::from_secs(2)).await;
            }
        }
    }
}

fn dispatch_updates(state: &AppState, updates: Vec<TelegramUpdate>, offset: &mut i64) {
    for update in updates {
        *offset = update.update_id + 1;
        if let Some(message) = update.message {
            let state = state.clone();
            tokio::spawn(async move {
                handle_message(state, message).await;
            });
        }
    }
}

async fn handle_message(state: AppState, message: TelegramMessage) {
    let Some(text) = message.text.clone().or_else(|| message.caption.clone()) else {
        return;
    };
    let user_id = message
        .from
        .as_ref()
        .map(|user| user.id)
        .unwrap_or(message.chat.id);
    if message.from.as_ref().is_some_and(|user| user.is_bot) {
        return;
    }
    state.activity_revision.fetch_add(1, Ordering::Relaxed);
    *state.last_activity.lock().await = Instant::now();
    let key = ConversationKey {
        chat_id: message.chat.id,
        user_id,
    };

    let command = command_for(&text, &state.bot_username).or_else(|| {
        strip_bot_mention(&text, &state.bot_username)
            .and_then(|stripped| command_for(&stripped, &state.bot_username))
    });
    let Some(command) = command else {
        if !should_process_message(&state, &message, &text) {
            return;
        }
        let prompt = strip_bot_mention(&text, &state.bot_username);
        let prompt = prompt.as_deref().unwrap_or(&text).trim();
        if prompt.is_empty() || prompt.starts_with('/') {
            return;
        }
        start_generation(state, message, key, prompt.to_owned()).await;
        return;
    };

    match command.as_str() {
        "/start" => {
            state.telegram.send_reply(&message, START_GREETING).await;
            handle_mode_command(&state, &message, "/mode").await;
        }
        "/reset" => {
            conversation::reset(&state.conversations, key, &state.next_request_id).await;
            state
                .telegram
                .send_reply(
                    &message,
                    "Đã xóa lịch sử trò chuyện của bạn trong nhóm này.",
                )
                .await;
        }
        "/mode" => {
            handle_mode_command(&state, &message, &text).await;
        }
        "/stop" => {
            stop_generation(&state, key).await;
            state
                .telegram
                .send_reply(&message, "Đã dừng yêu cầu đang xử lý của bạn.")
                .await;
        }
        _ => {}
    }
}

fn should_process_message(state: &AppState, message: &TelegramMessage, text: &str) -> bool {
    if message.chat.kind == "private" {
        return true;
    }
    if strip_bot_mention(text, &state.bot_username).is_some() {
        return true;
    }
    if message
        .reply_to_message
        .as_ref()
        .and_then(|reply| reply.from.as_ref())
        .is_some_and(|user| {
            user.is_bot
                && user
                    .username
                    .as_deref()
                    .is_some_and(|username| username.eq_ignore_ascii_case(&state.bot_username))
        })
    {
        return true;
    }
    state.group_respond_to_all
}

fn command_for(text: &str, bot_username: &str) -> Option<String> {
    let token = text.split_whitespace().next()?;
    let (name, addressed_to) = token
        .split_once('@')
        .map_or((token, None), |(name, username)| (name, Some(username)));
    if addressed_to.is_some_and(|username| !username.eq_ignore_ascii_case(bot_username)) {
        return None;
    }
    ["start", "stop", "reset", "mode"]
        .into_iter()
        .map(|name| format!("/{name}"))
        .find(|command| name.eq_ignore_ascii_case(command))
}

fn strip_bot_mention(text: &str, bot_username: &str) -> Option<String> {
    let mention = format!("@{bot_username}");
    for (start, _) in text.char_indices().filter(|(_, ch)| *ch == '@') {
        let end = start + mention.len();
        let Some(candidate) = text.get(start..end) else {
            continue;
        };
        let before_is_boundary = start == 0
            || !text[..start]
                .chars()
                .last()
                .is_some_and(|ch| ch.is_alphanumeric() || ch == '_');
        let after_is_boundary = !text
            .get(end..)
            .and_then(|tail| tail.chars().next())
            .is_some_and(|ch| ch.is_alphanumeric() || ch == '_');
        if candidate.eq_ignore_ascii_case(&mention) && before_is_boundary && after_is_boundary {
            return Some(format!("{}{}", &text[..start], &text[end..]));
        }
    }
    None
}

async fn handle_mode_command(state: &AppState, message: &TelegramMessage, text: &str) {
    let normalized =
        strip_bot_mention(text, &state.bot_username).unwrap_or_else(|| text.to_owned());
    let mut parts = normalized.split_whitespace();
    let _command = parts.next();
    let Some(requested_mode) = parts.next() else {
        let current = *state.current_mode.lock().await;
        let mut saved_modes = HashMap::new();
        if let Some(store) = &state.memory_store {
            match store.list_modes().await {
                Ok(modes) => {
                    for stored in modes {
                        saved_modes.insert(stored.mode, stored.saved_at);
                    }
                }
                Err(error) => {
                    state
                        .telegram
                        .send_reply(
                            message,
                            &format!("Không thể đọc danh sách mode từ R2: {error}"),
                        )
                        .await;
                    return;
                }
            }
        }
        let mut lines = vec!["Các mode (dùng /mode <tên>):".to_owned()];
        for mode in Mode::ALL {
            let marker = if mode == current {
                " (đang dùng)"
            } else {
                ""
            };
            let saved = saved_modes
                .get(&mode)
                .map(|date| format!(" — lưu lần cuối {}", date.format("%Y-%m-%d %H:%M UTC")))
                .unwrap_or_else(|| " — chưa có bản lưu".to_owned());
            lines.push(format!(
                "{} ({}){marker}{saved}",
                mode.label(),
                mode.description()
            ));
        }
        state.telegram.send_reply(message, &lines.join("\n")).await;
        return;
    };

    let target = match requested_mode.parse::<Mode>() {
        Ok(mode) => mode,
        Err(_) => {
            state
                .telegram
                .send_reply(
                    message,
                    "Mode không hợp lệ. Chọn recent, academic, rules hoặc member.",
                )
                .await;
            return;
        }
    };
    let _mode_transition = state.mode_transition.write().await;
    let current = *state.current_mode.lock().await;
    if target == current {
        state
            .telegram
            .send_reply(message, &format!("Mode hiện tại đã là {}.", target.label()))
            .await;
        return;
    }

    match create_mode_snapshot(state, current).await {
        Ok(_) => {}
        Err(error) => {
            state
                .telegram
                .send_reply(
                    message,
                    &format!("Không thể tóm tắt/lưu mode hiện tại: {error}"),
                )
                .await;
            return;
        }
    }
    let target_summary = match load_mode_summary_value(state, target).await {
        Ok(summary) => summary,
        Err(error) => {
            state
                .telegram
                .send_reply(message, &format!("Không thể tải mode đã chọn: {error}"))
                .await;
            return;
        }
    };
    *state.current_mode.lock().await = target;
    *state.mode_summary.lock().await = target_summary;
    state.mode_epoch.fetch_add(1, Ordering::Relaxed);
    state.conversations.lock().await.clear();

    let persistence_note = if state.memory_store.is_none() {
        " R2 chưa được cấu hình nên bản tóm tắt chỉ nằm trong RAM."
    } else {
        ""
    };
    state
        .telegram
        .send_reply(
            message,
            &format!(
                "Đã chuyển sang mode {}.{}",
                target.label(),
                persistence_note
            ),
        )
        .await;
}

async fn active_system_prompt(state: &AppState) -> String {
    let mode = *state.current_mode.lock().await;
    let summary = state.mode_summary.lock().await.clone();
    match summary {
        Some(summary) if !summary.trim().is_empty() => format!(
            "Bạn là trợ lý hữu ích trong một nhóm Telegram. Trả lời bằng ngôn ngữ người dùng đang sử dụng, rõ ràng và súc tích.\n{}\nNgữ cảnh đã lưu:\n{}",
            mode.system_prompt(),
            summary
        ),
        _ => format!(
            "Bạn là trợ lý hữu ích trong một nhóm Telegram. Trả lời bằng ngôn ngữ người dùng đang sử dụng, rõ ràng và súc tích.\n{}",
            mode.system_prompt()
        ),
    }
}

async fn load_mode_summary(
    state: &AppState,
    mode: Mode,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    *state.mode_summary.lock().await = load_mode_summary_value(state, mode).await?;
    Ok(())
}

async fn load_mode_summary_value(
    state: &AppState,
    mode: Mode,
) -> Result<Option<String>, Box<dyn Error + Send + Sync>> {
    let (Some(store), Some(key)) = (&state.memory_store, &state.memory_key) else {
        return Ok(None);
    };
    let Some(encrypted) = store.load(mode).await? else {
        return Ok(None);
    };
    let plaintext = memory::decrypt(&encrypted, key)?;
    let snapshot = MemorySnapshot::from_text(std::str::from_utf8(&plaintext)?)?;
    if snapshot.mode != mode {
        return Err("saved summary mode does not match the selected mode".into());
    }
    Ok(Some(snapshot.summary))
}

async fn create_mode_snapshot(
    state: &AppState,
    mode: Mode,
) -> Result<bool, Box<dyn Error + Send + Sync>> {
    let conversations = state.conversations.lock().await;
    let transcripts = conversations
        .iter()
        .filter(|(_, conversation)| !conversation.messages.is_empty())
        .map(|(key, conversation)| {
            serde_json::json!({
                "chat_id": key.chat_id,
                "user_id": key.user_id,
                "messages": conversation.messages,
            })
        })
        .collect::<Vec<_>>();
    drop(conversations);
    if transcripts.is_empty() {
        return Ok(false);
    }

    let transcript_text = serde_json::to_string(&transcripts)?;
    let previous_summary = state.mode_summary.lock().await.clone();
    let input = previous_summary.map_or(transcript_text.clone(), |summary| {
        format!("Ngữ cảnh đã lưu trước đó:\n{summary}\nCác hội thoại mới:\n{transcript_text}")
    });
    let summary = summarize_in_chunks(state, mode, &input).await?;
    *state.mode_summary.lock().await = Some(summary.clone());

    let (Some(store), Some(key)) = (&state.memory_store, &state.memory_key) else {
        return Ok(false);
    };
    let version = match store.load(mode).await? {
        Some(encrypted) => {
            let plaintext = memory::decrypt(&encrypted, key)?;
            MemorySnapshot::from_text(std::str::from_utf8(&plaintext)?)?
                .version
                .saturating_add(1)
        }
        None => 1,
    };
    let snapshot = MemorySnapshot {
        mode,
        saved_at: Utc::now(),
        version,
        summary,
    };
    let encrypted = memory::encrypt(snapshot.to_text().as_bytes(), key)?;
    store.save(&snapshot, encrypted).await?;
    info!(
        "Saved encrypted memory for mode {} (version {})",
        mode.label(),
        snapshot.version
    );
    Ok(true)
}

async fn summarize_in_chunks(
    state: &AppState,
    mode: Mode,
    input: &str,
) -> Result<String, Box<dyn Error + Send + Sync>> {
    let mut chunks = split_summary_input(input);
    loop {
        let mut summaries = Vec::with_capacity(chunks.len());
        for chunk in chunks {
            let history = [ChatMessage {
                role: "user".to_owned(),
                content: format!(
                    "Tóm tắt ngữ cảnh của mode {} từ phần hội thoại dưới đây:\n{}",
                    mode.label(),
                    chunk
                ),
            }];
            let summary = providers::ask(
                &state.http,
                &state.providers,
                &state.next_provider,
                &history,
                SUMMARY_SYSTEM_PROMPT,
            )
            .await
            .map_err(|_| "all configured providers failed to summarize the conversation history")?;
            summaries.push(summary);
        }
        if summaries.len() == 1 {
            return Ok(summaries.remove(0));
        }
        chunks = split_summary_input(&summaries.join("\n"));
    }
}

fn split_summary_input(text: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut start = 0;
    let mut chars_in_chunk = 0;
    for (index, _) in text.char_indices() {
        if chars_in_chunk == MAX_SUMMARY_INPUT_CHARS {
            chunks.push(text[start..index].to_owned());
            start = index;
            chars_in_chunk = 0;
        }
        chars_in_chunk += 1;
    }
    if start < text.len() {
        chunks.push(text[start..].to_owned());
    }
    if chunks.is_empty() {
        chunks.push(String::new());
    }
    chunks
}

async fn monitor_memory(state: AppState) {
    let mut system = System::new();
    let mut ram_threshold_reached = false;
    loop {
        tokio::time::sleep(MEMORY_POLL_INTERVAL).await;
        if state.memory_store.is_none() {
            continue;
        }
        system.refresh_memory();
        let ram_is_high = system.used_memory() >= RAM_THRESHOLD_BYTES;
        if !ram_is_high {
            ram_threshold_reached = false;
        }
        let ram_due = ram_is_high && !ram_threshold_reached;
        let idle_revision = state.activity_revision.load(Ordering::Relaxed);
        let idle_due = state.last_activity.lock().await.elapsed() >= MEMORY_IDLE_LIMIT
            && idle_revision != state.last_snapshot_revision.load(Ordering::Relaxed);
        if ram_due || idle_due {
            if ram_due {
                ram_threshold_reached = true;
            }
            let _mode_transition = state.mode_transition.write().await;
            let current_revision = state.activity_revision.load(Ordering::Relaxed);
            let idle_still_due = state.last_activity.lock().await.elapsed() >= MEMORY_IDLE_LIMIT
                && current_revision != state.last_snapshot_revision.load(Ordering::Relaxed);
            if ram_due || idle_still_due {
                let mode = *state.current_mode.lock().await;
                if let Err(error) = create_mode_snapshot(&state, mode).await {
                    warn!("Scheduled memory snapshot failed: {error}");
                }
                state
                    .last_snapshot_revision
                    .store(current_revision, Ordering::Relaxed);
            }
        }
    }
}

async fn start_generation(
    state: AppState,
    message: TelegramMessage,
    key: ConversationKey,
    prompt: String,
) {
    let request_id = state.next_request_id.fetch_add(1, Ordering::Relaxed);
    let task_state = state.clone();
    let (start_sender, start_receiver) = oneshot::channel();
    let task = tokio::spawn(async move {
        if start_receiver.await.is_ok() {
            generate_and_reply(task_state, message, key, prompt, request_id).await;
        }
    });
    state
        .active_requests
        .lock()
        .await
        .entry(key)
        .or_default()
        .push(ActiveRequest {
            id: request_id,
            abort: task.abort_handle(),
        });
    let _ = start_sender.send(());
}

async fn generate_and_reply(
    state: AppState,
    message: TelegramMessage,
    key: ConversationKey,
    prompt: String,
    request_id: u64,
) {
    let turn_lock = {
        let mut locks = state.turn_locks.lock().await;
        locks
            .entry(key)
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    };
    let _turn_guard: OwnedMutexGuard<()> = turn_lock.lock_owned().await;
    let _mode_transition = state.mode_transition.read().await;
    let epoch = {
        let mut conversations = state.conversations.lock().await;
        let conversation = conversations.entry(key).or_default();
        conversation.last_used = request_id;
        let epoch = conversation.epoch;
        prune_conversations(&mut conversations);
        epoch
    };
    let mut history = state
        .conversations
        .lock()
        .await
        .get(&key)
        .map(|conversation| conversation.messages.iter().cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    history.push(ChatMessage {
        role: "user".to_owned(),
        content: prompt.clone(),
    });

    state
        .telegram
        .send_chat_action(message.chat.id, "typing")
        .await;
    let mode_epoch = state.mode_epoch.load(Ordering::Relaxed);
    let system_prompt = active_system_prompt(&state).await;
    match providers::ask(
        &state.http,
        &state.providers,
        &state.next_provider,
        &history,
        &system_prompt,
    )
    .await
    {
        Ok(answer) => {
            if state.mode_epoch.load(Ordering::Relaxed) == mode_epoch {
                let answer = truncate_for_telegram(&answer);
                {
                    let mut conversations = state.conversations.lock().await;
                    let conversation = conversations.entry(key).or_default();
                    if conversation.epoch == epoch {
                        conversation.messages.push_back(ChatMessage {
                            role: "user".to_owned(),
                            content: prompt,
                        });
                        conversation.messages.push_back(ChatMessage {
                            role: "assistant".to_owned(),
                            content: answer.clone(),
                        });
                        while conversation.messages.len() > HISTORY_MESSAGES {
                            conversation.messages.pop_front();
                        }
                        conversation.last_used = request_id;
                        prune_conversations(&mut conversations);
                    }
                }
                state.telegram.send_reply(&message, &answer).await;
            }
        }
        Err(()) => {
            if state.mode_epoch.load(Ordering::Relaxed) == mode_epoch {
                warn!("All configured chat providers failed for a request");
                state
                    .telegram
                    .send_reply(
                        &message,
                        "Mình chưa thể xử lý yêu cầu lúc này. Bạn thử lại sau nhé.",
                    )
                    .await;
            }
        }
    }
    let mut active = state.active_requests.lock().await;
    if let Some(requests) = active.get_mut(&key) {
        requests.retain(|request| request.id != request_id);
        if requests.is_empty() {
            active.remove(&key);
        }
    }
}

async fn stop_generation(state: &AppState, key: ConversationKey) {
    if let Some(requests) = state.active_requests.lock().await.remove(&key) {
        for request in requests {
            request.abort.abort();
        }
    }
}

fn truncate_for_telegram(text: &str) -> String {
    let mut chars = text.chars();
    let truncated: String = chars.by_ref().take(MAX_TELEGRAM_CHARS).collect();
    if chars.next().is_some() {
        format!("{truncated}…")
    } else {
        truncated
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_allow_bot_address_and_reject_other_bots() {
        assert_eq!(
            command_for("/start", "tenno_bot"),
            Some("/start".to_owned())
        );
        assert_eq!(
            command_for("/reset@TENNO_BOT extra", "tenno_bot"),
            Some("/reset".to_owned())
        );
        assert_eq!(
            command_for("/mode@TENNO_BOT academic", "tenno_bot"),
            Some("/mode".to_owned())
        );
        assert_eq!(command_for("/stop@another_bot", "tenno_bot"), None);
        assert_eq!(command_for("/stopping", "tenno_bot"), None);
        let addressed = strip_bot_mention("@tenno_bot /start", "tenno_bot")
            .and_then(|text| command_for(&text, "tenno_bot"));
        assert_eq!(addressed, Some("/start".to_owned()));
    }

    #[test]
    fn bot_mention_is_removed_only_at_username_boundaries() {
        assert_eq!(
            strip_bot_mention("hey @Tenno_bot hỏi cái này", "tenno_bot"),
            Some("hey  hỏi cái này".to_owned())
        );
        assert_eq!(strip_bot_mention("hi @tenno_bot2", "tenno_bot"), None);
        assert_eq!(strip_bot_mention("email x@tenno_bot", "tenno_bot"), None);
    }

    #[test]
    fn telegram_response_is_truncated_by_characters() {
        let response = truncate_for_telegram(&"a".repeat(MAX_TELEGRAM_CHARS + 10));
        assert_eq!(response.chars().count(), MAX_TELEGRAM_CHARS + 1);
        assert!(response.ends_with('…'));
    }

    #[test]
    fn summary_input_chunks_respect_character_limit_and_utf8_boundaries() {
        let chunks = split_summary_input(&"é".repeat(MAX_SUMMARY_INPUT_CHARS + 3));
        assert_eq!(
            chunks
                .iter()
                .map(|chunk| chunk.chars().count())
                .collect::<Vec<_>>(),
            [MAX_SUMMARY_INPUT_CHARS, 3]
        );
        assert_eq!(chunks.join(""), "é".repeat(MAX_SUMMARY_INPUT_CHARS + 3));
    }
}
