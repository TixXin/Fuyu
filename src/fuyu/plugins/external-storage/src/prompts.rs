use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::model::{ExternalDrive, PendingPrompt, PromptAnswer};

pub const PROMPT_DURATION_MS: u64 = 15_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncEffect {
    pub removed_ids: Vec<String>,
    pub shown: Option<PendingPrompt>,
    pub hide_banner: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RespondEffect {
    pub accepted: bool,
    pub snooze_ms: Option<u64>,
    pub next_prompt: Option<PendingPrompt>,
    pub hide_banner: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PromptTracker {
    known: BTreeSet<String>,
    dismissed: BTreeSet<String>,
    snoozed_until: BTreeMap<String, u64>,
    #[serde(skip)]
    current: Option<PendingPrompt>,
    #[serde(skip)]
    waiting: VecDeque<ExternalDrive>,
}

impl PromptTracker {
    pub fn pending(&self) -> Option<&PendingPrompt> {
        self.current.as_ref()
    }

    pub fn is_dismissed(&self, drive_id: &str) -> bool {
        self.dismissed.contains(drive_id)
    }

    pub fn sync(&mut self, drives: &[ExternalDrive], initial: bool, prompt_on_insert: bool, now_ms: u64) -> SyncEffect {
        let present: BTreeSet<&str> = drives.iter().map(|drive| drive.id.as_str()).collect();
        let removed_ids: Vec<String> = self
            .known
            .iter()
            .filter(|id| !present.contains(id.as_str()))
            .cloned()
            .collect();
        for id in &removed_ids {
            self.known.remove(id);
            self.dismissed.remove(id);
            self.snoozed_until.remove(id);
        }
        self.waiting.retain(|drive| present.contains(drive.id.as_str()));

        let mut cleared = false;
        if self.current.as_ref().is_some_and(|prompt| !present.contains(prompt.drive_id.as_str())) {
            self.current = None;
            cleared = true;
        }

        for drive in drives {
            if !self.known.insert(drive.id.clone()) {
                continue;
            }
            if initial || !prompt_on_insert || self.dismissed.contains(&drive.id) {
                continue;
            }
            if !self.is_queued_or_current(&drive.id) {
                self.waiting.push_back(drive.clone());
            }
        }

        let shown = self.promote(now_ms);
        let hide_banner = cleared && shown.is_none();
        SyncEffect { removed_ids, shown, hide_banner }
    }

    pub fn respond(&mut self, drive_id: &str, answer: PromptAnswer, snooze_ms: u64, now_ms: u64) -> RespondEffect {
        if drive_id.is_empty() {
            return RespondEffect::default();
        }
        let was_current = self.current.as_ref().is_some_and(|prompt| prompt.drive_id == drive_id);
        let was_waiting = self.waiting.iter().any(|drive| drive.id == drive_id);
        if !was_current && !was_waiting && !self.known.contains(drive_id) {
            return RespondEffect::default();
        }
        self.waiting.retain(|drive| drive.id != drive_id);
        if was_current {
            self.current = None;
        }
        let mut schedule = None;
        match answer {
            PromptAnswer::Yes => {
                self.dismissed.remove(drive_id);
                self.snoozed_until.remove(drive_id);
            }
            PromptAnswer::No => {
                self.dismissed.insert(drive_id.to_owned());
                self.snoozed_until.remove(drive_id);
            }
            PromptAnswer::Snooze => {
                self.dismissed.remove(drive_id);
                self.snoozed_until.insert(drive_id.to_owned(), now_ms.saturating_add(snooze_ms));
                schedule = Some(snooze_ms);
            }
        }
        let next_prompt = if was_current { self.promote(now_ms) } else { None };
        let hide_banner = was_current && next_prompt.is_none();
        RespondEffect {
            accepted: true,
            snooze_ms: schedule,
            next_prompt,
            hide_banner,
        }
    }

    pub fn expire_current(&mut self, drive_id: Option<&str>, now_ms: u64) -> (bool, Option<PendingPrompt>) {
        let matches = match (&self.current, drive_id) {
            (Some(current), Some(target)) => current.drive_id == target,
            (Some(_), None) => true,
            (None, _) => false,
        };
        if !matches {
            return (false, None);
        }
        self.current = None;
        let next = self.promote(now_ms);
        (true, next)
    }

    pub fn due_snooze(&mut self, drive_id: &str, drives: &[ExternalDrive], prompt_on_insert: bool, now_ms: u64) -> Option<PendingPrompt> {
        let until = self.snoozed_until.get(drive_id).copied()?;
        if now_ms < until {
            return None;
        }
        self.snoozed_until.remove(drive_id);
        if !prompt_on_insert || self.dismissed.contains(drive_id) {
            return None;
        }
        let drive = drives.iter().find(|drive| drive.id == drive_id)?;
        if !self.is_queued_or_current(&drive.id) {
            self.waiting.push_back(drive.clone());
        }
        self.promote(now_ms)
    }

    pub fn clear_pending_when_disabled(&mut self) -> bool {
        self.waiting.clear();
        self.snoozed_until.clear();
        self.current.take().is_some()
    }

    fn is_queued_or_current(&self, drive_id: &str) -> bool {
        self.current.as_ref().is_some_and(|prompt| prompt.drive_id == drive_id)
            || self.waiting.iter().any(|drive| drive.id == drive_id)
    }

    fn promote(&mut self, now_ms: u64) -> Option<PendingPrompt> {
        if self.current.is_some() {
            return None;
        }
        let drive = self.waiting.pop_front()?;
        let prompt = PendingPrompt {
            drive_id: drive.id,
            name: drive.name,
            root: drive.root,
            prompted_at: now_ms,
        };
        self.current = Some(prompt.clone());
        Some(prompt)
    }
}
