pub mod alerts;
pub mod antigravity;
pub mod cards;
pub mod claude;
pub mod codex;
pub mod cursor;
pub mod dsh;
pub mod host;
pub mod http;
mod keys;
pub mod pace;
pub mod page;
pub mod parse;
pub mod plan;
mod readers;
pub mod relay;
pub mod reset_feed;
pub mod show;
pub mod workbuddy;

use std::sync::{Arc, Mutex, PoisonError};

use fuyu_contracts_ai::usage::{Account, AgentUsage, AgentUsageV1, Ask, Report, Source, Usage};
use fuyu_plugin::{
    Closed, Cx, Env, Failure, Handle, Node, Plugin, Surface, Texts,
    api::{BoxFuture, Caller},
    view::{Banner, Level, Tone, Trail, button},
};
use fuyu_system_base::timer::{After, At, Cancel, Due, TimerV1};
use fuyu_system_data::fs::FsV1;
use fuyu_system_input::clipboard::{ClipboardV1, Content, Write};
use fuyu_system_integration::shell::{Open, ShellIntegrationV1};
use fuyu_system_machine::process::ProcessV1;
use fuyu_system_net::net::NetV1;
use serde::{Deserialize, Serialize};

use crate::{
    alerts::{Alert, Kind, WindowSub},
    host::{Facts, Host},
    pace::MINUTE,
    relay::Relay,
    reset_feed::{Filter, OfficialResetEvent},
};

const TICK: &str = "tick";
const WINDOW_SUB_TIMER: &str = "window-sub";
const SEEN_MS: u64 = 30_000;
const UNSEEN_MS: u64 = 5 * 60_000 + 1_000;
const EARLY: &str = "early";
const LOGIN: &str = "claude auth login";
const FACTS_TTL: i64 = 10 * MINUTE;
const FACTS_FLOOR: i64 = MINUTE / 6;
const BAR: &str = "bar";
const BANNER: &str = "alert";
const PAGES: [&str; 2] = [
    "https://clau.de/reset",
    "https://chatgpt.com/codex/settings/usage",
];

#[derive(Serialize, Deserialize)]
pub enum Act {
    Refresh,
    CopyLogin,
    Redeem(String),
    #[serde(skip)]
    Copied(bool),
    ToggleSub(String, String, i64),
    OpenReset(String),
    OpenBannerUrl,
    Dismiss,
    Form,
    #[serde(skip)]
    Glm(Box<plan::State>),
    #[serde(skip)]
    Kimi(Box<plan::State>),
    #[serde(skip)]
    Kept(bool, bool),
    #[serde(skip)]
    Relay(Relay, Box<relay::State>),
    #[serde(skip)]
    RelayKept(Relay, bool),
    #[serde(skip)]
    RelayMoved(Relay, Option<String>, bool),
    #[serde(skip)]
    Dsh(Box<dsh::State>),
    #[serde(skip)]
    Cursor(Box<cursor::State>),
    #[serde(skip)]
    Workbuddy(Box<workbuddy::State>),
    #[serde(skip)]
    ResetFeed(Box<reset_feed::State>, Vec<OfficialResetEvent>),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Facts(Box<Facts>),
    #[serde(skip)]
    Claude(Box<claude::State>),
    #[serde(skip)]
    Codex(Box<codex::State>),
    #[serde(skip)]
    Antigravity(Box<antigravity::State>),
}

#[derive(Default, Clone, Copy)]
pub(crate) struct Marks {
    pub(crate) claude: bool,
    pub(crate) codex: bool,
    pub(crate) antigravity: bool,
    pub(crate) glm: bool,
    pub(crate) kimi: bool,
    pub(crate) openrouter: bool,
    pub(crate) newapi: bool,
    pub(crate) sub2api: bool,
    pub(crate) dsh: bool,
    pub(crate) cursor: bool,
    pub(crate) workbuddy: bool,
    pub(crate) reset_feed: bool,
}

