pub mod alerts;
pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod host;
pub mod http;
pub mod pace;
pub mod page;
pub mod parse;
pub mod plan;
pub mod show;

use std::sync::{Arc, Mutex, PoisonError};

use fuyu_contracts_ai::usage::{Account, AgentUsage, AgentUsageV1, Ask, Report, Usage};
use fuyu_plugin::{
    Closed, Cx, Env, Failure, Handle, Node, Plugin, Surface, Texts,
    api::{BoxFuture, Caller},
    view::{Banner, Level, Tone, Trail, button},
};
use fuyu_system_base::timer::{After, Due, TimerV1};
use fuyu_system_data::fs::FsV1;
use fuyu_system_input::clipboard::{ClipboardV1, Content, Write};
use fuyu_system_integration::shell::{Open, ShellIntegrationV1};
use fuyu_system_machine::process::ProcessV1;
use fuyu_system_machine::secrets::{Remove, SecretsV1, Set};
use fuyu_system_net::net::NetV1;
use serde::{Deserialize, Serialize};

use crate::{
    alerts::{Alert, Kind},
    host::{Facts, Host},
    pace::MINUTE,
    plan::Plan,
};

const TICK: &str = "tick";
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
    Redeem(String),
    CopyLogin,
    #[serde(skip)]
    Copied(bool),
    Dismiss,
    Form,
    #[serde(skip)]
    Glm(Box<plan::State>),
    #[serde(skip)]
    Kimi(Box<plan::State>),
    #[serde(skip)]
    Kept(bool, bool),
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
struct Marks {
    claude: bool,
    codex: bool,
    antigravity: bool,
    glm: bool,
    kimi: bool,
}

