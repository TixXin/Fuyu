mod model;
mod serve;
mod view;

use std::sync::Arc;

use fuyu_contracts_agents::Session;
use fuyu_contracts_agents::agents::AgentsV1;
use fuyu_contracts_agents::keep_awake::{KeepAwakeV1, PHONE_LEASE_MS, Phone, Status};
use fuyu_contracts_plugins::commands::{CommandsV1, Plugin as Installed};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Banner, IconSource, Tone};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts, Watch};
use fuyu_system_base::timer::{At, Cancel, Due, Every, TimerV1};
use fuyu_system_machine::power::{Awake, KeepAwake as Wish, PowerV1, Source};
use serde::{Deserialize, Serialize};

use crate::model::{Manual, Preset, Share, busy};
use crate::serve::{Service, Shared};

pub const HEADER: &str = "button";
pub const PAGE: &str = "timer";
pub const BANNER: &str = "toggled";

const ENDS: &str = "manual";
const PHONE: &str = "phone";
const TICK: &str = "tick";
const TICK_MS: u64 = 30_000;
const RETRY_MS: u64 = 60_000;
const BANNER_MS: u64 = 2_500;

struct Hold {
    watch: Watch,
    display: bool,
    held: bool,
    before: Option<Watch>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KeepAwake {
    manual: Option<Manual>,
    phone: Phone,
    phone_until_ms: u64,
    phone_from: String,
    agent: bool,
    battery: bool,
    #[serde(skip)]
    holds: [Option<Hold>; 3],
    #[serde(skip)]
    resumed: bool,
    #[serde(skip)]
    asking: bool,
    #[serde(skip)]
    again: bool,
    #[serde(skip)]
    phone_news: u64,
    #[serde(skip)]
    retry_ms: u64,
    #[serde(skip)]
    ticking: bool,
    #[serde(skip)]
    announce: bool,
    #[serde(skip)]
    problem: Option<String>,
    #[serde(skip)]
    shared: Shared,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Pick,
    #[serde(skip)]
    Awake(Share, bool, Awake),
    #[serde(skip)]
    Source(Source),
    #[serde(skip)]
    Nudge,
    #[serde(skip)]
    Sessions(Result<Vec<Session>, Failure>),
    #[serde(skip)]
    Phone(String, Phone),
    #[serde(skip)]
    Changed,
    #[serde(skip)]
    Installed(u64, Result<Vec<Installed>, Failure>),
    #[serde(skip)]
    Due(Due),
}

impl KeepAwake {
    pub(crate) fn manual(&self) -> Option<Manual> {
        self.manual
    }

    pub(crate) fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    pub(crate) fn asking(&self) -> bool {
        self.holds.iter().flatten().any(|hold| !hold.held) && !self.held_any()
    }

    fn held_any(&self) -> bool {
        self.holds.iter().flatten().any(|hold| hold.held)
    }

    fn held(&self, share: Share) -> bool {
        self.holds[share as usize].as_ref().is_some_and(|hold| hold.held)
    }

    pub(crate) fn status(&self, _env: &Env) -> Status {
        let manual = self.held(Share::Manual);
        Status::new()
            .with_active(self.held_any())
            .with_agent(self.held(Share::Agent))
            .with_manual(manual)
            .with_phone(self.held(Share::Phone))
            .with_display(self.holds.iter().flatten().any(|hold| hold.held && hold.display))
            .with_until_ms(self.manual.filter(|_| manual).and_then(|manual| manual.until_ms))
    }

    fn take(&mut self, share: Share, cx: &mut Cx<Act>) -> bool {
        let display = cx.setting("agentKeepAwakeDisplay");
        let slot = &mut self.holds[share as usize];
        if slot.as_ref().is_some_and(|hold| hold.display == display) {
            return false;
        }
        let wish = Wish::new().with_display(display).with_reason(share.reason().to_owned());
        let watch = cx.watch(PowerV1::awake(), wish, move |awake| Act::Awake(share, display, awake));
        let Some(old) = slot.replace(Hold { watch, display, held: false, before: None }) else { return true };
        if let Some(older) = old.before {
            cx.unwatch(older);
        }
        if let Some(hold) = slot {
            hold.held = old.held;
            hold.before = Some(old.watch);
        }
        false
    }

    fn release(&mut self, share: Share, cx: &mut Cx<Act>) {
        if let Some(hold) = self.holds[share as usize].take() {
            cx.unwatch(hold.watch);
            if let Some(before) = hold.before {
                cx.unwatch(before);
            }
        }
        if share == Share::Agent {
            self.agent = false;
        }
    }

    fn start_manual(&mut self, preset: Preset, cx: &mut Cx<Act>) {
        self.problem = None;
        if preset == Preset::Off {
            return self.end_manual(cx);
        }
        let until_ms = preset.millis().map(|millis| cx.now_ms() + millis);
        let since_ms = self.manual.map_or(0, |manual| manual.since_ms);
        self.manual = Some(Manual { until_ms, since_ms });
        self.resumed = false;
        self.take(Share::Manual, cx);
        self.ring_at_end(cx);
    }