impl Marks {
    fn any(self) -> bool {
        self.claude
            || self.codex
            || self.antigravity
            || self.glm
            || self.kimi
            || self.openrouter
            || self.newapi
            || self.sub2api
            || self.dsh
            || self.cursor
            || self.workbuddy
            || self.reset_feed
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    pub(crate) claude: claude::State,
    pub(crate) codex: codex::State,
    pub(crate) antigravity: antigravity::State,
    pub(crate) glm: plan::State,
    pub(crate) kimi: plan::State,
    pub(crate) openrouter: relay::State,
    pub(crate) newapi: relay::State,
    pub(crate) sub2api: relay::State,
    pub(crate) dsh: dsh::State,
    pub(crate) cursor: cursor::State,
    pub(crate) workbuddy: workbuddy::State,
    window_subs: Vec<WindowSub>,
    pub(crate) reset_feed: reset_feed::State,
    watch: alerts::Watch,
    #[serde(skip)]
    pub(crate) facts: Option<(i64, Facts)>,
    #[serde(skip)]
    gathering: bool,
    #[serde(skip)]
    pub(crate) busy: Marks,
    #[serde(skip)]
    changed: Marks,
    #[serde(skip)]
    pub(crate) note: Option<&'static str>,
    #[serde(skip)]
    early: Option<i64>,
    #[serde(skip)]
    copied: bool,
    #[serde(skip)]
    pub(crate) asked: bool,
    #[serde(skip)]
    seen: Vec<Surface>,
    #[serde(skip)]
    trail: Option<Trail>,
    #[serde(skip)]
    told: Vec<String>,
    #[serde(skip)]
    banner_url: Option<String>,
    #[serde(skip)]
    report: Arc<Mutex<Report>>,
}

struct Server {
    report: Arc<Mutex<Report>>,
    handle: Handle<Act>,
}

impl AgentUsage for Server {
    fn usage(&self, _caller: Caller, ask: Ask) -> BoxFuture<'_, Result<Report, Failure>> {
        if ask.refresh {
            self.handle.post(Act::Refresh);
        }
        let report = self
            .report
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        Box::pin(async move { Ok(report) })
    }
}

pub(crate) fn now(env: &Env) -> i64 {
    i64::try_from(env.now_ms()).unwrap_or(i64::MAX)
}

pub(crate) fn local_now(env: &Env) -> i64 {
    i64::try_from(env.local_ms()).unwrap_or(i64::MAX)
}

pub(crate) fn host(cx: &Cx<Act>) -> Host {
    Host {
        fs: cx.service::<FsV1>(),
        net: cx.service::<NetV1>(),
        process: cx.service::<ProcessV1>(),
    }
}

fn reset_filter(env: &Env) -> Filter {
    Filter {
        claude: env.setting("claude"),
        codex: env.setting("codex"),
        antigravity: env.setting("antigravity"),
        completed: env.setting("officialResetCompleted"),
        scheduled: env.setting("officialResetScheduled"),
        banked: env.setting("officialResetBanked"),
    }
}

