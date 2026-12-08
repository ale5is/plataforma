use std::collections::{HashSet, VecDeque};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMessage {
    pub platform: String,
    pub event_id: String,
    pub user_id: String,
    pub display_name: String,
    pub body: String,
    pub is_bot: bool,
    pub is_owner: bool,
}

pub struct MessageFeed {
    messages: VecDeque<ChatMessage>,
    seen: VecDeque<String>,
    seen_set: HashSet<String>,
    capacity: usize,
    dedupe_capacity: usize,
}

impl Default for MessageFeed {
    fn default() -> Self {
        Self::new(8)
    }
}

impl MessageFeed {
    pub fn new(capacity: usize) -> Self {
        Self {
            messages: VecDeque::new(),
            seen: VecDeque::new(),
            seen_set: HashSet::new(),
            capacity: capacity.clamp(1, 100),
            dedupe_capacity: 4096,
        }
    }

    /// Adds a provider event once. IDs are scoped by platform because providers
    /// do not share a global event-ID namespace.
    pub fn push(&mut self, message: ChatMessage) -> bool {
        if !matches!(message.platform.as_str(), "twitch" | "kick" | "youtube")
            || message.event_id.is_empty()
            || message.event_id.len() > 256
            || message.user_id.is_empty()
            || message.user_id.len() > 256
            || message.display_name.trim().is_empty()
            || message.body.trim().is_empty()
            || message.body.len() > 2048
            || message.body.chars().any(char::is_control)
        {
            return false;
        }

        let key = format!("{}:{}", message.platform, message.event_id);
        if !self.seen_set.insert(key.clone()) {
            return false;
        }
        self.seen.push_back(key.clone());
        if self.seen.len() > self.dedupe_capacity {
            if let Some(expired) = self.seen.pop_front() {
                self.seen_set.remove(&expired);
            }
        }

        self.messages.push_back(message);
        while self.messages.len() > self.capacity {
            self.messages.pop_front();
        }
        true
    }

    pub fn messages(&self) -> impl Iterator<Item = &ChatMessage> {
        self.messages.iter()
    }

    pub fn clear(&mut self) {
        self.messages.clear();
        self.seen.clear();
        self.seen_set.clear();
    }

    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity.clamp(1, 100);
        while self.messages.len() > self.capacity {
            self.messages.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(platform: &str, id: &str, body: &str) -> ChatMessage {
        ChatMessage {
            platform: platform.into(),
            event_id: id.into(),
            user_id: "viewer-1".into(),
            display_name: "Viewer".into(),
            body: body.into(),
            is_bot: false,
            is_owner: false,
        }
    }

    #[test]
    fn default_feed_has_a_usable_bounded_capacity() {
        let mut feed = MessageFeed::default();
        for index in 0..9 {
            assert!(feed.push(message("twitch", &index.to_string(), "hello")));
        }
        assert_eq!(feed.messages().count(), 8);
    }

    #[test]
    fn feed_deduplicates_provider_events_but_scopes_ids_by_platform() {
        let mut feed = MessageFeed::new(8);
        assert!(feed.push(message("twitch", "same-id", "hello")));
        assert!(!feed.push(message("twitch", "same-id", "duplicate")));
        assert!(feed.push(message("kick", "same-id", "hello from Kick")));
        assert_eq!(feed.messages().count(), 2);
    }

    #[test]
    fn feed_keeps_only_the_newest_configured_number_of_messages() {
        let mut feed = MessageFeed::new(2);
        assert!(feed.push(message("twitch", "1", "one")));
        assert!(feed.push(message("twitch", "2", "two")));
        assert!(feed.push(message("twitch", "3", "three")));
        let bodies: Vec<_> = feed.messages().map(|m| m.body.as_str()).collect();
        assert_eq!(bodies, ["two", "three"]);
        feed.set_capacity(1);
        assert_eq!(feed.messages().count(), 1);
    }

    #[test]
    fn feed_rejects_unknown_providers_empty_and_control_characters() {
        let mut feed = MessageFeed::new(8);
        assert!(!feed.push(message("discord", "1", "hello")));
        assert!(!feed.push(message("twitch", "2", "  ")));
        assert!(!feed.push(message("twitch", "3", "hello\nworld")));
        assert_eq!(feed.messages().count(), 0);
    }
}
