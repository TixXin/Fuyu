pub mod agents;
pub mod day;
mod focus;
pub mod model;
mod old;
mod page;
mod services;
pub mod store;
mod sync;

use std::collections::{BTreeMap, BTreeSet};

use fuyu_contracts_agents::{
    Session,
    jump::{Goto, Landed},
};
use fuyu_contracts_island::Settings as IslandSettings;
use fuyu_plugin::api::{BoxFuture, Caller, Edit, SettingsOptions, SettingsQuery};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Row, SettingsContext, Surface, Texts, Watch};
use fuyu_system_base::timer::{Due, Now, TimerV1};
use serde::{Deserialize, Serialize};

use crate::model::{MAX_RECORDS, Record, Settings, matches_query, merge_record, record_changed};
use crate::old::Old;
use crate::services::IslandV1;
use crate::store::{FlushResult, Loaded, PurgeResult};

pub const PLUGIN_ID: &str = "@fuyu/agent-history";
pub const PAGE: &str = "main";
pub const LIST: &str = "history";
pub const SEARCH_INPUT: &str = "search";

pub(crate) const SYNC_TIMER: &str = "sync";
pub(crate) const RETRY_TIMER: &str = "retry";
pub(crate) const MIDNIGHT_TIMER: &str = "midnight";
pub(crate) const SYNC_DELAY_MS: u64 = 3_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    FocusMiss,
    FocusFail,
    Error(String),
}

#[derive(Default)]
pub struct Screen {
    pub query: String,
    pub provider: String,
    pub note: Option<Note>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentHistory {
    pub imported: bool,
    pub settings_lost: bool,
    pub paused_retention: Option<u32>,
    pub last_record_title: Option<bool>,
    #[serde(skip)]
    pub loaded: bool,
    #[serde(skip)]
    pub load_error: Option<String>,
    #[serde(skip)]
    pub save_problem: bool,
    #[serde(skip)]
    pub days: BTreeMap<String, BTreeMap<String, Record>>,
    #[serde(skip)]
    pub disk_days: BTreeSet<String>,
    #[serde(skip)]
    pub loaded_days: BTreeSet<String>,
    #[serde(skip)]
    pub dirty: BTreeSet<String>,
    #[serde(skip)]
    pub unread: BTreeSet<String>,
    #[serde(skip)]
    pub screen: Screen,
    #[serde(skip)]
    pub(crate) day_rev: BTreeMap<String, u64>,
    #[serde(skip)]
    pub(crate) scrub_due: bool,
    #[serde(skip)]
    pub(crate) purged_day: String,
    #[serde(skip)]
    pub(crate) save_failures: u32,
    #[serde(skip)]
    pub(crate) sync_pending: bool,
    #[serde(skip)]
    pub(crate) sync_in_flight: bool,
    #[serde(skip)]
    pub(crate) sync_again: bool,
    #[serde(skip)]
    pub(crate) flush_in_flight: bool,
    #[serde(skip)]
    pub(crate) retry_armed: bool,
    #[serde(skip)]
    pub(crate) pending_sessions: Option<Vec<Session>>,
    #[serde(skip)]
    pub(crate) agents_watch: Option<Watch>,
    #[serde(skip)]
    pub(crate) utc_offset_min: Option<i32>,
    #[serde(skip)]
    pub(crate) brought_old: bool,
    #[serde(skip)]
    pub(crate) hold_purge: bool,
    #[serde(skip)]
    pub(crate) afresh_asked: bool,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Query,
    ClearQuery,
    Provider,
    OpenSettings,
    RetryLoad,
    Focus(String, String),
    #[serde(skip)]
    Loaded(Result<Loaded, Failure>),
    #[serde(skip)]
    Imported(Result<Option<Old>, Failure>),
    #[serde(skip)]
    Carried(Result<(), Failure>),
    #[serde(skip)]
    SessionsPushed(Vec<Session>),
    #[serde(skip)]
    Synced(Result<Vec<Session>, Failure>),
    #[serde(skip)]
    Flushed(FlushResult),
    #[serde(skip)]
    Purged(PurgeResult),
    #[serde(skip)]
    Focused(Result<Landed, Failure>, Option<Goto>),
    #[serde(skip)]
    FallbackFocused(Result<Landed, Failure>, bool),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Clock(Now),
}

fn page_surface() -> Surface {
    Surface::page(PAGE)
}

impl AgentHistory {
    pub fn is_paused(&self, settings: &Settings) -> bool {
        self.settings_lost || settings.retention_invalid
    }

