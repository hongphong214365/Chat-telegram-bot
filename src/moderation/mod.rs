use std::collections::{HashSet, VecDeque};

use tokio::sync::Mutex;

const LOCAL_PROFANITY_WORDS: &[&str] = &[
    "đéo", "địt", "đụ", "lồn", "cặc", "fuck", "shit", "bitch", "asshole",
];

#[derive(Clone, Debug)]
pub(crate) struct PassiveMessage {
    pub(crate) id: String,
    pub(crate) user_id: i64,
    pub(crate) username: Option<String>,
    pub(crate) timestamp: i64,
    pub(crate) text: String,
    pub(crate) local_match: bool,
}

#[derive(Default)]
pub(crate) struct ModerationQueue {
    pending: Mutex<VecDeque<PassiveMessage>>,
}

impl ModerationQueue {
    pub(crate) async fn enqueue(&self, mut message: PassiveMessage) {
        message.local_match = contains_local_profanity(&message.text);
        self.pending.lock().await.push_back(message);
    }

    pub(crate) async fn len(&self) -> usize {
        self.pending.lock().await.len()
    }

    pub(crate) async fn take_batch(&self, limit: usize) -> Vec<PassiveMessage> {
        let mut pending = self.pending.lock().await;
        let count = limit.min(pending.len());
        pending.drain(..count).collect()
    }
}

pub(crate) fn flagged_messages(
    batch: &[PassiveMessage],
    ai_ids: &HashSet<String>,
) -> Vec<PassiveMessage> {
    batch
        .iter()
        .filter(|message| message.local_match || ai_ids.contains(&message.id))
        .cloned()
        .collect()
}

fn contains_local_profanity(text: &str) -> bool {
    text.to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .any(|word| LOCAL_PROFANITY_WORDS.contains(&word))
}

#[cfg(test)]
mod tests {
    use super::{PassiveMessage, contains_local_profanity, flagged_messages};
    use std::collections::HashSet;

    fn message(id: &str, text: &str, local_match: bool) -> PassiveMessage {
        PassiveMessage {
            id: id.to_owned(),
            user_id: 1,
            username: None,
            timestamp: 0,
            text: text.to_owned(),
            local_match,
        }
    }

    #[test]
    fn local_word_list_matches_terms_without_matching_substrings() {
        assert!(contains_local_profanity("Đéo được nói vậy!"));
        assert!(!contains_local_profanity("shitty"));
    }

    #[test]
    fn report_selection_unions_local_and_ai_flags_only_for_known_ids() {
        let batch = [message("local", "text", true), message("ai", "text", false)];
        let ai_ids = HashSet::from(["ai".to_owned(), "unknown".to_owned()]);
        let flagged = flagged_messages(&batch, &ai_ids);
        assert_eq!(
            flagged
                .iter()
                .map(|message| message.id.as_str())
                .collect::<Vec<_>>(),
            ["local", "ai"]
        );
    }
}
