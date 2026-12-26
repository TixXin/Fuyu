mod approval;
pub mod cards;
pub mod high_risk;
pub mod hooks;
pub mod list;
pub mod model;
pub mod old;
mod presence;
pub mod readonly;
pub mod sed;
pub mod services;
pub mod sessions;
pub mod shell;
pub mod subcommands;
pub mod transcript;
pub mod triage;
pub mod view;

use std::collections::BTreeMap;

use fuyu_contracts_agents::{Session, jump::Landed};
use fuyu_contracts_ai::ai::{Status as AiStatus, Which};
use fuyu_contracts_island::Settings as IslandSettings;
use fuyu_plugin::{
    Closed, Cx, Env, Failure, Node, Plugin, Row, Surface, Texts, Watch,
    api::Caller,
    view::Trail,
};
use fuyu_system_base::timer::Due;
use fuyu_system_relay::{Asked, Gone, Listen, Told, code};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cards::{ApprovalQueue, Verdict};
use crate::hooks::{Found, HookSpec, fuyu_home_of_program, gemini_dir};
use crate::list::{Set, Table};
use crate::model::{AiInfo, Config, Mode, NoAnswer, ParsedCall, RecentCall, normalize_prefix_lines};
use crate::old::ImportOutcome;
use crate::presence::visible_session_by_id;
use crate::services::{AiV1, FsV1, HarnessV1, IslandV1, LegacyV1, RelayV1, TimerV1};
use crate::sessions::{AGENT, Happened, SessionExtra, apply_enrichment};
use crate::transcript::{Enrichment, StatuslineSnap};
use crate::view::Said;

const CHANNELS: [&str; 3] = ["approval", "status", "statusline"];
const SLOTS: [&str; 2] = ["approval", "approval-next"];

