pub mod bark;
pub mod config;
pub mod format;
pub mod old;
pub mod queue;
pub mod redact;
mod services;
mod view;

use std::collections::BTreeMap;

use fuyu_contracts_agents::Session;
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Banner, IconSource};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts};
use fuyu_system_base::timer::{Cancel, Due, Every};
use fuyu_system_machine::power::Locked;
use fuyu_system_machine::secrets::SecretsV1;
use serde::{Deserialize, Serialize};

use crate::bark::{BarkError, PUSH_GROUP};
use crate::config::{Channel, HostChats, PushConfig, is_away_lock_only};
use crate::format::bark_message;
use crate::old::Imported;
use crate::queue::{PushQueue, QueuedPush, Tracker, cap_sessions};
use crate::services::{AgentsV1, LegacyV1, NetV1, PowerV1, TimerV1};

pub const SETTINGS_PAGE: &str = "push";
pub const ONBOARDING_STEP: &str = "setup";
pub const TEST_BANNER: &str = "test";

const FLUSH_TIMER: &str = "flush";
const FLUSH_INTERVAL_MS: u64 = 30_000;
const BANNER_TTL_MS: u64 = 4_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusNote {
    KeySaved,
    KeyCleared,
    TestSent,
    ChatUnavailable,
    Error(BarkError),
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Push {
    pub cc_connect: BTreeMap<String, HostChats>,
    pub imported: bool,
    pub secrets_imported: bool,
    #[serde(skip)]
    pub has_bark_key: bool,
    #[serde(skip)]
    pub busy: bool,
    #[serde(skip)]
    pub status: Option<StatusNote>,
    #[serde(skip)]
    pub queue: PushQueue,
    #[serde(skip)]
    tracker: Tracker,
    #[serde(skip)]
    latest_sessions: Vec<Session>,
    #[serde(skip)]
    checking_lock: bool,
    #[serde(skip)]
    recheck_lock: bool,
    #[serde(skip)]
    flush_timer_on: bool,
    #[serde(skip)]
    key_seq: u64,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Form,
    #[serde(skip)]
    KeyChecked(u64, Result<bool, BarkError>),
    #[serde(skip)]
    KeySaved(Result<(), BarkError>),
    #[serde(skip)]
    KeyDeleted(Result<(), BarkError>),
    #[serde(skip)]
    TestSent(bool, Result<(), BarkError>),
    #[serde(skip)]
    PushSent(Result<(), BarkError>),
    #[serde(skip)]
    Sessions(Vec<Session>),
    #[serde(skip)]
    InitialSessions(Result<Vec<Session>, Failure>),
    #[serde(skip)]
    Locked,
    #[serde(skip)]
    Unlocked,
    #[serde(skip)]
    LockChecked(Result<Locked, Failure>),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    OldImported(Result<Option<Imported>, Failure>),
    #[serde(skip)]
    SecretsAdopted(Result<Vec<String>, Failure>),
}

impl Push {
    pub fn config(&self, env: &Env) -> PushConfig {
        PushConfig::from_env(env, &self.cc_connect)
    }

    pub fn queued_count(&self) -> usize {
        self.queue.len()
    }

    fn refresh_key(&mut self, cx: &mut Cx<Act>) {
        self.key_seq = self.key_seq.wrapping_add(1);
        let seq = self.key_seq;
        let secrets = cx.service::<SecretsV1>();
        cx.run(bark::has_key(secrets), move |res| Act::KeyChecked(seq, res));
    }

    fn sync_flush_timer(&mut self, enabled: bool, cx: &mut Cx<Act>) {
        let wanted = enabled && !self.queue.is_empty();
        if wanted == self.flush_timer_on {
            return;
        }
        self.flush_timer_on = wanted;
        let timer = cx.service::<TimerV1>();
        if wanted {
            let every = Every::new(FLUSH_TIMER.to_owned(), FLUSH_INTERVAL_MS);
            cx.send(async move { timer.every(Caller::default(), every).await });
        } else {
            let cancel = Cancel::new(FLUSH_TIMER.to_owned());
            cx.send(async move { timer.cancel(Caller::default(), cancel).await.map(drop) });
        }
    }

    fn check_flush(&mut self, cx: &mut Cx<Act>) {
        let config = self.config(cx);
        if !config.enabled {
            self.queue.clear();
            self.recheck_lock = false;
            self.sync_flush_timer(false, cx);
            return;
        }
        self.queue.prune(&self.latest_sessions);
        if self.queue.is_empty() {
            self.recheck_lock = false;
            self.sync_flush_timer(false, cx);
            return;
        }
        if config.away_minutes == 0 {
            let due = self.queue.take_due(&self.latest_sessions, true);
            self.dispatch_batch(due, &config, cx);
            self.sync_flush_timer(true, cx);
            return;
        }
        self.sync_flush_timer(true, cx);
        if self.checking_lock {
            self.recheck_lock = true;
            return;
        }
        self.checking_lock = true;
        self.recheck_lock = false;
        let power = cx.service::<PowerV1>();
        cx.run(async move { power.is_locked(Caller::default(), ()).await }, Act::LockChecked);
    }

    fn dispatch_batch(&self, pushes: Vec<QueuedPush>, config: &PushConfig, cx: &mut Cx<Act>) {
        if pushes.is_empty() {
            return;
        }
        match config.channel {
            Channel::Bark => {
                for push in pushes {
                    let (title, body) = bark_message(push.kind, &push.session, cx);
                    let net = cx.service::<NetV1>();
                    let secrets = cx.service::<SecretsV1>();
                    let server = config.server.clone();
                    cx.run(
                        bark::send(net, secrets, server, title, body, PUSH_GROUP.to_owned()),
                        Act::PushSent,
                    );
                }
            }
            Channel::CcConnect => {
                eprintln!("push: cc-connect chat channel is not available yet");
            }
        }
    }

    fn handle_sessions(&mut self, raw: Vec<Session>, cx: &mut Cx<Act>) {
        let sessions = cap_sessions(raw);
        let config = self.config(cx);
        let alerts = self.tracker.observe_at(&sessions, &config, cx.now_ms());
        self.latest_sessions = sessions;
        if !config.enabled {
            self.queue.clear();
            self.sync_flush_timer(false, cx);
            return;
        }
        if !alerts.is_empty() {
            self.queue.add(alerts);
        }
        self.check_flush(cx);
    }

    fn trigger_test(&mut self, announce: bool, force_bark: bool, cx: &mut Cx<Act>) {
        if self.busy {
            return;
        }
        let config = self.config(cx);
        if !force_bark && config.channel == Channel::CcConnect {
            self.status = Some(StatusNote::ChatUnavailable);
            if announce {
                self.show_test_banner(cx);
            }
            return;
        }
        self.busy = true;
        self.status = None;
        let net = cx.service::<NetV1>();
        let secrets = cx.service::<SecretsV1>();
        let server = config.server;
        let title = cx.t("page.testTitleText").to_owned();
        let body = cx.t("page.testBodyText").to_owned();
        cx.run(
            bark::send(net, secrets, server, title, body, PUSH_GROUP.to_owned()),
            move |res| Act::TestSent(announce, res),
        );
    }

    fn show_test_banner(&self, cx: &mut Cx<Act>) {
        let Some(note) = &self.status else { return };
        let (title, tone) = view::note_text(note, cx);
        let icon = Some(IconSource::Name("smartphone".to_owned()));
        let banner = Banner::new().with_title(title).with_icon(icon).with_tone(tone).with_ttl_ms(BANNER_TTL_MS);
        cx.banner(TEST_BANNER, &banner);
    }

    fn clear_stale_status(&mut self, config: &PushConfig) {
        let stale = match &self.status {
            Some(StatusNote::ChatUnavailable) => config.channel != Channel::CcConnect,
            Some(StatusNote::Error(BarkError::Server | BarkError::Scheme)) => bark::push_url(&config.server).is_ok(),
            _ => false,
        };
        if stale {
            self.status = None;
        }
    }

    fn handle_form(&mut self, cx: &mut Cx<Act>) {
        let Some(row) = cx.row().map(str::to_owned) else { return };
        let on_onboarding = cx.surface().is_some_and(|s| s.point == fuyu_plugin::Point::Onboarding);
        match row.as_str() {
            "key" => {
                if self.busy {
                    return;
                }
                let raw: String = cx.value().unwrap_or_default();
                if raw.trim().is_empty() {
                    self.key_seq = self.key_seq.wrapping_add(1);
                    self.busy = true;
                    self.status = None;
                    cx.run(bark::delete_key(cx.service::<SecretsV1>()), Act::KeyDeleted);
                    return;
                }
                if let Err(error) = bark::validate_key(&raw) {
                    self.status = Some(StatusNote::Error(error));
                    return;
                }
                self.key_seq = self.key_seq.wrapping_add(1);
                self.busy = true;
                self.status = None;
                cx.run(bark::save_key(cx.service::<SecretsV1>(), raw), Act::KeySaved);
            }
            "clear" => {
                if self.busy {
                    return;
                }
                self.key_seq = self.key_seq.wrapping_add(1);
                self.busy = true;
                self.status = None;
                cx.run(bark::delete_key(cx.service::<SecretsV1>()), Act::KeyDeleted);
            }
            "test" => self.trigger_test(false, on_onboarding, cx),
            _ => {}
        }
    }
}

impl Plugin for Push {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        view::surface(self, surface, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.tracker.set_started_ms(cx.now_ms());
        cx.watch(AgentsV1::sessions(), (), Act::Sessions);
        cx.watch(PowerV1::lock(), (), |()| Act::Locked);
        cx.watch(PowerV1::unlock(), (), |()| Act::Unlocked);
        cx.watch(TimerV1::due(), (), Act::Due);
        self.refresh_key(cx);
        let agents = cx.service::<AgentsV1>();
        cx.run(async move { agents.sessions(Caller::default(), ()).await }, Act::InitialSessions);
        if !self.imported {
            let legacy = cx.service::<LegacyV1>();
            let timer = cx.service::<TimerV1>();
            cx.run(old::fetch(legacy, timer), Act::OldImported);
        }
        if !self.secrets_imported {
            let legacy = cx.service::<LegacyV1>();
            cx.run(old::adopt_secrets(legacy), Act::SecretsAdopted);
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        let config = self.config(cx);
        self.clear_stale_status(&config);
        self.check_flush(cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "test" {
            self.trigger_test(true, false, cx);
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Form => self.handle_form(cx),
            Act::KeyChecked(seq, res) if seq == self.key_seq => match res {
                Ok(saved) => self.has_bark_key = saved,
                Err(error) => {
                    self.has_bark_key = false;
                    self.status = Some(StatusNote::Error(error));
                }
            },
            Act::KeyChecked(_, _) => {}
            Act::KeySaved(res) => {
                self.busy = false;
                match res {
                    Ok(()) => {
                        self.has_bark_key = true;
                        self.status = Some(StatusNote::KeySaved);
                    }
                    Err(error) => {
                        self.status = Some(StatusNote::Error(error));
                    }
                }
            }
            Act::KeyDeleted(res) => {
                self.busy = false;
                match res {
                    Ok(()) => {
                        self.has_bark_key = false;
                        self.status = Some(StatusNote::KeyCleared);
                    }
                    Err(error) => {
                        self.status = Some(StatusNote::Error(error));
                    }
                }
            }
            Act::TestSent(announce, res) => {
                self.busy = false;
                self.status = Some(match res {
                    Ok(()) => StatusNote::TestSent,
                    Err(error) => StatusNote::Error(error),
                });
                if announce {
                    self.show_test_banner(cx);
                }
            }
            Act::PushSent(Err(error)) => {
                eprintln!("push: bark delivery failed: {}", error.code());
            }
            Act::PushSent(Ok(())) => {}
            Act::Sessions(sessions) => self.handle_sessions(sessions, cx),
            Act::InitialSessions(Ok(sessions)) => {
                if !self.tracker.is_seeded() {
                    self.handle_sessions(sessions, cx);
                }
            }
            Act::InitialSessions(Err(_)) => {}
            Act::Locked => self.check_flush(cx),
            Act::Unlocked => {}
            Act::LockChecked(res) => {
                self.checking_lock = false;
                let recheck = std::mem::take(&mut self.recheck_lock);
                let config = self.config(cx);
                if !config.enabled {
                    self.queue.clear();
                    self.sync_flush_timer(false, cx);
                    return;
                }
                let locked = res.is_ok_and(|state| state.locked);
                let away = is_away_lock_only(config.away_minutes, locked);
                let due = self.queue.take_due(&self.latest_sessions, away);
                self.dispatch_batch(due, &config, cx);
                self.sync_flush_timer(true, cx);
                if recheck && !self.queue.is_empty() {
                    self.check_flush(cx);
                }
            }
            Act::Due(due) if due.id == FLUSH_TIMER => self.check_flush(cx),
            Act::Due(_) => {}
            Act::OldImported(Ok(Some(imported))) => {
                if self.cc_connect.is_empty() && !imported.cc_connect.is_empty() {
                    self.cc_connect = imported.cc_connect;
                }
                self.imported = true;
                if imported.paced {
                    cx.start_afresh(true);
                }
            }
            Act::OldImported(Ok(None)) => {}
            Act::OldImported(Err(failure)) => {
                eprintln!("push: old settings could not be read: {}", failure.code);
            }
            Act::SecretsAdopted(Ok(names)) => {
                self.secrets_imported = true;
                if names.iter().any(|name| name == bark::SECRET_NAME) {
                    self.refresh_key(cx);
                }
            }
            Act::SecretsAdopted(Err(failure)) => {
                eprintln!("push: old secrets could not be adopted: {}", failure.code);
            }
        }
    }
}

fuyu_plugin::export!(Push);
