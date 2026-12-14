use std::collections::VecDeque;

use serde::Deserialize;

use super::notifications::{NotificationButton, MAX_ACTIONS};
use crate::{locale::Locale, messages::engine::hash_key, outlet::Passing};

pub const ACTION_EVENT: &str = "messages.noticeAction";
pub const ID_PREFIX: &str = "notice:";
const CHOICE_PREFIX: &str = "choice-";
const MAX_BUTTON_TITLE: usize = 40;
const KEPT: usize = 128;
const TWIN_WITHIN_MS: i64 = 10_000;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct MessageNotice {
    pub sender: String,
    pub title: String,
    pub body: String,
    pub actions: Vec<String>,
    pub brief: bool,
}

impl MessageNotice {
    pub fn route(&self, passing: Passing) -> Passing {
        match passing {
            Passing::Toast if self.brief => Passing::Held,
            _ => passing,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cover {
    pub locked: bool,
    pub hide_content: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeToast {
    pub id: String,
    pub title: String,
    pub body: String,
    pub actions: Vec<NotificationButton>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Click {
    OpenPage { plugin_id: String },
    Press { sender: String, action: String },
}

pub fn named_title(plugin_name: Option<&str>, title: &str) -> String {
    match plugin_name.map(str::trim).filter(|name| !name.is_empty() && !title.contains(name)) {
        Some(name) => format!("{name} · {title}"),
        None => title.to_owned(),
    }
}

fn hidden_text(locale: Locale) -> (&'static str, &'static str) {
    match locale {
        Locale::Chinese => ("插件提醒", "有一条新提醒"),
        Locale::English => ("Plugin notice", "1 new notice"),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Sent {
    id: String,
    plugin_id: String,
    sender: String,
    title: String,
    body: String,
    actions: Vec<String>,
    at: i64,
}

#[derive(Debug, Default)]
pub struct SentNotices {
    kept: VecDeque<Sent>,
}

impl SentNotices {
    pub const fn new() -> Self {
        Self { kept: VecDeque::new() }
    }

    pub fn compose(&mut self, plugin_id: &str, plugin_name: Option<&str>, notice: MessageNotice, cover: Cover, locale: Locale, now: i64) -> NoticeToast {
        let title = named_title(plugin_name, notice.title.trim());
        let id = format!("{ID_PREFIX}{plugin_id}:{}", hash_key(&format!("{title}\n{}", notice.body)));
        let actions: Vec<String> = notice.actions.into_iter().filter(|action| !action.trim().is_empty()).take(MAX_ACTIONS).collect();
        let buttons = if cover.locked {
            Vec::new()
        } else {
            let button = |(index, action): (usize, &String)| NotificationButton { id: format!("{CHOICE_PREFIX}{index}"), title: action.chars().take(MAX_BUTTON_TITLE).collect() };
            actions.iter().enumerate().map(button).collect()
        };
        let (shown_title, shown_body) = if cover.locked && cover.hide_content {
            let (fallback, body) = hidden_text(locale);
            (plugin_name.map(str::trim).filter(|name| !name.is_empty()).unwrap_or(fallback).to_owned(), body.to_owned())
        } else {
            (title.clone(), notice.body.clone())
        };
        self.forget(&id);
        if self.kept.len() >= KEPT {
            self.kept.pop_front();
        }
        self.kept.push_back(Sent { id: id.clone(), plugin_id: plugin_id.to_owned(), sender: notice.sender, title, body: notice.body, actions, at: now });
        NoticeToast { id, title: shown_title, body: shown_body, actions: buttons }
    }

    pub fn forget(&mut self, id: &str) {
        self.kept.retain(|sent| sent.id != id);
    }

    pub fn take_twin(&mut self, plugin_id: &str, title: &str, body: &str, now: i64) -> Option<String> {
        let at = self.kept.iter().position(|sent| sent.plugin_id == plugin_id && sent.title == title && sent.body == body && (0..=TWIN_WITHIN_MS).contains(&(now - sent.at)))?;
        self.kept.remove(at).map(|sent| sent.id)
    }

    pub fn click(&self, id: &str, action: Option<&str>) -> Option<Click> {
        let sent = self.kept.iter().find(|sent| sent.id == id)?;
        let Some(action) = action else {
            return Some(Click::OpenPage { plugin_id: sent.plugin_id.clone() });
        };
        let index: usize = action.strip_prefix(CHOICE_PREFIX)?.parse().ok()?;
        Some(Click::Press { sender: sent.sender.clone(), action: sent.actions.get(index)?.clone() })
    }
}

#[cfg(test)]
#[path = "message_notices_tests.rs"]
mod tests;
