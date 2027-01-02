use std::collections::VecDeque;

use app_kit::{Tone, icon::IconSource};
use app_shell_core::{
    arbiter::banner::Closed,
    open::session::OpenedBy,
};
use gpui::{Context, SharedString, Window};

use super::{Island, now};
use crate::host::{HoverEntry, Notice};

const KEY: &str = "fuyu#missed";
const MOST: usize = 20;
const LOOKED_MS: f64 = 800.0;

struct Missed {
    key: SharedString,
    plugin: String,
    title: String,
    body: String,
    icon: Option<IconSource>,
    page: Option<SharedString>,
}

#[derive(Default)]
pub(super) struct Missing {
    list: VecDeque<Missed>,
    made: u64,
    looked: Vec<SharedString>,
    since: Option<f64>,
    fresh: bool,
}

impl Missing {
    pub(super) fn stopped(&mut self, plugin: &str) {
        let before = self.list.len();
        self.list.retain(|one| one.plugin != plugin);
        self.fresh |= self.list.len() != before;
    }

    fn forget(&mut self, keys: &[SharedString]) {
        if keys.iter().any(|key| key == KEY) {
            self.list.clear();
        } else {
            self.list.retain(|one| !keys.contains(&one.key));
        }
    }
}

pub(super) fn is_missed(key: &str) -> bool {
    key.starts_with(KEY)
}

fn card(one: &Missed) -> HoverEntry {
    let (title, body) = if one.title.is_empty() { (&one.body, "") } else { (&one.title, one.body.as_str()) };
    HoverEntry {
        key: one.key.clone(),
        plugin: one.key.clone(),
        title: title.clone().into(),
        body: body.to_owned().into(),
        icon: one.icon.clone().or_else(|| Some(IconSource::Name("bell".into()))),
        tone: Tone::Info,
        page: one.page.clone(),
        ..HoverEntry::default()
    }
}

impl Island {
    pub(crate) fn has_missed(&self) -> bool {
        !self.missing.list.is_empty()
    }

    pub(super) fn note_missed(&mut self, notice: &Notice, why: Closed) {
        let seen = self.closed.touched || self.panel_in_sight() || self.is_read(&notice.banner);
        if self.reminders.settings.missed && why == Closed::Expired && !seen && !notice.banner.stays() {
            self.keep_missed(notice);
        }
    }

    pub(super) fn keep_missed(&mut self, notice: &Notice) {
        let banner = &notice.banner;
        if self.picture.is_some() || self.is_brief(banner) || banner.title.is_empty() && banner.body.is_empty() {
            return;
        }
        let page = notice.page.clone().filter(|key| self.entry(key).is_some()).or_else(|| self.page_of(&banner.plugin));
        self.missing.list.truncate(MOST - 1);
        self.missing.made += 1;
        self.missing.fresh = true;
        self.missing.list.push_front(Missed {
            key: format!("{KEY}/{}", self.missing.made).into(),
            plugin: banner.plugin.clone(),
            title: banner.title.clone(),
            body: banner.body.clone(),
            icon: notice.icon.clone(),
            page,
        });
    }

    pub(super) fn missed_cards(&self) -> Vec<HoverEntry> {
        if self.is_glance_paged() {
            return self.missing.list.iter().map(card).collect();
        }
        let others = self.missing.list.len().saturating_sub(1);
        self.missing.list.front().map(|first| HoverEntry {
            key: KEY.into(),
            plugin: KEY.into(),
            badge: if others > 0 { format!("+{others}").into() } else { SharedString::default() },
            ..card(first)
        }).into_iter().collect()
    }

    pub(super) fn follow_missed(&mut self, cx: &mut Context<Self>) {
        let at = now(cx);
        if std::mem::take(&mut self.missing.fresh) {
            self.sync_hover_entries(cx);
        }
        let mut shown = self.peek.seen.iter().filter(|key| is_missed(key)).peekable();
        if shown.peek().is_some() {
            for key in shown {
                if !self.missing.looked.contains(key) {
                    self.missing.looked.push(key.clone());
                }
            }
            self.missing.since.get_or_insert(at);
            return;
        }
        let looked = std::mem::take(&mut self.missing.looked);
        if self.missing.since.take().is_some_and(|since| at - since >= LOOKED_MS) {
            self.missing.forget(&looked);
            self.sync_hover_entries(cx);
        }
    }

    pub(super) fn open_missed(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let named = self.missing.list.iter().find(|one| one.key == *key).or_else(|| self.missing.list.front());
        let page = named.and_then(|one| one.page.clone());
        self.missing.forget(std::slice::from_ref(key));
        self.sync_hover_entries(cx);
        self.open_at(page.as_deref(), OpenedBy::Click, window, cx);
    }
}