#[derive(Debug, Clone)]
pub struct ScreeningJob {
    pub asked: Asked,
    pub call: ParsedCall,
    pub arrived_ms: u64,
    pub until_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ScreenOutcome {
    CliSkipped,
    Triaged {
        ready: Option<bool>,
        local: Option<bool>,
        verdict: TriageTag,
    },
    NeedCard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriageTag {
    Low,
    Review,
    NoAi,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Antigravity {
    pub imported: bool,
    pub settings_lost: bool,
    pub adopted: BTreeMap<String, Value>,
    pub wanted: bool,
    pub last_gemini: String,
    pub last_stops_commands: Option<bool>,
    pub last_reply_marker: Option<bool>,
    pub kept: Vec<String>,
    #[serde(deserialize_with = "fuyu_plugin::api::read_items")]
    pub sessions: Vec<Session>,
    pub extras: Table<SessionExtra>,
    pub replies: Table<String>,
    pub unseen: Set,
    pub statuslines: Table<StatuslineSnap>,
    #[serde(skip)]
    pub queue: ApprovalQueue,
    #[serde(skip)]
    pub screening: Table<ScreeningJob>,
    #[serde(skip)]
    pub hooks: Found,
    #[serde(skip)]
    pub home: String,
    #[serde(skip)]
    pub program: String,
    #[serde(skip)]
    pub busy: bool,
    #[serde(skip)]
    resume: bool,
    #[serde(skip)]
    pub trouble: String,
    #[serde(skip)]
    pub taken: bool,
    #[serde(skip)]
    pub ai_info: AiInfo,
    #[serde(skip)]
    pub(crate) banner: Option<String>,
    #[serde(skip)]
    pub(crate) showing: String,
    #[serde(skip)]
    pub(crate) slot: usize,
    #[serde(skip)]
    pub(crate) trail: Option<Trail>,
    #[serde(skip)]
    pub(crate) watching_front: Option<Watch>,
    #[serde(skip)]
    pub(crate) front_window: Option<u64>,
    #[serde(skip)]
    pub said: Option<Said>,
    #[serde(skip)]
    pub(crate) said_count: u64,
    #[serde(skip)]
    pub(crate) sent_sessions: Option<Vec<Session>>,
    #[serde(skip)]
    pub(crate) stale_alarm: Option<u64>,
    #[serde(skip)]
    pub(crate) deadline_alarm: Option<u64>,
    #[serde(skip)]
    pub recent: Vec<RecentCall>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Asked(Asked),
    Pending(Vec<Asked>),
    Told(Told),
    Gone(Gone),
    Placed(Result<(String, String), String>),
    Imported(#[serde(skip)] Option<ImportOutcome>),
    AiChecked(Option<(bool, bool)>),
    AiChanged,
    Checked(Found),
    Refresh,
    Install,
    Installed(Result<Vec<String>, String>),
    Uninstall,
    Uninstalled(Result<(), String>),
    SwitchedDir,
    Screened {
        id: String,
        outcome: ScreenOutcome,
    },
    Decide {
        id: String,
        verdict: Verdict,
    },
    Decided {
        id: String,
        verdict: Verdict,
        command: String,
        failure: Option<String>,
    },
    Feedback {
        id: String,
    },
    Enriched {
        was_stop: bool,
        live_notice: bool,
        #[serde(skip)]
        data: Option<Enrichment>,
    },
    ClearEnded,
    ClearRecent,
    OpenSettings,
    Trouble(String),
    Taken,
    Listened(bool),
    Due(Due),
    Wanted,
    Jump {
        id: String,
    },
    Jumped {
        id: String,
        banner: bool,
        asked: bool,
        landed: Option<Landed>,
    },
    SaidGone,
    Front(Option<u64>),
    Looked {
        front: Option<String>,
    },
}

fn hooks_listen() -> Listen {
    Listen::new().with_channels(CHANNELS.iter().map(|s| (*s).to_owned()).collect()).with_agent(AGENT.to_owned())
}

fn hook_failure_text(cx: &Cx<Act>, err: String) -> String {
    let reason = if err == "changed" {
        cx.t("hooks.changed").to_owned()
    } else {
        err
    };
    cx.tf("hooks.failed", &[("reason", &reason)])
}

impl Plugin for Antigravity {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        let cfg = self.effective_config(env);
        view::page(self, &cfg, env)
    }

    fn rows(&self, request: fuyu_plugin::RowsRequest<'_>) -> Vec<Row> {
        let fuyu_plugin::RowsRequest { list, from, to, env, .. } = request;
        view::rows(self, list, from, to, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(RelayV1::asked(), (), Act::Asked);
        cx.watch(RelayV1::told(), (), Act::Told);
        cx.watch(RelayV1::gone(), (), Act::Gone);
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(HarnessV1::wanted(), (), |()| Act::Wanted);
        cx.watch(AiV1::changed(), (), |()| Act::AiChanged);

        let relay = cx.service::<RelayV1>();
        cx.run(
            async move {
                relay.listen(Caller::default(), hooks_listen()).await?;
                relay.pending(Caller::default(), ()).await
            },
            |found| match found {
                Ok(waiting) => Act::Pending(waiting),
                Err(failure) if failure.code == code::TAKEN => Act::Taken,
                Err(failure) => Act::Trouble(failure.to_string()),
            },
        );

        self.resume = true;
        self.watch_front(cx);
        self.locate(cx);
        self.refresh_ai(cx);
        if !self.imported {
            self.start_import(cx);
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.adopted.clear();
        let raw_mode: String = cx.setting("mode");
        if Mode::parse(raw_mode.trim()).is_some() {
            self.settings_lost = false;
        }
        let cfg = self.effective_config(cx);
        if cfg.mode == Mode::Turbo {
            self.hand_back_all_waiting(cx);
        } else if cfg.mode == Mode::Triage {
            self.refresh_ai(cx);
        }
        self.sync_or_check_hooks(cx);
        self.show(cx);
    }

    fn banner_closed(&mut self, id: &str, why: Closed, cx: &mut Cx<Act>) {
        if matches!(why, Closed::Dismissed | Closed::HandedBack) && self.banner.is_some() && id == SLOTS[self.slot] {
            self.give_back_shown(cx);
        }
    }

    fn visible(&mut self, _surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if visible {
            self.check_hooks(cx);
            self.refresh_ai(cx);
            let relay = cx.service::<RelayV1>();
            cx.run(
                async move { relay.listen(Caller::default(), hooks_listen()).await },
                |res| Act::Listened(res.is_err_and(|f| f.code == code::TAKEN)),
            );
        }
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        let cfg = self.effective_config(cx);
        let now = cx.now_ms();
        for job in std::mem::take(&mut self.screening).into_values() {
            self.cancel_triage_timer(&job.asked.id, cx);
            self.settle_unanswered(
                job.asked,
                &job.call.command,
                NoAnswer::Stopped,
                cfg.mode,
                now,
                cx,
            );
        }
        for card in self.queue.drain_all() {
            if !card.sending {
                self.settle_unanswered(
                    card.asked,
                    &card.call.command,
                    NoAnswer::Stopped,
                    cfg.mode,
                    now,
                    cx,
                );
            }
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Asked(asked) => {
                self.taken = false;
                self.handle_asked(asked, cx);
            }
            Act::Pending(list) => {
                for asked in list {
                    self.handle_asked(asked, cx);
                }
            }
            Act::Told(told) => self.handle_told(told, cx),
            Act::Gone(gone) => self.handle_gone(&gone.id, cx),
            Act::Placed(Ok((home, program))) => {
                self.home = home;
                self.program = program;
                self.sync_or_check_hooks(cx);
            }
            Act::Placed(Err(err)) | Act::Trouble(err) => self.trouble = err,
            Act::Imported(Some(outcome)) => self.finish_import(outcome, cx),
            Act::Imported(None) => {}
            Act::AiChecked(Some((ready, local))) => {
                self.ai_info = AiInfo { ready, local };
            }
            Act::AiChecked(None) => {}
            Act::AiChanged => self.refresh_ai(cx),
            Act::Taken => self.taken = true,
            Act::Listened(taken) => self.taken = taken,
            Act::Checked(found) => {
                self.hooks = found;
                if std::mem::take(&mut self.resume)
                    && self.wanted
                    && matches!(found, Found::Missing | Found::Partial)
                {
                    self.install_hooks(cx);
                }
            }
            Act::Refresh => self.locate(cx),
            Act::Install => self.install_hooks(cx),
            Act::Installed(done) => {
                self.busy = false;
                let spec = self.hook_spec(cx);
                match done {
                    Ok(taken) => {
                        self.trouble.clear();
                        self.wanted = true;
                        self.last_gemini = spec.gemini;
                        self.last_stops_commands = Some(spec.stops_commands);
                        self.last_reply_marker = Some(spec.reply_marker);
                        if !taken.is_empty() {
                            self.kept = taken;
                        }
                    }
                    Err(err) => self.trouble = hook_failure_text(cx, err),
                }
                self.check_hooks(cx);
            }
            Act::Uninstall => self.uninstall_hooks(cx),
            Act::Uninstalled(done) => {
                self.busy = false;
                match done {
                    Ok(()) => {
                        self.trouble.clear();
                        self.kept.clear();
                        self.last_stops_commands = None;
                        self.last_reply_marker = None;
                    }
                    Err(err) => self.trouble = hook_failure_text(cx, err),
                }
                self.check_hooks(cx);
            }
            Act::SwitchedDir => {
                self.busy = false;
                self.wanted = false;
                self.kept.clear();
                self.last_stops_commands = None;
                self.last_reply_marker = None;
                self.check_hooks(cx);
            }
            Act::Screened { id, outcome } => self.finish_screen(&id, outcome, cx),
            Act::Decide { id, verdict } => self.decide(&id, verdict, cx),
            Act::Decided {
                id,
                verdict,
                command,
                failure,
            } => self.decided(&id, verdict, &command, failure, cx),
            Act::Feedback { id } => {
                let text: String = cx.value().unwrap_or_default();
                if let Some(card) = self.queue.active_mut(&id) {
                    card.feedback = text;
                }
            }
            Act::Enriched {
                was_stop,
                live_notice,
                data: Some(enrichment),
            } => {
                let now = cx.now_ms();
                let session_id = enrichment.session_id.clone();
                if let Some(adjusted) = apply_enrichment(
                    &mut self.sessions,
                    &mut self.extras,
                    &mut self.replies,
                    &self.statuslines,
                    enrichment,
                    was_stop,
                    now,
                ) && adjusted != Happened::Nothing
                    && live_notice
                {
                    if visible_session_by_id(&self.sessions, &self.extras, &session_id) {
                        self.unseen.insert(session_id.clone());
                    }
                    self.notify(adjusted, &session_id, cx);
                }
            }
            Act::Enriched { data: None, .. } => {}
            Act::ClearEnded => {
                let ended_ids: Vec<String> = self
                    .sessions
                    .iter()
                    .filter(|s| s.ended)
                    .map(|s| s.id.clone())
                    .collect();
                self.sessions.retain(|s| !s.ended);
                for id in ended_ids {
                    self.extras.remove(&id);
                    self.replies.remove(&id);
                    self.unseen.remove(&id);
                }
            }
            Act::ClearRecent => self.recent.clear(),
            Act::OpenSettings => {
                let island = cx.service::<IslandV1>();
                cx.send(async move {
                    let _ = island.settings(Caller::default(), IslandSettings::default()).await;
                    Ok(())
                });
            }
            Act::Due(due) => self.handle_due(due, cx),
            Act::Wanted => self.sent_sessions = None,
            Act::Jump { id } => self.jump(&id, true, cx),
            Act::Jumped {
                id,
                banner,
                asked,
                landed,
            } => self.jumped(&id, banner, asked, landed, cx),
            Act::SaidGone => self.said = None,
            Act::Front(win) => self.front_changed(win, cx),
            Act::Looked { front } => self.looked(front, cx),
        }
        self.show(cx);
    }
}

impl Antigravity {
    pub fn setting_string(&self, env: &Env, key: &str) -> String {
        if let Some(val) = self.adopted.get(key).and_then(Value::as_str) {
            val.to_owned()
        } else {
            env.setting(key)
        }
    }

    pub fn setting_bool(&self, env: &Env, key: &str) -> bool {
        if let Some(val) = self.adopted.get(key).and_then(Value::as_bool) {
            val
        } else {
            env.setting(key)
        }
    }

    pub fn effective_config(&self, env: &Env) -> Config {
        if self.settings_lost {
            return Config::strictest();
        }
        let raw_mode = self.setting_string(env, "mode");
        let (mode, mode_invalid) = match Mode::parse(raw_mode.trim()) {
            Some(m) => (m, false),
            None if raw_mode.trim().is_empty() => (Mode::Turbo, false),
            None => (Mode::Strict, true),
        };
        if mode_invalid {
            return Config {
                mode_invalid: true,
                ..Config::strictest()
            };
        }
        let raw_prefixes = self.setting_string(env, "allowPrefixes");
        let (allow_prefixes, prefixes_clipped) = normalize_prefix_lines(&raw_prefixes);
        Config {
            mode,
            skip_read_only: self.setting_bool(env, "skipReadOnly"),
            follow_cli_rules: self.setting_bool(env, "followCliRules"),
            allow_prefixes,
            allow_cloud_ai: self.setting_bool(env, "allowCloudAi"),
            prefixes_clipped,
            mode_invalid: false,
        }
    }

    pub fn hook_spec(&self, env: &Env) -> HookSpec {
        let cfg = self.effective_config(env);
        let configured = self.setting_string(env, "configDir");
        HookSpec {
            gemini: gemini_dir(&configured, &self.home),
            fuyu_home: fuyu_home_of_program(&self.program),
            program: self.program.clone(),
            stops_commands: cfg.mode.stops_commands(),
            reply_marker: self.setting_bool(env, "replyMarker"),
        }
    }

    pub(crate) fn locate(&mut self, cx: &mut Cx<Act>) {
        let (relay, fs) = (cx.service::<RelayV1>(), cx.service::<FsV1>());
        cx.run(
            async move {
                let dirs = fs.known_dirs(Caller::default(), ()).await?;
                let prog = relay.program(Caller::default(), ()).await?;
                Ok::<_, Failure>((dirs.home.unwrap_or_default(), prog.path))
            },
            |res| Act::Placed(res.map_err(|f| f.to_string())),
        );
    }

    fn start_import(&mut self, cx: &mut Cx<Act>) {
        let (legacy, fs) = (cx.service::<LegacyV1>(), cx.service::<FsV1>());
        let configured = cx.setting::<String>("configDir");
        cx.run(
            async move { Some(old::import(legacy, fs, configured).await) },
            Act::Imported,
        );
    }

    fn finish_import(&mut self, outcome: ImportOutcome, cx: &mut Cx<Act>) {
        match outcome {
            ImportOutcome::RetryLater => {}
            ImportOutcome::Done { adopted, settings_lost } => {
                self.imported = true;
                self.adopted = adopted;
                let existing_mode: String = cx.setting("mode");
                if settings_lost && existing_mode.trim() == "turbo" && !self.adopted.contains_key("mode") {
                    self.settings_lost = true;
                }
                self.refresh_ai(cx);
                self.sync_or_check_hooks(cx);
            }
        }
    }

    pub(crate) fn refresh_ai(&mut self, cx: &mut Cx<Act>) {
        let ai = cx.service::<AiV1>();
        cx.run(
            async move {
                ai.status(Caller::default(), Which::default())
                    .await
                    .ok()
                    .map(|AiStatus { ready, local, .. }| (ready, local))
            },
            Act::AiChecked,
        );
    }

    pub(crate) fn sync_or_check_hooks(&mut self, cx: &mut Cx<Act>) {
        if self.home.is_empty() || self.program.is_empty() {
            return;
        }
        let spec = self.hook_spec(cx);
        if self.wanted && !self.last_gemini.is_empty() && self.last_gemini != spec.gemini && !self.busy {
            self.busy = true;
            let prev = std::mem::replace(&mut self.last_gemini, spec.gemini);
            let fs = cx.service::<FsV1>();
            cx.run(
                async move {
                    let _ = hooks::uninstall(fs, prev).await;
                },
                |()| Act::SwitchedDir,
            );
            return;
        }
        if self.wanted
            && matches!(self.hooks, Found::Ours | Found::Partial)
            && (self.last_stops_commands != Some(spec.stops_commands)
                || self.last_reply_marker != Some(spec.reply_marker))
        {
            self.install_hooks(cx);
            return;
        }
        self.check_hooks(cx);
    }

    pub(crate) fn check_hooks(&mut self, cx: &mut Cx<Act>) {
        if self.home.is_empty() || self.program.is_empty() {
            return;
        }
        let spec = self.hook_spec(cx);
        let (fs, relay) = (cx.service::<FsV1>(), cx.service::<RelayV1>());
        cx.run(hooks::check(fs, relay, spec), Act::Checked);
    }

    pub(crate) fn install_hooks(&mut self, cx: &mut Cx<Act>) {
        let spec = self.hook_spec(cx);
        if self.busy || spec.gemini.is_empty() || spec.program.is_empty() {
            return;
        }
        self.busy = true;
        let (fs, relay) = (cx.service::<FsV1>(), cx.service::<RelayV1>());
        cx.run(hooks::install(fs, relay, spec), Act::Installed);
    }

    pub(crate) fn uninstall_hooks(&mut self, cx: &mut Cx<Act>) {
        let spec = self.hook_spec(cx);
        if self.busy || spec.gemini.is_empty() {
            return;
        }
        self.busy = true;
        self.wanted = false;
        let target = if !self.last_gemini.is_empty() {
            std::mem::take(&mut self.last_gemini)
        } else {
            spec.gemini
        };
        let fs = cx.service::<FsV1>();
        cx.run(hooks::uninstall(fs, target), Act::Uninstalled);
    }

    pub(crate) fn show(&mut self, cx: &mut Cx<Act>) {
        self.upkeep(cx);
        self.prune();
        self.watch_front(cx);
        self.report_sessions(cx);

        let next_trail = view::trail(self, cx);
        if next_trail != self.trail {
            match &next_trail {
                Some(tr) => cx.trail("status", tr),
                None => cx.hide_trail("status"),
            }
            self.trail = next_trail;
        }

        let Some((card_id, next_banner)) = view::banner(self, cx) else {
            if self.banner.take().is_some() {
                cx.hide_banner(SLOTS[self.slot]);
            }
            return;
        };
        if card_id != self.showing {
            if !self.showing.is_empty() {
                if self.banner.take().is_some() {
                    cx.hide_banner(SLOTS[self.slot]);
                }
                self.slot = 1 - self.slot;
            }
            self.showing = card_id;
        }
        let drawn = serde_json::to_string(&next_banner).unwrap_or_default();
        if self.banner.as_ref() != Some(&drawn) {
            cx.banner(SLOTS[self.slot], &next_banner);
            self.banner = Some(drawn);
        }
    }
}

fuyu_plugin::export!(Antigravity);
