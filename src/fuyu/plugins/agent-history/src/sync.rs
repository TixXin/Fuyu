use std::collections::BTreeSet;

use fuyu_contracts_agents::Session;
use fuyu_contracts_agents::agents::AgentsV1;
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::timer::{After, At, Cancel, TimerV1, retry_after};
use fuyu_system_data::fs::FsV1;
use fuyu_system_legacy::LegacyV1;

use crate::day;
use crate::model::{Settings, merge_record, record_from_session};
use crate::old::Old;
use crate::store::{self, FlushJob, FlushResult, Loaded};
use crate::{Act, AgentHistory, MIDNIGHT_TIMER, Note, RETRY_TIMER, SYNC_DELAY_MS, SYNC_TIMER};

impl AgentHistory {
    pub(crate) fn arm_midnight(&self, cx: &mut Cx<Act>) {
        let at_ms = day::next_midnight_utc_ms(cx.now_ms(), self.offset_min(cx));
        let timer = cx.service::<TimerV1>();
        cx.send(async move {
            timer
                .at(
                    Caller::default(),
                    At {
                        id: MIDNIGHT_TIMER.to_owned(),
                        at_ms,
                        notice: None,
                    },
                )
                .await
        });
    }

    pub(crate) fn sync_subscription(&mut self, cx: &mut Cx<Act>) {
        let active = self.recording(cx);
        if active && self.agents_watch.is_none() {
            let watch = cx.watch(AgentsV1::sessions(), (), Act::SessionsPushed);
            self.agents_watch = Some(watch);
            self.schedule_sync(cx);
        } else if !active && let Some(watch) = self.agents_watch.take() {
            cx.unwatch(watch);
            self.sync_pending = false;
            self.sync_again = false;
            self.pending_sessions = None;
            let timer = cx.service::<TimerV1>();
            cx.send(async move {
                timer
                    .cancel(Caller::default(), Cancel { id: SYNC_TIMER.to_owned() })
                    .await
                    .map(drop)
            });
        }
    }

    pub(crate) fn schedule_sync(&mut self, cx: &mut Cx<Act>) {
        if !self.recording(cx) {
            return;
        }
        if self.sync_in_flight {
            self.sync_again = true;
            return;
        }
        if self.sync_pending {
            return;
        }
        self.sync_pending = true;
        let timer = cx.service::<TimerV1>();
        cx.send(async move {
            timer
                .after(
                    Caller::default(),
                    After {
                        id: SYNC_TIMER.to_owned(),
                        millis: SYNC_DELAY_MS,
                        notice: None,
                    },
                )
                .await
        });
    }

    pub(crate) fn schedule_retry(&mut self, cx: &mut Cx<Act>) {
        if self.retry_armed {
            return;
        }
        self.save_failures = self.save_failures.saturating_add(1);
        let millis = retry_after(self.save_failures);
        self.retry_armed = true;
        let timer = cx.service::<TimerV1>();
        cx.send(async move {
            timer
                .after(
                    Caller::default(),
                    After {
                        id: RETRY_TIMER.to_owned(),
                        millis,
                        notice: None,
                    },
                )
                .await
        });
    }

    pub(crate) fn cancel_retry(&mut self, cx: &mut Cx<Act>) {
        self.save_failures = 0;
        self.save_problem = false;
        if self.retry_armed {
            self.retry_armed = false;
            let timer = cx.service::<TimerV1>();
            cx.send(async move {
                timer
                    .cancel(Caller::default(), Cancel { id: RETRY_TIMER.to_owned() })
                    .await
                    .map(drop)
            });
        }
    }

    pub(crate) fn start_load(&mut self, cx: &mut Cx<Act>) {
        let fs = cx.service::<FsV1>();
        let timer = cx.service::<TimerV1>();
        cx.run(store::load_all(fs, timer), Act::Loaded);
    }

    pub(crate) fn start_import(&mut self, cx: &mut Cx<Act>) {
        if self.imported {
            return;
        }
        let legacy = cx.service::<LegacyV1>();
        let fs = cx.service::<FsV1>();
        let timer = cx.service::<TimerV1>();
        cx.run(crate::old::fetch(legacy, fs, timer), Act::Imported);
    }

    pub(crate) fn mark_scrub_needed(&mut self) {
        self.scrub_due = true;
        let mut touched = Vec::new();
        for (day, map) in &mut self.days {
            let mut changed = false;
            for record in map.values_mut() {
                if record.title.is_some() {
                    record.title = None;
                    changed = true;
                }
            }
            if changed {
                touched.push(day.clone());
            }
        }
        for day in touched {
            self.bump_day(&day);
        }
        let unloaded: Vec<String> = self
            .disk_days
            .iter()
            .filter(|day| !self.loaded_days.contains(*day) || self.unread.contains(*day))
            .cloned()
            .collect();
        for day in unloaded {
            self.bump_day(&day);
        }
    }