impl Limits {
    pub fn report(&self) -> Report {
        self.report
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn window_subs(&self) -> &[WindowSub] {
        &self.window_subs
    }

    fn accounts(&self, env: &Env) -> Vec<(&'static str, &Usage)> {
        [
            ("claudeCode", "claude", &self.claude.usage),
            ("codex", "codex", &self.codex.usage),
            ("antigravity", "antigravity", &self.antigravity.usage),
            ("glm", "glm", &self.glm.usage),
            ("kimi", "kimi", &self.kimi.usage),
        ]
        .into_iter()
        .filter(|(_, setting, _)| env.setting::<bool>(setting))
        .filter_map(|(id, _, usage)| Some((id, usage.as_ref()?)))
        .collect()
    }

    fn keys(&self, env: &Env) -> Vec<(&'static str, bool)> {
        [("glm", self.glm.saved), ("kimi", self.kimi.saved)]
            .into_iter()
            .filter(|(id, _)| env.setting::<bool>(id))
            .collect()
    }

    fn relays(&self, env: &Env) -> Vec<(Relay, &relay::State)> {
        [
            (Relay::OpenRouter, &self.openrouter),
            (Relay::NewApi, &self.newapi),
            (Relay::Sub2Api, &self.sub2api),
        ]
        .into_iter()
        .filter(|(relay, _)| env.setting::<bool>(relay.id()))
        .collect()
    }

    pub(crate) fn relay_slots(
        &mut self,
        relay: Relay,
    ) -> (&mut relay::State, &mut bool, &mut bool) {
        match relay {
            Relay::OpenRouter => (
                &mut self.openrouter,
                &mut self.busy.openrouter,
                &mut self.changed.openrouter,
            ),
            Relay::NewApi => (&mut self.newapi, &mut self.busy.newapi, &mut self.changed.newapi),
            Relay::Sub2Api => (
                &mut self.sub2api,
                &mut self.busy.sub2api,
                &mut self.changed.sub2api,
            ),
        }
    }

    fn planned(&mut self, cx: &mut Cx<Act>, kimi: bool, state: plan::State) {
        let (held, busy, changed) = if kimi {
            (&mut self.kimi, &mut self.busy.kimi, &mut self.changed.kimi)
        } else {
            (&mut self.glm, &mut self.busy.glm, &mut self.changed.glm)
        };
        *busy = false;
        if std::mem::take(changed) {
            self.read(cx);
            return;
        }
        *held = state;
        self.settled(cx);
    }

    fn relayed(&mut self, cx: &mut Cx<Act>, relay: Relay, state: relay::State) {
        let (held, busy, changed) = self.relay_slots(relay);
        *busy = false;
        if std::mem::take(changed) {
            self.read(cx);
            return;
        }
        let url = held.url.clone();
        *held = relay::State { url, ..state };
        self.settled(cx);
    }

    pub(crate) fn look_again(&self, cx: &mut Cx<Act>) {
        let watched = self.trail.is_some() || !self.seen.is_empty();
        let millis = if watched { SEEN_MS } else { UNSEEN_MS };
        let timer = cx.service::<TimerV1>();
        let after = After {
            id: TICK.to_owned(),
            millis,
            notice: None,
        };
        cx.send(async move { timer.after(Caller::default(), after).await });
    }

    fn too_soon(&self, cx: &mut Cx<Act>) -> Option<i64> {
        let paces = [
            ("claude", self.claude.pace.tried_ms),
            ("codex", self.codex.pace.tried_ms),
            ("glm", self.glm.pace.tried_ms),
            ("kimi", self.kimi.pace.tried_ms),
            ("cursor", self.cursor.pace.tried_ms),
            ("officialReset", self.reset_feed.last_attempt_ms),
        ];
        let tried = paces.iter().filter(|(key, at)| *at > 0 && cx.setting::<bool>(key)).map(|(_, at)| *at);
        let next = tried.map(|at| at + MINUTE).min()?;
        (next > now(cx)).then_some(next)
    }

    fn count_down(&self, cx: &mut Cx<Act>) {
        if self.early.is_none() {
            return;
        }
        let timer = cx.service::<TimerV1>();
        let after = After { id: EARLY.to_owned(), millis: 1_000, notice: None };
        cx.send(async move { timer.after(Caller::default(), after).await });
    }

    fn schedule_window_subs(&self, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerV1>();
        if let Some(earliest) = self.window_subs.iter().map(|sub| sub.resets_at_ms).min() {
            let at = At {
                id: WINDOW_SUB_TIMER.to_owned(),
                at_ms: earliest.saturating_add(alerts::DUE_GRACE_MS),
                notice: None,
            };
            cx.send(async move { timer.at(Caller::default(), at).await });
        } else {
            let cancel = Cancel {
                id: WINDOW_SUB_TIMER.to_owned(),
            };
            cx.send(async move { timer.cancel(Caller::default(), cancel).await.map(|_| ()) });
        }
    }

    pub(crate) fn refresh(&mut self, cx: &mut Cx<Act>, asked: bool) {
        self.asked |= asked;
        let keep = if asked { FACTS_FLOOR } else { FACTS_TTL };
        if self
            .facts
            .as_ref()
            .is_some_and(|(at, _)| now(cx) - at < keep)
        {
            self.read(cx);
            return;
        }
        self.look_again(cx);
        if !self.gathering {
            self.gathering = true;
            let gathered = host::gather(host(cx), cx.system() == "macos", cx.data_dir().to_owned());
            cx.run(gathered, |facts| Act::Facts(Box::new(facts)));
        }
    }

    fn text(env: &Env, alert: &Alert) -> String {
        let agent = show::short_name(&alert.agent);
        let span = show::span(env, &alert.window);
        match alert.kind {
            Kind::Low(percent) => env.tf(
                "alert.low",
                &[("agent", &agent), ("span", &span), ("percent", &percent)],
            ),
            Kind::Reset => env.tf("alert.reset", &[("agent", &agent), ("span", &span)]),
            Kind::Expiring(left) => {
                let minutes = ((left + 59_999) / 60_000).max(1);
                let hours = (minutes + 59) / 60;
                let (key, count) = if minutes < 60 {
                    ("alert.expiringMinutes", minutes)
                } else if hours < 48 {
                    ("alert.expiringHours", hours)
                } else {
                    ("alert.expiringDays", (hours + 23) / 24)
                };
                env.tf(key, &[("agent", &agent), ("count", &count)])
            }
        }
    }

    fn push_banner(
        &mut self,
        cx: &mut Cx<Act>,
        messages: Vec<String>,
        low: bool,
        url: Option<String>,
    ) {
        if messages.is_empty() {
            return;
        }
        if let Some(url) = url.filter(|url| reset_feed::is_safe_https_url(url)) {
            self.banner_url = Some(url);
        }
        self.told.extend(messages);
        let excess = self.told.len().saturating_sub(5);
        self.told.drain(..excess);
        let mut lines = self.told.iter().rev();
        let title = lines.next().cloned().unwrap_or_default();
        let mut buttons = Vec::new();
        if self.banner_url.is_some() {
            buttons.push(button(cx.t("alert.view")).on(Act::OpenBannerUrl));
        }
        buttons.push(button(cx.t("alert.open")).on(Act::Dismiss));
        let banner = Banner {
            title,
            body: lines.cloned().collect::<Vec<_>>().join("\n"),
            tone: if low { Tone::Warn } else { Tone::Good },
            level: Level::Active,
            buttons,
            ..Banner::default()
        };
        cx.banner(BANNER, &banner);
    }

    fn check_window_subs(&mut self, cx: &mut Cx<Act>) {
        let at = now(cx);
        let (due, remaining) = alerts::take_due_window_subs(&self.window_subs, at);
        if due.is_empty() && remaining.len() == self.window_subs.len() {
            return;
        }
        self.window_subs = remaining;
        self.schedule_window_subs(cx);
        if due.is_empty() {
            return;
        }
        let accounts = self.accounts(cx);
        let mut messages = Vec::new();
        for sub in due {
            let usage = accounts
                .iter()
                .find(|(id, _)| *id == sub.agent)
                .map(|(_, usage)| *usage);
            let confirmed = alerts::confirm_window_reset(&sub, usage, at);
            let key = if confirmed {
                "alert.reset"
            } else {
                "alert.estimatedReset"
            };
            let agent = show::short_name(&sub.agent);
            let span = show::span(cx, &sub.window);
            messages.push(cx.tf(key, &[("agent", &agent), ("span", &span)]));
        }
        self.push_banner(cx, messages, false, None);
    }

    fn alert(&mut self, cx: &mut Cx<Act>) {
        let at = now(cx);
        let percent = cx.setting::<u32>("alertPercent");
        let shown: Vec<(&str, Usage)> = self
            .accounts(cx)
            .into_iter()
            .map(|(id, usage)| (id, show::live(usage, at)))
            .collect();
        let watched = |id: &str| matches!(id, "claudeCode" | "codex" | "antigravity");
        let usages: Vec<(&str, &Usage)> = shown
            .iter()
            .filter(|(id, _)| watched(id))
            .map(|(id, usage)| (*id, usage))
            .collect();
        let mut alerts = self.watch.check(&usages, percent, at);
        for (id, usage) in &usages {
            alerts.extend(self.watch.expiring(id, &usage.reset_credits, at));
        }
        if !alerts.is_empty() {
            let low = alerts
                .iter()
                .any(|alert| matches!(alert.kind, Kind::Low(_)));
            let messages = alerts.iter().map(|alert| Self::text(cx, alert)).collect();
            self.push_banner(cx, messages, low, None);
        }
        self.check_window_subs(cx);
    }

    fn open_https(&self, cx: &mut Cx<Act>, target: String) {
        if reset_feed::is_safe_https_url(&target) {
            let shell = cx.service::<ShellIntegrationV1>();
            cx.send(async move { shell.open(Caller::default(), Open { target }).await });
        }
    }

    fn publish(&mut self, cx: &mut Cx<Act>) {
        let at = now(cx);
        let accounts = self
            .accounts(cx)
            .into_iter()
            .map(|(id, usage)| Account {
                id: id.to_owned(),
                usage: show::live(usage, at),
            })
            .collect();
        let report = Report { accounts };
        let changed = {
            let mut held = self.report.lock().unwrap_or_else(PoisonError::into_inner);
            let changed = *held != report;
            held.clone_from(&report);
            changed
        };
        if changed {
            cx.publish(AgentUsageV1::report(), &report);
        }
        let cursor_usage = (cx.setting::<bool>("cursor") && !self.cursor.windows.is_empty()).then(
            || Usage {
                updated_ms: self.cursor.updated_ms,
                models: self.cursor.windows.clone(),
                plan: self.cursor.plan.clone(),
                source: Source::Api,
                ..Usage::default()
            },
        );
        let mut bar_accounts = self.accounts(cx);
        if let Some(usage) = cursor_usage.as_ref() {
            bar_accounts.push(("cursor", usage));
        }
        let trail = show::bar(cx, &bar_accounts, at);
        if trail != self.trail {
            match &trail {
                Some(trail) => cx.trail(BAR, trail),
                None => cx.hide_trail(BAR),
            }
            let turned = trail.is_some() != self.trail.is_some();
            self.trail = trail;
            if turned {
                self.look_again(cx);
            }
        }
    }

    fn settled(&mut self, cx: &mut Cx<Act>) {
        self.alert(cx);
        self.publish(cx);
    }
}

impl Plugin for Limits {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        let at = now(env);
        let filter = reset_filter(env);
        let reset_on = env.setting::<bool>("officialReset");
        let shown = page::Shown {
            accounts: self.accounts(env),
            plans: self.keys(env),
            relays: self.relays(env),
            dsh: env.setting::<bool>("dsh").then_some(&self.dsh),
            cursor: env.setting::<bool>("cursor").then_some(&self.cursor),
            workbuddy: env.setting::<bool>("workbuddy").then_some(&self.workbuddy),
            window_subs: &self.window_subs,
            reset_events: if reset_on {
                reset_feed::active_events(&self.reset_feed.snapshot, &filter, at)
            } else {
                Vec::new()
            },
            reset_error: reset_on
                .then_some(self.reset_feed.snapshot.error.as_deref())
                .flatten(),
            note: self.note,
            reading: self.gathering || self.busy.any(),
            early: self.early,
            copied: self.copied,
        };
        page::page(env, &shown, at)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.provide::<AgentUsageV1>(Arc::new(Server {
            report: Arc::clone(&self.report),
            handle: cx.handle(),
        }));
        cx.watch(TimerV1::due(), (), Act::Due);
        self.window_subs = alerts::normalize_window_subs(std::mem::take(&mut self.window_subs));
        self.schedule_window_subs(cx);
        self.publish(cx);
        self.refresh(cx, false);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Due(due) => {
                if due.id == EARLY {
                    let now = now(cx);
                    self.early = self.early.filter(|at| *at > now);
                    self.count_down(cx);
                }
                if due.id == WINDOW_SUB_TIMER {
                    self.check_window_subs(cx);
                    self.refresh(cx, false);
                } else if due.id == TICK {
                    self.check_window_subs(cx);
                    self.publish(cx);
                    self.refresh(cx, false);
                }
            }
            Act::Refresh => {
                self.copied = false;
                self.early = self.too_soon(cx);
                self.count_down(cx);
                self.refresh(cx, true);
            }
            Act::CopyLogin => {
                let clipboard = cx.service::<ClipboardV1>();
                let write = Write { content: Content::text(LOGIN.to_owned()), unrecorded: false };
                cx.run(async move { clipboard.write(Caller::default(), write).await }, |done| Act::Copied(done.is_ok()));
            }
            Act::Copied(done) => self.copied = done,
            Act::Redeem(account) => {
                let credits = self.accounts(cx).into_iter().find(|(id, _)| *id == account);
                let url = credits.and_then(|(_, usage)| {
                    usage
                        .reset_credits
                        .iter()
                        .find_map(|credit| credit.redeem_url.clone())
                });
                if let Some(target) = url.filter(|url| PAGES.contains(&url.as_str())) {
                    let shell = cx.service::<ShellIntegrationV1>();
                    cx.send(async move { shell.open(Caller::default(), Open { target }).await });
                }
            }
            Act::ToggleSub(agent, window, resets_at_ms) => {
                alerts::toggle_window_sub(
                    &mut self.window_subs,
                    &agent,
                    &window,
                    resets_at_ms,
                    now(cx),
                );
                self.schedule_window_subs(cx);
            }
            Act::OpenReset(url) => self.open_https(cx, url),
            Act::OpenBannerUrl => {
                if let Some(url) = self.banner_url.take() {
                    self.open_https(cx, url);
                }
                self.told.clear();
                cx.hide_banner(BANNER);
            }
            Act::Form => self.form(cx),
            Act::Glm(state) => self.planned(cx, false, *state),
            Act::Kimi(state) => self.planned(cx, true, *state),
            Act::Kept(kimi, ok) => {
                self.note = (!ok).then_some("keys.failed");
                if ok {
                    let (held, busy, changed) = if kimi {
                        (&mut self.kimi, self.busy.kimi, &mut self.changed.kimi)
                    } else {
                        (&mut self.glm, self.busy.glm, &mut self.changed.glm)
                    };
                    *held = plan::State::default();
                    *changed = busy;
                    self.publish(cx);
                    self.refresh(cx, false);
                }
            }
            Act::Relay(relay, state) => self.relayed(cx, relay, *state),
            Act::RelayMoved(relay, url, ok) => {
                self.note = Some(if ok { "keys.moved" } else { "keys.failed" });
                if ok {
                    let (held, busy, changed) = self.relay_slots(relay);
                    *held = relay::State {
                        url,
                        ..relay::State::default()
                    };
                    *changed = *busy;
                    self.publish(cx);
                    self.refresh(cx, false);
                }
            }
            Act::RelayKept(relay, ok) => {
                self.note = (!ok).then_some("keys.failed");
                if ok {
                    let (held, busy, changed) = self.relay_slots(relay);
                    let url = held.url.clone();
                    *held = relay::State {
                        url,
                        ..relay::State::default()
                    };
                    *changed = *busy;
                    self.publish(cx);
                    self.refresh(cx, false);
                }
            }
            Act::Dsh(state) => {
                self.busy.dsh = false;
                self.dsh = *state;
                self.settled(cx);
            }
            Act::Cursor(state) => {
                self.busy.cursor = false;
                self.cursor = *state;
                self.settled(cx);
            }
            Act::Workbuddy(state) => {
                self.busy.workbuddy = false;
                self.workbuddy = *state;
                self.settled(cx);
            }
            Act::ResetFeed(state, fresh) => {
                self.busy.reset_feed = false;
                self.reset_feed = *state;
                let filter = reset_filter(cx);
                let at = now(cx);
                let matched: Vec<&OfficialResetEvent> =
                    fresh.iter().filter(|event| filter.matches(event)).collect();
                if !matched.is_empty() {
                    let url = matched
                        .iter()
                        .find_map(|event| reset_feed::action_url(event))
                        .map(str::to_owned);
                    let messages = matched
                        .iter()
                        .map(|event| show::official_reset_text(cx, event, at).0)
                        .collect();
                    self.push_banner(cx, messages, false, url);
                }
            }
            Act::Dismiss => {
                self.told.clear();
                self.banner_url = None;
                cx.hide_banner(BANNER);
            }
            Act::Facts(facts) => {
                self.gathering = false;
                self.facts = Some((now(cx), *facts));
                self.read(cx);
            }
            Act::Claude(state) => {
                self.busy.claude = false;
                self.claude = *state;
                self.settled(cx);
            }
            Act::Codex(state) => {
                self.busy.codex = false;
                self.codex = *state;
                self.settled(cx);
            }
            Act::Antigravity(state) => {
                let week = state.week_wanted;
                self.antigravity = *state;
                if week {
                    self.week(cx);
                } else {
                    self.busy.antigravity = false;
                }
                self.settled(cx);
            }
        }
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        self.seen.retain(|seen| seen != surface);
        if visible {
            self.seen.push(surface.clone());
            self.refresh(cx, false);
        }
    }

    fn banner_closed(&mut self, id: &str, why: Closed, _cx: &mut Cx<Act>) {
        if id == BANNER && why != Closed::Withdrawn {
            self.told.clear();
            self.banner_url = None;
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.facts = None;
        self.copied = false;
        self.publish(cx);
        self.refresh(cx, false);
    }
}

fuyu_plugin::export!(Limits);