    pub fn offset_min(&self, env: &Env) -> i32 {
        self.utc_offset_min.unwrap_or_else(|| {
            let diff = i64::try_from(env.local_ms())
                .unwrap_or(0)
                .saturating_sub(i64::try_from(env.now_ms()).unwrap_or(0));
            i32::try_from(diff / 60_000).unwrap_or(0)
        })
    }

    pub fn capped_records(&self) -> Vec<&Record> {
        let mut out = Vec::new();
        for map in self.days.values().rev() {
            out.extend(map.values());
            if out.len() >= MAX_RECORDS {
                break;
            }
        }
        out.sort_by(|left, right| {
            right
                .updated_at
                .cmp(&left.updated_at)
                .then_with(|| left.key.cmp(&right.key))
        });
        out.truncate(MAX_RECORDS);
        out
    }

    pub fn name_of(&self, provider: &str) -> String {
        let newest = self.days.values().rev().flat_map(BTreeMap::values);
        let named = newest.into_iter().find(|record| record.provider == provider && !record.provider_name.is_empty());
        named.map_or_else(|| agents::provider_label(provider).to_owned(), |record| record.provider_name.clone())
    }

    fn agent_options(&self, chosen: &[String]) -> Vec<serde_json::Value> {
        let mut providers: Vec<&str> = Vec::new();
        let seen = self.days.values().flat_map(BTreeMap::values).map(|record| record.provider.as_str());
        for provider in seen.chain(chosen.iter().map(String::as_str)) {
            if !provider.is_empty() && !providers.contains(&provider) {
                providers.push(provider);
            }
        }
        let option = |provider: &str| {
            let name = self.name_of(provider);
            serde_json::json!({ "value": provider, "zh": name, "en": name })
        };
        providers.into_iter().map(option).collect()
    }

    pub fn providers_in(&self, records: &[&Record]) -> Vec<String> {
        let mut set = BTreeSet::new();
        for record in records {
            set.insert(record.provider.clone());
        }
        set.into_iter().collect()
    }

    pub fn effective_provider<'a>(&'a self, providers: &[String]) -> &'a str {
        if self.screen.provider.is_empty() || providers.iter().any(|item| item == &self.screen.provider) {
            &self.screen.provider
        } else {
            ""
        }
    }

    pub fn filtered_records<'a>(&self, records: &[&'a Record], provider: &str) -> Vec<&'a Record> {
        let keyword = self.screen.query.trim().to_lowercase();
        records
            .iter()
            .copied()
            .filter(|record| (provider.is_empty() || record.provider == provider) && matches_query(record, &keyword))
            .collect()
    }

    pub(crate) fn bump_day(&mut self, day: &str) {
        let rev = self.day_rev.entry(day.to_owned()).or_insert(0);
        *rev += 1;
        self.dirty.insert(day.to_owned());
    }

    pub(crate) fn upsert(&mut self, record: Record) -> bool {
        let day = record.day.clone();
        let key = record.key.clone();
        let map = self.days.entry(day.clone()).or_default();
        let old = map.get(&key);
        let next = merge_record(old, record);
        if !record_changed(old, &next) {
            return false;
        }
        map.insert(key, next);
        self.bump_day(&day);
        true
    }

    pub(crate) fn recording(&self, env: &Env) -> bool {
        let settings = Settings::read(env);
        !self.is_paused(&settings) && settings.retention_days > 0
    }
}