    pub(crate) fn has_any_title(&self) -> bool {
        self.days
            .values()
            .flat_map(|map| map.values())
            .any(|record| record.title.is_some())
            || self
                .disk_days
                .iter()
                .any(|day| !self.loaded_days.contains(day) || self.unread.contains(day))
    }

    pub(crate) fn purge_if_needed(&mut self, cx: &mut Cx<Act>) {
        if !self.loaded || self.hold_purge {
            return;
        }
        let settings = Settings::read(cx);
        if self.is_paused(&settings) {
            return;
        }
        let offset = self.offset_min(cx);
        let today = day::day_key(cx.now_ms(), offset);
        if self.purged_day == today {
            return;
        }
        self.purged_day = today;
        let limit = day::cutoff_day(cx.now_ms(), offset, settings.retention_days);
        let expired_disk: Vec<String> = self
            .disk_days
            .iter()
            .filter(|day| day.as_str() < limit.as_str())
            .cloned()
            .collect();
        let expired_mem: Vec<String> = self
            .days
            .keys()
            .filter(|day| day.as_str() < limit.as_str())
            .cloned()
            .collect();
        for day in &expired_mem {
            self.days.remove(day);
            self.dirty.remove(day);
            self.unread.remove(day);
            self.loaded_days.remove(day);
        }
        for day in &expired_disk {
            self.days.remove(day);
            self.dirty.remove(day);
            self.unread.remove(day);
            self.loaded_days.remove(day);
            self.disk_days.remove(day);
        }
        if !expired_disk.is_empty() {
            let fs = cx.service::<FsV1>();
            cx.run(store::purge_days(fs, expired_disk), Act::Purged);
        }
    }

    pub(crate) fn ingest_sessions(&mut self, sessions: Vec<Session>, cx: &mut Cx<Act>) {
        let settings = Settings::read(cx);
        if self.is_paused(&settings) || settings.retention_days == 0 {
            return;
        }
        let now = cx.now_ms();
        let offset = self.offset_min(cx);
        let limit = day::cutoff_day(now, offset, settings.retention_days);
        let excluded: BTreeSet<&str> = settings.excluded_providers.iter().map(String::as_str).collect();
        for session in sessions {
            if session.agent.is_empty() || session.id.is_empty() {
                continue;
            }
            if excluded.contains(session.agent.as_str()) {
                continue;
            }
            if settings.follow_hidden && !session.listed {
                continue;
            }
            if session.remote && !settings.include_remote {
                continue;
            }
            if session.updated_ms == 0 {
                continue;
            }
            let day = day::day_key(session.updated_ms, offset);
            if day < limit {
                continue;
            }
            let record = record_from_session(&session, now, day, settings.record_title);
            self.upsert(record);
        }
    }

    pub(crate) fn flush_now(&mut self, cx: &mut Cx<Act>) {
        if self.flush_in_flight || !self.loaded {
            return;
        }
        if self.scrub_due {
            let extra: Vec<String> = self
                .unread
                .iter()
                .chain(self.disk_days.iter().filter(|day| !self.loaded_days.contains(*day)))
                .cloned()
                .collect();
            for day in extra {
                self.dirty.insert(day);
            }
        }
        if self.dirty.is_empty() {
            if !self.scrub_due && self.unread.is_empty() {
                self.cancel_retry(cx);
            }
            self.update_afresh(cx);
            return;
        }
        let scrub_titles = self.scrub_due || !Settings::read(cx).record_title;
        let jobs: Vec<FlushJob> = self
            .dirty
            .iter()
            .map(|day| {
                let needs_read = self.unread.contains(day) || !self.loaded_days.contains(day);
                let records = self.days.get(day).cloned().unwrap_or_default();
                let rev = self.day_rev.get(day).copied().unwrap_or(0);
                FlushJob {
                    day: day.clone(),
                    rev,
                    needs_read,
                    records,
                }
            })
            .collect();
        self.flush_in_flight = true;
        let fs = cx.service::<FsV1>();
        let timer = cx.service::<TimerV1>();
        cx.run(store::flush_days(fs, timer, jobs, scrub_titles), Act::Flushed);
    }

    pub(crate) fn update_afresh(&mut self, cx: &mut Cx<Act>) {
        let wanted = self.brought_old && self.imported && self.dirty.is_empty() && !self.flush_in_flight && !self.save_problem;
        if wanted != self.afresh_asked {
            self.afresh_asked = wanted;
            cx.start_afresh(wanted);
        }
    }

    pub(crate) fn run_sync(&mut self, cx: &mut Cx<Act>) {
        if !self.loaded {
            self.sync_again = true;
            return;
        }
        if self.sync_in_flight {
            self.sync_again = true;
            return;
        }
        self.purge_if_needed(cx);
        if !self.recording(cx) {
            self.flush_now(cx);
            return;
        }
        if let Some(sessions) = self.pending_sessions.take() {
            self.ingest_sessions(sessions, cx);
            self.flush_now(cx);
            if self.sync_again {
                self.sync_again = false;
                self.schedule_sync(cx);
            }
            return;
        }
        self.sync_in_flight = true;
        let agents = cx.service::<AgentsV1>();
        cx.run(async move { agents.sessions(Caller::default(), ()).await }, Act::Synced);
    }