    fn end_manual(&mut self, cx: &mut Cx<Act>) {
        self.manual = None;
        self.release(Share::Manual, cx);
        self.ring_at_end(cx);
    }

    fn ring_at_end(&self, cx: &mut Cx<Act>) {
        match self.manual.and_then(|manual| manual.until_ms) {
            Some(until) => ring_at(ENDS, until, cx),
            None => cancel(ENDS, cx),
        }
    }

    fn heard(&mut self, share: Share, display: bool, awake: Awake, cx: &mut Cx<Act>) {
        let Some(hold) = self.holds[share as usize].as_mut().filter(|hold| hold.display == display) else { return };
        hold.held = awake.held;
        if let Some(before) = hold.before.take() {
            cx.unwatch(before);
        }
        if !awake.held {
            self.problem = Some(awake.problem.unwrap_or_default());
            self.retry_ms = cx.now_ms() + RETRY_MS;
            match share {
                Share::Manual => self.end_manual(cx),
                Share::Agent | Share::Phone => self.release(share, cx),
            }
        } else {
            self.problem = None;
            if share == Share::Manual {
                self.keep_or_forget(awake.since_ms, cx);
            }
        }
        if share == Share::Manual && std::mem::take(&mut self.announce) {
            self.tell(cx);
        }
    }

    fn keep_or_forget(&mut self, since_ms: u64, cx: &mut Cx<Act>) {
        let resumed = std::mem::take(&mut self.resumed);
        let Some(manual) = self.manual.as_mut() else { return };
        if resumed && manual.since_ms != since_ms {
            return self.end_manual(cx);
        }
        manual.since_ms = since_ms;
    }

    fn tell(&self, cx: &mut Cx<Act>) {
        let status = self.status(cx);
        let (title, tone) = match (&self.problem, self.manual) {
            (Some(why), _) => (cx.tf("state.refused", &[("why", why)]), Tone::Warn),
            (None, Some(_)) => (view::state(status, cx), Tone::Accent),
            (None, None) => (cx.t("banner.off").to_owned(), Tone::Plain),
        };
        let icon = Some(IconSource::Name("coffee".to_owned()));
        cx.banner(BANNER, &Banner::new().with_title(title).with_icon(icon).with_tone(tone).with_ttl_ms(BANNER_MS));
    }

    fn phone_connected(&self, now_ms: u64) -> bool {
        self.phone.connected && now_ms < self.phone_until_ms
    }

    fn follow_phone(&mut self, cx: &mut Cx<Act>) {
        let connected = self.phone_connected(cx.now_ms());
        if !connected {
            self.phone = Phone::default();
        }
        if connected && self.phone.keep_awake {
            if cx.now_ms() >= self.retry_ms {
                self.take(Share::Phone, cx);
            }
        } else {
            self.release(Share::Phone, cx);
        }
    }

    fn told_of_phone(&mut self, from: String, phone: Phone, cx: &mut Cx<Act>) {
        self.phone = phone;
        self.phone_from = from;
        self.phone_news += 1;
        self.phone_until_ms = cx.now_ms() + PHONE_LEASE_MS;
        if phone.connected {
            ring_at(PHONE, self.phone_until_ms, cx);
        } else {
            cancel(PHONE, cx);
        }
        self.follow_phone(cx);
        self.follow_agents(cx);
        self.check_teller(cx);
    }

    fn check_teller(&self, cx: &mut Cx<Act>) {
        if !self.phone.connected || self.phone_from.is_empty() {
            return;
        }
        let news = self.phone_news;
        let service = cx.service::<CommandsV1>();
        cx.run(async move { service.plugins(Caller::default(), ()).await }, move |found| Act::Installed(news, found));
    }

    fn told_of_plugins(&mut self, news: u64, found: Result<Vec<Installed>, Failure>, cx: &mut Cx<Act>) {
        let Ok(plugins) = found else { return };
        let there = plugins.iter().any(|plugin| plugin.on && plugin.id == self.phone_from);
        if news == self.phone_news && self.phone.connected && !there {
            self.told_of_phone(String::new(), Phone::default(), cx);
        }
    }

    fn agents_may(&self, env: &Env) -> bool {
        let everywhere = env.setting::<String>("agentKeepAwakeScope") == "always";
        env.setting::<bool>("agentKeepAwake")
            && (everywhere || self.phone_connected(env.now_ms()))
            && (!self.battery || env.setting::<bool>("agentKeepAwakeOnBattery"))
    }

    fn follow_agents(&mut self, cx: &mut Cx<Act>) {
        if !self.agents_may(cx) {
            return self.release(Share::Agent, cx);
        }
        if self.asking {
            self.again = true;
            return;
        }
        self.asking = true;
        let service = cx.service::<AgentsV1>();
        cx.run(async move { service.sessions(Caller::default(), ()).await }, Act::Sessions);
    }

