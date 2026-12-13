pub const OPENED_EVENT: &str = "agent-notification-opened";
pub const TODO_OPENED_EVENT: &str = "todo-notification-opened";
pub const MAX_TAG: usize = 64;
pub const KEPT: usize = 8;
pub const TODO_GROUP: &str = "todos";
pub const TODO_TAG_PREFIX: &str = "todo:";

pub fn opened_event_for_tag(tag: &str) -> &'static str {
    if tag.starts_with(TODO_TAG_PREFIX) {
        TODO_OPENED_EVENT
    } else {
        OPENED_EVENT
    }
}

pub fn opened_event_for_group(group: &str) -> &'static str {
    if group == TODO_GROUP {
        TODO_OPENED_EVENT
    } else {
        OPENED_EVENT
    }
}

pub fn keep_shown<T>(shown: &mut Vec<(&'static str, T)>, group: &'static str, item: T) {
    if shown.iter().filter(|(kept, _)| *kept == group).count() >= KEPT {
        if let Some(oldest) = shown.iter().position(|(kept, _)| *kept == group) {
            shown.remove(oldest);
        }
    }
    shown.push((group, item));
}

pub fn valid(tag: &str, title: &str, body: &str) -> bool {
    !tag.is_empty() && tag.len() <= MAX_TAG && !title.is_empty() && title.len() <= 512 && body.len() <= 4096
}

pub fn valid_agent(tag: &str, title: &str, body: &str) -> bool {
    valid(tag, title, body) && !tag.starts_with(TODO_TAG_PREFIX)
}

#[cfg(test)]
mod tests {
    use super::{keep_shown, opened_event_for_group, opened_event_for_tag, valid, valid_agent, KEPT, OPENED_EVENT, TODO_GROUP, TODO_OPENED_EVENT};

    #[test]
    fn rejects_empty_or_oversized_input() {
        assert!(valid("claude:1", "Claude", ""));
        assert!(!valid("", "Claude", "body"));
        assert!(!valid(&"x".repeat(65), "Claude", "body"));
        assert!(!valid("claude:1", "", "body"));
        assert!(!valid("claude:1", "Claude", &"x".repeat(4097)));
    }

    #[test]
    fn agent_notify_rejects_todo_prefixed_tags() {
        assert!(!valid_agent("todo:123", "Claude", "body"));
        assert!(valid_agent("claude:123", "Claude", "body"));
        assert!(valid("todo:123", "Todo", "body"));
    }

    #[test]
    fn routes_opened_event_by_tag_prefix() {
        assert_eq!(opened_event_for_tag("todo:12345678"), TODO_OPENED_EVENT);
        assert_eq!(opened_event_for_tag("claude:session-1"), OPENED_EVENT);
        assert_eq!(opened_event_for_group(TODO_GROUP), TODO_OPENED_EVENT);
        assert_eq!(opened_event_for_group("agent"), OPENED_EVENT);
    }

    #[test]
    fn a_burst_of_todo_toasts_keeps_every_agent_toast_clickable() {
        let mut shown = Vec::new();
        for index in 0..KEPT {
            keep_shown(&mut shown, "agent", index);
        }
        for index in 100..120 {
            keep_shown(&mut shown, TODO_GROUP, index);
        }
        let of = |shown: &[(&str, usize)], group: &str| {
            shown.iter().filter(|(kept, _)| *kept == group).map(|(_, item)| *item).collect::<Vec<_>>()
        };
        assert_eq!(of(&shown, "agent"), (0..KEPT).collect::<Vec<_>>());
        assert_eq!(of(&shown, TODO_GROUP), (120 - KEPT..120).collect::<Vec<_>>());
        keep_shown(&mut shown, "agent", 50);
        assert_eq!(of(&shown, "agent"), (1..KEPT).chain([50]).collect::<Vec<_>>());
        assert_eq!(of(&shown, TODO_GROUP).len(), KEPT);
    }
}
