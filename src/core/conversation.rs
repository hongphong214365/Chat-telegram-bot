use std::{
    collections::{HashMap, VecDeque},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

pub(crate) const HISTORY_MESSAGES: usize = 40;
pub(crate) const MAX_CONVERSATIONS: usize = 5_000;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct ConversationKey {
    pub(crate) chat_id: i64,
    pub(crate) user_id: i64,
}

#[derive(Default)]
pub(crate) struct Conversation {
    pub(crate) messages: VecDeque<ChatMessage>,
    pub(crate) epoch: u64,
    pub(crate) last_used: u64,
    pub(crate) last_activity_unix_secs: u64,
    pub(crate) memory_bytes: usize,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct ChatMessage {
    pub(crate) role: String,
    pub(crate) content: String,
}

pub(crate) type Conversations = Mutex<HashMap<ConversationKey, Conversation>>;

pub(crate) fn prune_conversations(conversations: &mut HashMap<ConversationKey, Conversation>) {
    while conversations.len() > MAX_CONVERSATIONS {
        let Some(oldest) = conversations
            .iter()
            .min_by_key(|(_, conversation)| conversation.last_used)
            .map(|(key, _)| *key)
        else {
            break;
        };
        conversations.remove(&oldest);
    }
}

pub(crate) fn push_message(conversation: &mut Conversation, message: ChatMessage) {
    conversation.memory_bytes = conversation
        .memory_bytes
        .saturating_add(message.role.len())
        .saturating_add(message.content.len());
    conversation.messages.push_back(message);
    while conversation.messages.len() > HISTORY_MESSAGES {
        if let Some(removed) = conversation.messages.pop_front() {
            conversation.memory_bytes = conversation
                .memory_bytes
                .saturating_sub(removed.role.len().saturating_add(removed.content.len()));
        }
    }
}

pub(crate) fn total_memory_bytes(conversations: &HashMap<ConversationKey, Conversation>) -> usize {
    conversations
        .values()
        .map(|conversation| conversation.memory_bytes)
        .sum()
}

pub(crate) fn prune_idle_conversations(
    conversations: &mut HashMap<ConversationKey, Conversation>,
    idle_ttl_secs: u64,
) -> usize {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    conversations.retain(|_, conversation| {
        now.saturating_sub(conversation.last_activity_unix_secs) < idle_ttl_secs
    });
    total_memory_bytes(conversations)
}

pub(crate) fn unix_timestamp_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(crate) async fn reset(
    conversations: &Conversations,
    key: ConversationKey,
    next_request_id: &AtomicU64,
) -> usize {
    let mut conversations = conversations.lock().await;
    let conversation = conversations.entry(key).or_default();
    conversation.messages.clear();
    conversation.memory_bytes = 0;
    conversation.epoch = conversation.epoch.wrapping_add(1);
    conversation.last_used = next_request_id.fetch_add(1, Ordering::Relaxed);
    conversation.last_activity_unix_secs = unix_timestamp_secs();
    prune_conversations(&mut conversations);
    total_memory_bytes(&conversations)
}
