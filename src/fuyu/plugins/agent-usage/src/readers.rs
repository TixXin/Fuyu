use crate::services::{DbV1, SecretsV1};
use fuyu_plugin::Cx;

use crate::{
    Act, Limits, antigravity, claude, codex, cursor, dsh, host,
    host::Facts,
    local_now, now,
    plan::{self, Plan},
    relay::{self, Relay},
    reset_feed, workbuddy,
};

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
    pub(crate) fn any(self) -> bool {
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

#[derive(Clone, Copy)]
pub(crate) enum Own {
    Claude,
    Codex,
    Antigravity,
}

fn settings_of(cx: &Cx<Act>, own: Own) -> String {
    let text = |key| cx.setting::<String>(key);
    let on = |key| cx.setting::<bool>(key);
    match own {
        Own::Claude => format!(
            "{}\n{}\n{}\n{}\n{}",
            on("claude"),
            text("claudeDir"),
            text("proxy"),
            on("askWhenStale"),
            on("askAnthropic"),
        ),
        Own::Codex => format!("{}\n{}\n{}", on("codex"), text("codexDir"), on("codexOfficial")),
        Own::Antigravity => format!(
            "{}\n{}\n{}",
            on("antigravity"),
            text("geminiDir"),
            text("proxy"),
        ),
    }
}

impl Limits {
    pub(crate) fn outdated(&self, cx: &Cx<Act>, own: Own) -> bool {
        self.asked_with[own as usize] != settings_of(cx, own)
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
            let read = plan::read(host(cx, self.files.clone()), secrets, facts, options, state.clone());
            cx.run(read, move |state| {
                if kimi {
                    Act::Kimi(Box::new(state))
                } else {
                    Act::Glm(Box::new(state))
                }
            });
        }
    }

    fn read_relay(&mut self, cx: &mut Cx<Act>, relay: Relay, facts: Facts, manual: bool) {
        let enabled = cx.setting::<bool>(relay.id());
        let proxy_setting: String = cx.setting("proxy");
        let at = now(cx);
        let (state, busy, _) = self.relay_slots(relay);
        if !enabled {
            state.wallets.clear();
            state.problem = None;
            return;
        }
        if *busy {
            return;
        }
        *busy = true;
        let snapshot = state.clone();
        let options = relay::Options {
            relay,
            proxy_setting,
            manual,
            now: at,
        };
        let secrets = cx.service::<SecretsV1>();
        let task = relay::read(host(cx, self.files.clone()), secrets, facts, options, snapshot);
        cx.run(task, move |state| Act::Relay(relay, Box::new(state)));
    }

    pub(crate) fn read(&mut self, cx: &mut Cx<Act>) {
        let Some((_, facts)) = self.facts.clone() else {
            return;
        };
        self.look_again(cx);
        let manual = std::mem::take(&mut self.asked);
        let at = now(cx);
        self.awaiting_zai &= Self::glm(cx) != Plan::Zai;
        if !self.adopting && !self.awaiting_zai {
            let glm = Self::glm(cx);
            self.plan(cx, glm, facts.clone(), manual);
        }
        if !self.adopting {
            self.plan(cx, Plan::Kimi, facts.clone(), manual);
            for relay in [Relay::OpenRouter, Relay::NewApi, Relay::Sub2Api] {
                self.read_relay(cx, relay, facts.clone(), manual);
            }
        }
        if !cx.setting::<bool>("claude") {
            self.claude.usage = None;
        } else if !self.busy.claude {
            self.busy.claude = true;
            self.asked_with[Own::Claude as usize] = settings_of(cx, Own::Claude);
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
                now: at,
            };
            let read = claude::read(host(cx, self.files.clone()), facts.clone(), options, self.claude.clone());
            cx.run(read, |state| Act::Claude(Box::new(state)));
        }
        if !cx.setting::<bool>("codex") {
            self.codex.usage = None;
        } else if !self.busy.codex {
            self.busy.codex = true;
            self.asked_with[Own::Codex as usize] = settings_of(cx, Own::Codex);
            let options = codex::Options {
                dir_setting: cx.setting("codexDir"),
                official: cx.setting("codexOfficial"),
                manual,
                now: at,
            };
            let read = codex::read(host(cx, self.files.clone()), facts.clone(), options, self.codex.clone());
            cx.run(read, |state| Act::Codex(Box::new(state)));
        }
        if !cx.setting::<bool>("antigravity") {
            self.antigravity.usage = None;
        } else if !self.busy.antigravity {
            self.busy.antigravity = true;
            self.asked_with[Own::Antigravity as usize] = settings_of(cx, Own::Antigravity);
            let options = antigravity::Options {
                dir_setting: cx.setting("geminiDir"),
                proxy_setting: cx.setting("proxy"),
                manual,
                now: at,
            };
            let read =
                antigravity::read(host(cx, self.files.clone()), facts.clone(), options, self.antigravity.clone());
            cx.run(read, |state| Act::Antigravity(Box::new(state)));
        }
        if !cx.setting::<bool>("dsh") {
            self.dsh.wallets.clear();
            self.dsh.problem = None;
        } else if !self.busy.dsh {
            self.busy.dsh = true;
            let options = dsh::Options {
                dir_setting: cx.setting("dshDir"),
                proxy_setting: cx.setting("proxy"),
                manual,
                now: at,
            };
            let read = dsh::read(host(cx, self.files.clone()), facts.clone(), options, self.dsh.clone());
            cx.run(read, |state| Act::Dsh(Box::new(state)));
        }
        if !cx.setting::<bool>("cursor") {
            self.cursor.windows.clear();
            self.cursor.problem = None;
        } else if !self.busy.cursor {
            self.busy.cursor = true;
            let options = cursor::Options {
                proxy_setting: cx.setting("proxy"),
                manual,
                now: at,
            };
            let db = cx.service::<DbV1>();
            let read = cursor::read(host(cx, self.files.clone()), db, facts.clone(), options, self.cursor.clone());
            cx.run(read, |state| Act::Cursor(Box::new(state)));
        }
        if !cx.setting::<bool>("workbuddy") {
            self.workbuddy.credits = None;
            self.workbuddy.no_sessions = false;
        } else if !self.busy.workbuddy {
            self.busy.workbuddy = true;
            let options = workbuddy::Options {
                dir_setting: cx.setting("workbuddyDir"),
                manual,
                now: at,
                local_now: local_now(cx),
            };
            let read = workbuddy::read(host(cx, self.files.clone()), facts.clone(), options, self.workbuddy.clone());
            cx.run(read, |state| Act::Workbuddy(Box::new(state)));
        }
        if cx.setting::<bool>("officialReset") && !self.busy.reset_feed {
            self.busy.reset_feed = true;
            let mins = cx.setting::<f64>("officialResetInterval");
            let mins = if mins >= 5.0 { mins.min(60.0) } else { 15.0 };
            let options = reset_feed::Options {
                interval_ms: (mins * 60_000.0) as i64,
                proxy_setting: cx.setting("proxy"),
                manual,
                now: at,
            };
            let read = reset_feed::read(host(cx, self.files.clone()), facts, options, self.reset_feed.clone());
            cx.run(read, |(state, fresh)| {
                Act::ResetFeed(Box::new(state), fresh)
            });
        }
    }

    pub(crate) fn week(&mut self, cx: &mut Cx<Act>) {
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
        let asked = antigravity::week(host(cx, self.files.clone()), facts, options, self.antigravity.clone());
        cx.run(asked, |state| Act::Antigravity(Box::new(state)));
    }
}