    fn told_of_agents(&mut self, sessions: Result<Vec<Session>, Failure>, cx: &mut Cx<Act>) {
        self.asking = false;
        let again = std::mem::take(&mut self.again);
        let now = cx.now_ms();
        let busy = sessions.is_ok_and(|sessions| busy(&sessions, now));
        let mut fresh = false;
        if !busy || !self.agents_may(cx) {
            self.release(Share::Agent, cx);
        } else if now >= self.retry_ms {
            fresh = self.take(Share::Agent, cx);
            self.agent = true;
        }
        if again || fresh {
            self.follow_agents(cx);
        }
    }

    fn settle(&mut self, cx: &mut Cx<Act>) {
        let seen = [Surface::new(fuyu_plugin::Point::Header, HEADER), Surface::new(fuyu_plugin::Point::Settings, PAGE)];
        let counting = self.manual.is_some_and(|manual| manual.until_ms.is_some());
        let wanted = self.agent || (counting && seen.iter().any(|surface| cx.is_visible(surface)));
        if wanted != self.ticking {
            self.ticking = wanted;
            if wanted {
                let service = cx.service::<TimerV1>();
                let every = Every::new(TICK.to_owned(), TICK_MS);
                cx.send(async move { service.every(Caller::default(), every).await });
            } else {
                cancel(TICK, cx);
            }
        }
        let status = self.status(cx);
        if status != self.shared.get() {
            self.shared.set(status);
            cx.publish(KeepAwakeV1::status(), &status);
        }
    }
}

fn ring_at(id: &str, at_ms: u64, cx: &mut Cx<Act>) {
    let service = cx.service::<TimerV1>();
    let at = At::new(id.to_owned(), i64::try_from(at_ms).unwrap_or(i64::MAX));
    cx.send(async move { service.at(Caller::default(), at).await });
}

fn cancel(id: &str, cx: &mut Cx<Act>) {
    let service = cx.service::<TimerV1>();
    let id = id.to_owned();
    cx.send(async move { service.cancel(Caller::default(), Cancel::new(id)).await.map(drop) });
}

impl Plugin for KeepAwake {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        view::surface(self, surface, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.provide::<KeepAwakeV1>(Arc::new(Service { handle: cx.handle(), shared: self.shared.clone() }));
        cx.publish(KeepAwakeV1::status(), &Status::default());
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(PowerV1::source(), (), Act::Source);
        cx.watch(AgentsV1::sessions(), (), |_| Act::Nudge);
        cx.watch(CommandsV1::changed(), (), |()| Act::Changed);
        self.manual = self.manual.filter(|manual| !manual.over(cx.now_ms()));
        self.resumed = self.manual.is_some();
        if self.resumed {
            self.take(Share::Manual, cx);
        }
        if self.agent && self.agents_may(cx) {
            self.take(Share::Agent, cx);
        }
        self.follow_phone(cx);
        self.follow_agents(cx);
        self.check_teller(cx);
        self.settle(cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.retry_ms = 0;
        for share in Share::ALL {
            if self.holds[share as usize].is_some() {
                self.take(share, cx);
            }
        }
        self.follow_phone(cx);
        self.follow_agents(cx);
        self.settle(cx);
    }

    fn visible(&mut self, _: &Surface, _: bool, cx: &mut Cx<Act>) {
        self.settle(cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command != "hour" {
            return;
        }
        if self.manual.is_some() {
            self.start_manual(Preset::Off, cx);
            self.tell(cx);
        } else {
            self.announce = true;
            self.start_manual(Preset::Hour, cx);
        }
        self.settle(cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Pick => {
                let picked = cx.value::<Vec<String>>().and_then(|ids| Preset::find(ids.first()?));
                if let Some(preset) = picked {
                    self.start_manual(preset, cx);
                }
            }
            Act::Awake(share, display, awake) => self.heard(share, display, awake, cx),
            Act::Source(source) => {
                self.battery = source.battery;
                self.follow_agents(cx);
            }
            Act::Nudge => self.follow_agents(cx),
            Act::Sessions(sessions) => self.told_of_agents(sessions, cx),
            Act::Phone(from, phone) => self.told_of_phone(from, phone, cx),
            Act::Changed => {
                self.follow_agents(cx);
                self.check_teller(cx);
            }
            Act::Installed(news, found) => self.told_of_plugins(news, found, cx),
            Act::Due(due) => {
                if self.manual.is_some_and(|manual| manual.over(cx.now_ms())) {
                    self.end_manual(cx);
                }
                if due.id == PHONE || due.id == TICK {
                    self.follow_phone(cx);
                    self.follow_agents(cx);
                }
            }
        }
        self.settle(cx);
    }
}

fuyu_plugin::export!(KeepAwake);
