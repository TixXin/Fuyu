use std::sync::{Mutex, PoisonError};

use app_shell_core::arbiter::notices::{Mode, Notices};
use app_shell_settings::{NoticeEdit, NoticeSave, NoticeSaveError, Offer};

use super::{clock, offer, words};

pub(super) struct Sample {
    values: Mutex<Notices>,
    unread: bool,
    pub(super) sources: Vec<Offer>,
}

impl Sample {
    pub(super) fn new(empty: bool) -> Self {
        let scene = std::env::var("FUYU_DEMO_NOTICES").unwrap_or_default();
        let mut values = Notices {
            paused: matches!(scene.as_str(), "paused" | "paused-panel"),
            mode: match scene.as_str() {
                "panel" | "paused-panel" => Mode::Panel,
                "line" => Mode::Line,
                _ => Mode::Banner,
            },
            ..Notices::default()
        };
        values.set_source("@pine/timer", "end", Some(false));
        values.set_source("demo/calendar", "start", Some(true));
        let sources = if empty || scene == "empty" {
            Vec::new()
        } else {
            let ended = words("倒计时结束", "Countdown finished");
            vec![
                offer("@lake/timer#end", ended.clone(), clock()),
                offer("@pine/timer#end", ended, clock()),
                offer("demo/calendar#start", words("日程开始", "Event starting"), words("日历", "Calendar")),
                offer("demo/calendar#invite", words("新邀请", "New invitation"), words("日历", "Calendar")),
            ]
        };
        Self { values: Mutex::new(values), unread: scene == "unread", sources }
    }

    pub(super) fn read(&self) -> (Notices, Option<String>) {
        let values = self.values.lock().unwrap_or_else(PoisonError::into_inner);
        (values.clone(), self.unread.then(|| "notices".to_owned()))
    }

    pub(super) fn edit(&self, original: &Notices, edit: &NoticeEdit) -> Result<NoticeSave, NoticeSaveError> {
        if self.unread {
            return Err(NoticeSaveError::InvalidData);
        }
        let mut values = self.values.lock().unwrap_or_else(PoisonError::into_inner);
        let mut next = values.clone();
        if let Some(mode) = edit.mode {
            next.mode = mode;
        }
        if let Some(paused) = edit.paused {
            next.paused = paused;
        }
        if let Some(seconds) = edit.panel_seconds {
            if !(3..=10).contains(&seconds) {
                return Err(NoticeSaveError::InvalidData);
            }
            next.panel_seconds = seconds;
        }
        for ((plugin, id), source) in &edit.sources {
            if let Some(enabled) = source.enabled {
                next.set_source(plugin, id, enabled);
            }
        }
        if next == *values {
            return Ok(NoticeSave::Unchanged);
        }
        if edit.mode.is_some() && original.mode != values.mode
            || edit.paused.is_some() && original.paused != values.paused
            || edit.panel_seconds.is_some() && original.panel_seconds != values.panel_seconds
            || edit.sources.keys().any(|pair| {
                original.wishes.sources_on.contains(pair) != values.wishes.sources_on.contains(pair)
                    || original.wishes.sources_off.contains(pair) != values.wishes.sources_off.contains(pair)
            })
        {
            return Err(NoticeSaveError::Conflict);
        }
        *values = next;
        Ok(NoticeSave::Saved)
    }
}