impl Plugin for AgentHistory {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        page::view(self, env)
    }

    fn rows(&self, request: fuyu_plugin::RowsRequest<'_>) -> Vec<Row> {
        let fuyu_plugin::RowsRequest { list, from, to, env, .. } = request;
        if list == LIST {
            page::rows(self, env, from, to)
        } else {
            Vec::new()
        }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(TimerV1::clock(), (), Act::Clock);
        self.hold_purge = !self.imported;
        self.arm_midnight(cx);
        self.start_load(cx);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.id != PAGE {
            return;
        }
        if visible {
            if !self.loaded && self.load_error.is_some() {
                self.load_error = None;
                self.start_load(cx);
            } else {
                self.purge_if_needed(cx);
            }
        } else {
            self.screen.note = None;
        }
    }

    fn settings_options(
        &self,
        query: SettingsQuery,
        cx: SettingsContext<'_, Act>,
    ) -> BoxFuture<'static, Result<SettingsOptions, Failure>> {
        let chosen = cx.settings().get("excludedProviders").cloned().unwrap_or_default();
        let chosen: Vec<String> = serde_json::from_value(chosen).unwrap_or_default();
        let items = self.agent_options(&chosen);
        Box::pin(std::future::ready(Ok(SettingsOptions { key: query.key, items })))
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        let next = Settings::read(cx);
        if next.retention_invalid {
            self.sync_subscription(cx);
            return;
        }
        if self.settings_lost {
            let changed = self.paused_retention != Some(next.retention_days);
            if !changed {
                return;
            }
            self.settings_lost = false;
            self.paused_retention = None;
        }
        let was_recording_title = self.last_record_title.unwrap_or(true);
        self.last_record_title = Some(next.record_title);
        if !next.record_title && (was_recording_title || self.scrub_due || self.has_any_title()) {
            self.mark_scrub_needed();
        }
        self.purged_day.clear();
        self.purge_if_needed(cx);
        self.sync_subscription(cx);
        if self.recording(cx) {
            self.schedule_sync(cx);
        }
        self.flush_now(cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Query => {
                self.screen.query = cx.value().unwrap_or_default();
                self.screen.note = None;
            }
            Act::ClearQuery => {
                self.screen.query.clear();
                self.screen.note = None;
                cx.edit(&page_surface(), SEARCH_INPUT, Edit::Clear);
            }
            Act::Provider => {
                self.screen.provider = cx.value().unwrap_or_default();
                self.screen.note = None;
            }
            Act::OpenSettings => {
                let island = cx.service::<IslandV1>();
                cx.send(async move {
                    island
                        .settings(Caller::default(), IslandSettings::new().with_plugin(String::new()))
                        .await
                });
            }
            Act::RetryLoad => {
                self.load_error = None;
                self.start_load(cx);
            }
            Act::Focus(day, key) => self.handle_focus(day, key, cx),
            Act::Loaded(result) => self.handle_loaded(result, cx),
            Act::Imported(result) => self.handle_imported(result, cx),
            Act::Carried(result) => self.handle_carried(result, cx),
            Act::SessionsPushed(sessions) => {
                self.pending_sessions = Some(sessions);
                if self.recording(cx) {
                    self.schedule_sync(cx);
                }
            }
            Act::Synced(result) => {
                self.sync_in_flight = false;
                if let Ok(sessions) = result {
                    self.ingest_sessions(sessions, cx);
                }
                self.flush_now(cx);
                if self.sync_again {
                    self.sync_again = false;
                    self.schedule_sync(cx);
                }
            }
            Act::Flushed(result) => self.handle_flushed(result, cx),
            Act::Purged(result) => {
                for day in result.failed {
                    self.disk_days.insert(day);
                }
            }
            Act::Focused(result, fallback) => self.handle_focused(result, fallback, cx),
            Act::FallbackFocused(result, agents_answered) => {
                self.handle_fallback_focused(result, agents_answered);
            }
            Act::Due(due) => match due.id.as_str() {
                SYNC_TIMER => {
                    self.sync_pending = false;
                    self.run_sync(cx);
                }
                RETRY_TIMER => {
                    self.retry_armed = false;
                    self.flush_now(cx);
                }
                MIDNIGHT_TIMER => {
                    self.arm_midnight(cx);
                    self.purge_if_needed(cx);
                }
                _ => {}
            },
            Act::Clock(now) => {
                self.utc_offset_min = Some(now.utc_offset_minutes);
                self.arm_midnight(cx);
                self.purge_if_needed(cx);
            }
        }
    }
}

fuyu_plugin::export!(AgentHistory);
