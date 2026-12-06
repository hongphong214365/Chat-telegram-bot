use std::{
    collections::{HashMap, VecDeque},
    sync::atomic::{AtomicU64, Ordering},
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

pub(crate) async fn reset(
    conversations: &Conversations,
    key: ConversationKey,
    next_request_id: &AtomicU64,
) {
    let mut conversations = conversations.lock().await;
    let conversation = conversations.entry(key).or_default();
    conversation.messages.clear();
    conversation.epoch = conversation.epoch.wrapping_add(1);
    conversation.last_used = next_request_id.fetch_add(1, Ordering::Relaxed);
    prune_conversations(&mut conversations);
}