    pub(crate) fn handle_loaded(&mut self, result: Result<Loaded, Failure>, cx: &mut Cx<Act>) {
        match result {
            Ok(loaded) => {
                self.loaded = true;
                self.load_error = None;
                self.screen.note = None;
                self.disk_days.extend(loaded.disk_days);
                self.loaded_days.extend(loaded.loaded_days);
                self.unread.extend(loaded.unread);
                for (day, map) in loaded.days {
                    let entry = self.days.entry(day).or_default();
                    for (key, record) in map {
                        let next = merge_record(entry.get(&key), record);
                        entry.insert(key, next);
                    }
                }
                let settings = Settings::read(cx);
                if !settings.record_title && self.has_any_title() {
                    self.mark_scrub_needed();
                }
                self.last_record_title = Some(settings.record_title);
                self.purge_if_needed(cx);
                self.start_import(cx);
                self.sync_subscription(cx);
                if self.sync_again {
                    self.sync_again = false;
                    self.schedule_sync(cx);
                }
                self.flush_now(cx);
            }
            Err(failure) => {
                if self.loaded {
                    self.screen.note = Some(Note::Error(failure.message));
                } else {
                    self.load_error = Some(failure.message);
                }
            }
        }
    }

    pub(crate) fn handle_imported(&mut self, result: Result<Option<Old>, Failure>, cx: &mut Cx<Act>) {
        let old = match result {
            Ok(Some(old)) => old,
            Ok(None) => {
                self.imported = true;
                self.release_purge(cx);
                return;
            }
            Err(failure) => {
                eprintln!("the old agent-history could not be read: {}", failure.code);
                self.release_purge(cx);
                return;
            }
        };
        let mut added = false;
        for (day, records) in old.days {
            for record in records.into_values() {
                let exists = self.days.get(&day).is_some_and(|map| map.contains_key(&record.key));
                if !exists {
                    self.upsert(record);
                    added = true;
                }
            }
        }
        self.brought_old = added;
        if old.settings_damaged {
            self.imported = true;
            self.hold_purge = false;
            let current = Settings::read(cx);
            self.settings_lost = true;
            self.paused_retention = Some(current.retention_days);
            self.sync_subscription(cx);
            self.flush_now(cx);
            return;
        }
        if old.settings.is_empty() {
            self.imported = true;
        } else {
            let legacy = cx.service::<LegacyV1>();
            let carried = old.settings.clone();
            cx.run(async move { legacy.adopt_settings(Caller::default(), carried).await.map(drop) }, Act::Carried);
        }
        let settings = Settings::read(cx);
        let old_record_title = old
            .settings
            .get("recordTitle")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(settings.record_title);
        if (!settings.record_title || !old_record_title) && self.has_any_title() {
            self.mark_scrub_needed();
        }
        if old.settings.is_empty() {
            self.release_purge(cx);
        }
        self.flush_now(cx);
    }

    fn release_purge(&mut self, cx: &mut Cx<Act>) {
        self.hold_purge = false;
        self.purged_day.clear();
        self.purge_if_needed(cx);
    }

    pub(crate) fn handle_carried(&mut self, result: Result<(), Failure>, cx: &mut Cx<Act>) {
        match result {
            Ok(()) => {
                self.imported = true;
                self.hold_purge = false;
                self.update_afresh(cx);
            }
            Err(failure) => eprintln!("the old agent-history settings were not carried over: {}", failure.code),
        }
    }

    pub(crate) fn handle_flushed(&mut self, result: FlushResult, cx: &mut Cx<Act>) {
        self.flush_in_flight = false;
        for (day, merged_map) in result.merged {
            self.unread.remove(&day);
            self.loaded_days.insert(day.clone());
            let entry = self.days.entry(day).or_default();
            for (key, record) in merged_map {
                let combined = match entry.get(&key) {
                    Some(current) => merge_record(Some(&record), current.clone()),
                    None => record,
                };
                entry.insert(key, combined);
            }
        }
        for (day, rev) in result.written {
            self.disk_days.insert(day.clone());
            self.loaded_days.insert(day.clone());
            self.unread.remove(&day);
            if self.day_rev.get(&day).copied().unwrap_or(0) == rev {
                self.dirty.remove(&day);
            }
        }
        let had_problem = !result.still_unread.is_empty() || !result.failed.is_empty();
        for day in result.still_unread {
            self.unread.insert(day);
        }
        if had_problem {
            self.save_problem = true;
            self.schedule_retry(cx);
            self.update_afresh(cx);
            return;
        }
        if self.scrub_due && self.unread.is_empty() && self.dirty.is_empty() {
            self.scrub_due = false;
        }
        if !self.dirty.is_empty() {
            self.flush_now(cx);
        } else {
            self.cancel_retry(cx);
            self.update_afresh(cx);
        }
    }
}
