pub mod model;
mod page;

use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::view::{Amount, Clock, IconSource, Level, Tone, Trail};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts};
use fuyu_system_base::timer::{Acted, After, Cancel, Due, Notice, Now, TimerV1};
use serde::{Deserialize, Serialize};

use crate::model::{Kind, MAX_TIMERS, Timer, clock_text, parse_duration, remember, shown};
pub use crate::page::NEW_INPUT;

const TRAIL: &str = "timer";
const EXTEND: &str = "extend";
const DISMISS: &str = "dismiss";
const SOUND: &str = "complete";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Timers {
    pub timers: Vec<Timer>,
    pub recents: Vec<u64>,
    next: u64,
    #[serde(skip)]
    problem: String,
    #[serde(skip)]
    on_bar: bool,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Type,
    Start(u64),
    Stopwatch,
    Pause(String),
    Resume(String),
    Extend(String),
    Remove(String),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Acted(Acted),
    #[serde(skip)]
    Set(Result<(), Failure>),
    #[serde(skip)]
    Settled(Result<Now, Failure>),
}

impl Plugin for Timers {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        page::page(self, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(TimerV1::acted(), (), Act::Acted);
        self.ring_the_late(cx.now_ms());
        let service = cx.service::<TimerV1>();
        cx.run(async move { service.now(Caller::default(), ()).await }, Act::Settled);
        self.refresh_bar(cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        match act {
            Act::Type => self.typed(cx),
            Act::Start(duration) => self.add(duration, cx),
            Act::Stopwatch => {
                if self.room(cx) {
                    let id = self.new_id();
                    self.timers.push(Timer::stopwatch(id, now));
                }
            }
            Act::Pause(id) => {
                if let Some(timer) = self.find(&id) {
                    timer.pause(now);
                    disarm(timer.kind, id, cx);
                }
            }
            Act::Resume(id) => self.change(&id, cx, |timer| timer.resume(now)),
            Act::Extend(id) => self.change(&id, cx, |timer| timer.extend(now)),
            Act::Remove(id) => self.remove(&id, cx),
            Act::Due(due) => {
                if let Some(timer) = self.find(&due.id)
                    && timer.kind == Kind::Countdown
                    && timer.running_since.is_some()
                {
                    timer.ring();
                }
            }
            Act::Acted(acted) if acted.action == EXTEND => self.change(&acted.id, cx, |timer| timer.extend(now)),
            Act::Acted(acted) if acted.action == DISMISS => self.remove(&acted.id, cx),
            Act::Acted(_) => {}
            Act::Set(Ok(())) => self.problem.clear(),
            Act::Set(Err(failure)) => self.problem = cx.tf("problem.unset", &[("why", &failure.message)]),
            Act::Settled(_) => {
                self.ring_the_late(now);
                self.timers.iter().for_each(|timer| arm(timer, Arm::IfGone, cx));
            }
        }
        self.refresh_bar(cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.arm_all(cx);
    }
}

impl Timers {
    fn typed(&mut self, cx: &mut Cx<Act>) {
        let written: String = cx.value().unwrap_or_default();
        let Some(duration) = parse_duration(&written) else {
            self.problem = cx.t("problem.unreadable").to_owned();
            return;
        };
        if let Some(surface) = cx.surface().cloned() {
            cx.edit(&surface, NEW_INPUT, Edit::Clear);
        }
        self.add(duration, cx);
    }

    fn room(&mut self, cx: &mut Cx<Act>) -> bool {
        let room = self.timers.len() < MAX_TIMERS;
        self.problem = if room { String::new() } else { cx.t("problem.full").to_owned() };
        room
    }

    fn new_id(&mut self) -> String {
        self.next += 1;
        format!("t{}", self.next)
    }

    fn add(&mut self, duration: u64, cx: &mut Cx<Act>) {
        if !self.room(cx) {
            return;
        }
        remember(&mut self.recents, duration);
        let timer = Timer::countdown(self.new_id(), duration, cx.now_ms());
        arm(&timer, Arm::Over, cx);
        self.timers.push(timer);
    }

    fn find(&mut self, id: &str) -> Option<&mut Timer> {
        self.timers.iter_mut().find(|timer| timer.id == id)
    }

    fn change(&mut self, id: &str, cx: &mut Cx<Act>, how: impl FnOnce(&mut Timer)) {
        if let Some(timer) = self.find(id) {
            how(timer);
            arm(timer, Arm::Over, cx);
        }
    }

    fn remove(&mut self, id: &str, cx: &mut Cx<Act>) {
        if let Some(at) = self.timers.iter().position(|timer| timer.id == id) {
            let timer = self.timers.remove(at);
            disarm(timer.kind, timer.id, cx);
        }
    }

    fn ring_the_late(&mut self, now: u64) {
        for timer in &mut self.timers {
            if timer.kind == Kind::Countdown && timer.running_since.is_some() && timer.remaining(now) == 0 {
                timer.ring();
            }
        }
    }

    fn arm_all(&self, cx: &mut Cx<Act>) {
        self.timers.iter().for_each(|timer| arm(timer, Arm::Over, cx));
    }

    fn refresh_bar(&mut self, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        let Some(timer) = shown(&self.timers, now) else {
            if std::mem::take(&mut self.on_bar) {
                cx.hide_trail(TRAIL);
            }
            return;
        };
        let name = match timer.kind {
            Kind::Countdown => cx.tf("row.countdown", &[("length", &clock_text(timer.duration_ms))]),
            Kind::Stopwatch => cx.t("row.stopwatch").to_owned(),
        };
        let mut trail = Trail { icon: Some(IconSource::Name("timer".to_owned())), name, level: Level::Active, ..Trail::default() };
        if timer.ringing {
            trail.text = cx.t("row.over").to_owned();
            trail.tone = Tone::Warn;
            trail.level = Level::Urgent;
        } else if let Some(since) = timer.running_since {
            match timer.kind {
                Kind::Countdown => {
                    let until = since + timer.duration_ms - timer.elapsed_ms;
                    trail.time = Some(Clock::Countdown(until));
                    trail.progress = Some(Amount::Span { from: since.saturating_sub(timer.elapsed_ms), until });
                }
                Kind::Stopwatch => trail.time = Some(Clock::Elapsed(since.saturating_sub(timer.elapsed_ms))),
            }
        }
        cx.trail(TRAIL, &trail);
        self.on_bar = true;
    }
}

#[derive(Clone, Copy)]
enum Arm {
    Over,
    IfGone,
}

fn arm(timer: &Timer, how: Arm, cx: &mut Cx<Act>) {
    if timer.kind != Kind::Countdown || timer.running_since.is_none() {
        return;
    }
    let now = cx.now_ms();
    let button = |id: &str, label: &str| fuyu_system_base::timer::Action { id: id.to_owned(), label: cx.t(label).to_owned() };
    let notice = Notice {
        title: cx.tf("notice.title", &[("length", &clock_text(timer.duration_ms))]),
        actions: vec![button(EXTEND, "row.more"), button(DISMISS, "row.done")],
        sound: cx.setting::<bool>("sound").then(|| SOUND.to_owned()),
        repeat: 1,
        ..Notice::default()
    };
    let request = After { id: timer.id.clone(), millis: timer.remaining(now).max(1), notice: Some(notice) };
    let service = cx.service::<TimerV1>();
    let set = async move {
        match how {
            Arm::Over => service.after(Caller::default(), request).await,
            Arm::IfGone => service.ensure(Caller::default(), request).await.map(drop),
        }
    };
    cx.run(set, Act::Set);
}

fn disarm(kind: Kind, id: String, cx: &mut Cx<Act>) {
    if kind != Kind::Countdown {
        return;
    }
    let service = cx.service::<TimerV1>();
    cx.send(async move { service.cancel(Caller::default(), Cancel { id }).await.map(|_| ()) });
}

fuyu_plugin::export!(Timers);