impl Marks {
    fn any(self) -> bool {
        self.claude || self.codex || self.antigravity || self.glm || self.kimi
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    claude: claude::State,
    codex: codex::State,
    antigravity: antigravity::State,
    glm: plan::State,
    kimi: plan::State,
    watch: alerts::Watch,
    #[serde(skip)]
    facts: Option<(i64, Facts)>,
    #[serde(skip)]
    gathering: bool,
    #[serde(skip)]
    busy: Marks,
    #[serde(skip)]
    changed: Marks,
    #[serde(skip)]
    note: Option<&'static str>,
    #[serde(skip)]
    early: Option<i64>,
    #[serde(skip)]
    copied: bool,
    #[serde(skip)]
    asked: bool,
    #[serde(skip)]
    seen: Vec<Surface>,
    #[serde(skip)]
    trail: Option<Trail>,
    #[serde(skip)]
    told: Vec<String>,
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

fn now(env: &Env) -> i64 {
    i64::try_from(env.now_ms()).unwrap_or(i64::MAX)
}

fn host(cx: &Cx<Act>) -> Host {
    Host {
        fs: cx.service::<FsV1>(),
        net: cx.service::<NetV1>(),
        process: cx.service::<ProcessV1>(),
    }
}

impl Limits {
    pub fn report(&self) -> Report {
        self.report
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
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

    fn plan(&mut self, cx: &mut Cx<Act>, plan: Plan, facts: Facts, manual: bool) {
        let kimi = plan == Plan::Kimi;
        let (state, busy) = if kimi {
            (&mut self.kimi, &mut self.busy.kimi)
        } else {
            (&mut self.glm, &mut self.busy.glm)
        };
        if !cx.setting::<bool>(plan.id()) {
            state.usage = None;
        } else if !*busy {
            *busy = true;
            let options = plan::Options {
                plan,
                dir_setting: cx.setting("claudeDir"),
                manual,
                now: now(cx),
            };
            let secrets = cx.service::<SecretsV1>();
            let read = plan::read(host(cx), secrets, facts, options, state.clone());
            cx.run(read, move |state| {
                if kimi {
                    Act::Kimi(Box::new(state))
                } else {
                    Act::Glm(Box::new(state))
                }
            });
        }
    }

    fn form(&mut self, cx: &mut Cx<Act>) {
        let Some(row) = cx.row().map(str::to_owned) else {
            return;
        };
        let (id, forget) = match row.strip_suffix(".forget") {
            Some(id) => (id, true),
            None => (row.as_str(), false),
        };
        let Some(id) = ["glm", "kimi"].into_iter().find(|known| *known == id) else {
            return;
        };
        let text: String = if forget {
            String::new()
        } else {
            cx.value().unwrap_or_default()
        };
        let value = text.trim().to_owned();
        let usable =
            value.len() <= plan::MAX_KEY && value.bytes().all(|byte| byte.is_ascii_graphic());
        self.note = (!usable).then_some("keys.invalid");
        if !usable {
            return;
        }
        let secrets = cx.service::<SecretsV1>();
        let name = id.to_owned();
        let kept = async move {
            let caller = Caller::default();
            if value.is_empty() {
                secrets.remove(caller, Remove { name }).await.is_ok()
            } else {
                secrets.set(caller, Set { name, value }).await.is_ok()
            }
        };
        let kimi = id == "kimi";
        cx.run(kept, move |ok| Act::Kept(kimi, ok));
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

    fn look_again(&self, cx: &mut Cx<Act>) {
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

    fn refresh(&mut self, cx: &mut Cx<Act>, asked: bool) {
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

    fn read(&mut self, cx: &mut Cx<Act>) {
        let Some((_, facts)) = self.facts.clone() else {
            return;
        };
        self.look_again(cx);
        let manual = std::mem::take(&mut self.asked);
        let now = now(cx);
        let zai = cx.setting::<String>("glmPlatform") == "zai";
        let glm = if zai { Plan::Zai } else { Plan::Glm };
        self.plan(cx, glm, facts.clone(), manual);
        self.plan(cx, Plan::Kimi, facts.clone(), manual);
        if !cx.setting::<bool>("claude") {
            self.claude.usage = None;
        } else if !self.busy.claude {
            self.busy.claude = true;
            let minutes = cx.setting::<f64>("intervalMinutes");
            let minutes = if minutes >= 5.0 {
                minutes.min(120.0)
            } else {
                5.0
            };
            let options = claude::Options {
                dir_setting: cx.setting("claudeDir"),
                proxy_setting: cx.setting("proxy"),
                ask_when_stale: cx.setting("askWhenStale"),
                ask_anthropic: cx.setting("askAnthropic"),
                interval_ms: (minutes * 60_000.0) as i64,
                manual,
                now,
            };
            let read = claude::read(host(cx), facts.clone(), options, self.claude.clone());
            cx.run(read, |state| Act::Claude(Box::new(state)));
        }
        if !cx.setting::<bool>("codex") {
            self.codex.usage = None;
        } else if !self.busy.codex {
            self.busy.codex = true;
            let options = codex::Options {
                dir_setting: cx.setting("codexDir"),
                official: cx.setting("codexOfficial"),
                manual,
                now,
            };
            let read = codex::read(host(cx), facts.clone(), options, self.codex.clone());
            cx.run(read, |state| Act::Codex(Box::new(state)));
        }
        if !cx.setting::<bool>("antigravity") {
            self.antigravity.usage = None;
        } else if !self.busy.antigravity {
            self.busy.antigravity = true;
            let options = antigravity::Options {
                dir_setting: cx.setting("geminiDir"),
                proxy_setting: cx.setting("proxy"),
                manual,
                now,
            };
            let read = antigravity::read(host(cx), facts, options, self.antigravity.clone());
            cx.run(read, |state| Act::Antigravity(Box::new(state)));
        }
    }

    fn week(&mut self, cx: &mut Cx<Act>) {
        let Some((_, facts)) = self.facts.clone() else {
            self.busy.antigravity = false;
            return;
        };
        let options = antigravity::Options {
            dir_setting: cx.setting("geminiDir"),
            proxy_setting: cx.setting("proxy"),
            manual: false,
            now: now(cx),
        };
        let asked = antigravity::week(host(cx), facts, options, self.antigravity.clone());
        cx.run(asked, |state| Act::Antigravity(Box::new(state)));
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

    fn alert(&mut self, cx: &mut Cx<Act>) {
        let now = now(cx);
        let percent = cx.setting::<u32>("alertPercent");
        let shown: Vec<(&str, Usage)> = self
            .accounts(cx)
            .into_iter()
            .map(|(id, usage)| (id, show::live(usage, now)))
            .collect();
        let watched = |id: &str| matches!(id, "claudeCode" | "codex" | "antigravity");
        let usages: Vec<(&str, &Usage)> = shown
            .iter()
            .filter(|(id, _)| watched(id))
            .map(|(id, usage)| (*id, usage))
            .collect();
        let mut alerts = self.watch.check(&usages, percent, now);
        for (id, usage) in &usages {
            alerts.extend(self.watch.expiring(id, &usage.reset_credits, now));
        }
        if alerts.is_empty() {
            return;
        }
        let low = alerts
            .iter()
            .any(|alert| matches!(alert.kind, Kind::Low(_)));
        self.told
            .extend(alerts.iter().map(|alert| Self::text(cx, alert)));
        let excess = self.told.len().saturating_sub(5);
        self.told.drain(..excess);
        let mut lines = self.told.iter().rev();
        let title = lines.next().cloned().unwrap_or_default();
        let banner = Banner {
            title,
            body: lines.cloned().collect::<Vec<_>>().join("\n"),
            tone: if low { Tone::Warn } else { Tone::Good },
            level: Level::Active,
            buttons: vec![button(cx.t("alert.open")).on(Act::Dismiss)],
            ..Banner::default()
        };
        cx.banner(BANNER, &banner);
    }

    fn publish(&mut self, cx: &mut Cx<Act>) {
        let now = now(cx);
        let accounts = self
            .accounts(cx)
            .into_iter()
            .map(|(id, usage)| Account {
                id: id.to_owned(),
                usage: show::live(usage, now),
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
        let trail = show::bar(cx, &self.accounts(cx), now);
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
        let shown = page::Shown {
            accounts: self.accounts(env),
            plans: self.keys(env),
            note: self.note,
            reading: self.gathering || self.busy.any(),
            early: self.early,
            copied: self.copied,
        };
        page::page(env, &shown, now(env))
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.provide::<AgentUsageV1>(Arc::new(Server {
            report: Arc::clone(&self.report),
            handle: cx.handle(),
        }));
        cx.watch(TimerV1::due(), (), Act::Due);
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
                if due.id == TICK {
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
            Act::Dismiss => {
                self.told.clear();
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
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.facts = None;
        self.publish(cx);
        self.refresh(cx, false);
    }
}

fuyu_plugin::export!(Limits);
