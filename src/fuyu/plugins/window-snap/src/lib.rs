pub mod model;
mod services;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Banner, IconSource, Tone, empty};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts, export};
use fuyu_system_base::timer::Wait;
use fuyu_system_capture::screen::Display;
use fuyu_system_desktop::windows::{Place, Window};
use serde::{Deserialize, Serialize};

use crate::model::{
    DisplayMatch, DisplayStepper, NativeDisplay, PlanProblem, RectF, SnapCommand, SnapPlan, arrange_one, build_plan,
    is_eligible_on, is_macos, is_usable_display, native_display, plan_snap, primary_unit_of,
};
use crate::services::{Screen, ScreenV1, Timer, TimerV1, Windows, WindowsV1};

pub const BANNER: &str = "notice";
pub const NOTICE_TTL_MS: u64 = 4_000;
const CHUNK_ITEMS: usize = 256;
const MAX_REASON_CHARS: usize = 160;
const REASON_SCAN_CHARS: usize = 4_096;

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Placed { plan: Box<SnapPlan>, large: bool },
    Problem { problem: PlanProblem, large: bool },
    Stale,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSnap {
    #[serde(skip)]
    seq: u64,
    #[serde(skip)]
    latest: Arc<AtomicU64>,
    #[serde(skip)]
    last_plan: Option<SnapPlan>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    #[serde(skip)]
    Resolved(u64, Result<Outcome, Failure>),
}

struct Pacer<'a> {
    timer: &'a Arc<dyn Timer>,
    latest: &'a AtomicU64,
    seq: u64,
}

impl Pacer<'_> {
    fn is_stale(&self) -> bool {
        self.latest.load(Ordering::Relaxed) != self.seq
    }

    async fn checkpoint(&self) -> bool {
        let _ = self.timer.wait(Caller::default(), Wait { millis: 0 }).await;
        !self.is_stale()
    }
}

impl WindowSnap {
    pub fn last_plan(&self) -> Option<&SnapPlan> {
        self.last_plan.as_ref()
    }

    fn show_banner(&self, body: String, tone: Tone, cx: &mut Cx<Act>) {
        let banner = Banner {
            title: cx.t("app.title").to_owned(),
            body,
            icon: Some(IconSource::Name("layout-panel-left".to_owned())),
            tone,
            ttl_ms: NOTICE_TTL_MS,
            ..Banner::default()
        };
        cx.banner(BANNER, &banner);
    }

    fn report_failure(&self, failure: &Failure, cx: &mut Cx<Act>) {
        if is_quiet_code(&failure.code) {
            return;
        }
        let (body, tone) = match failure.code.as_str() {
            "os-permission" => (cx.t("notice.needAccessibility").to_owned(), Tone::Warn),
            Failure::NOT_READY | Failure::UNSUPPORTED | Failure::NO_METHOD | Failure::PEER_GONE => {
                (cx.t("notice.serviceUnavailable").to_owned(), Tone::Warn)
            }
            "busy" => (cx.t("notice.busy").to_owned(), Tone::Warn),
            Failure::TIMEOUT => (cx.t("notice.timedOut").to_owned(), Tone::Warn),
            Failure::TOO_LARGE => (cx.t("notice.tooLarge").to_owned(), Tone::Warn),
            _ => {
                let reason = format_failure_reason(&failure.message);
                let body = if reason.is_empty() {
                    cx.t("notice.failedGeneric").to_owned()
                } else {
                    cx.tf("notice.failed", &[("why", &reason)])
                };
                (body, Tone::Danger)
            }
        };
        self.show_banner(body, tone, cx);
    }
}

fn is_quiet_code(code: &str) -> bool {
    matches!(
        code,
        "protected" | Failure::NOT_FOUND | "gone" | "rate-limited" | Failure::CANCELLED
    )
}

pub fn format_failure_reason(raw: &str) -> String {
    let mut out = String::new();
    let mut count = 0usize;
    let mut pending_space = false;
    let mut truncated = false;
    for ch in raw.chars().take(REASON_SCAN_CHARS) {
        if ch.is_whitespace() || ch.is_control() {
            if !out.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            if count >= MAX_REASON_CHARS {
                truncated = true;
                break;
            }
            out.push(' ');
            count += 1;
            pending_space = false;
        }
        if count >= MAX_REASON_CHARS {
            truncated = true;
            break;
        }
        out.push(ch);
        count += 1;
    }
    if truncated {
        out.push('…');
    }
    out
}

async fn contains_window_paced(listed: &[Window], id: u64, pacer: &Pacer<'_>) -> Option<bool> {
    for (chunk_idx, chunk) in listed.chunks(CHUNK_ITEMS).enumerate() {
        if chunk_idx > 0 && !pacer.checkpoint().await {
            return None;
        }
        if chunk.iter().any(|window| window.id == id) {
            return Some(true);
        }
    }
    Some(false)
}

async fn plan_snap_paced(
    window: &Window,
    displays: &[Display],
    system: &str,
    command: SnapCommand,
    pacer: &Pacer<'_>,
) -> Option<Result<SnapPlan, PlanProblem>> {
    if displays.len() <= CHUNK_ITEMS {
        return Some(plan_snap(Some(window), displays, system, command));
    }
    let macos = is_macos(system);
    let mut arranged = Vec::with_capacity(displays.len());
    for (index, chunk) in displays.chunks(CHUNK_ITEMS).enumerate() {
        if index > 0 && !pacer.checkpoint().await {
            return None;
        }
        for display in chunk {
            if is_usable_display(display) {
                arranged.push(native_display(display, macos));
            }
        }
    }
    if arranged.is_empty() {
        return Some(Err(PlanProblem::NoDisplay));
    }
    if command.moves_display() && arranged.len() < 2 {
        return Some(Err(PlanProblem::OneDisplay));
    }
    let primary_unit = primary_unit_of(&arranged);
    for (index, chunk) in arranged.chunks_mut(CHUNK_ITEMS).enumerate() {
        if index > 0 && !pacer.checkpoint().await {
            return None;
        }
        for display in chunk {
            arrange_one(display, primary_unit);
        }
    }
    let frame = RectF::from_bounds(window.bounds);
    let current = match find_display_paced(&arranged, &frame, pacer).await? {
        Some(index) => index,
        None => return Some(Err(PlanProblem::NoDisplay)),
    };
    let target = match command {
        SnapCommand::Layout(_) => current,
        SnapCommand::NextDisplay => step_display_paced(&arranged, current, true, pacer).await?,
        SnapCommand::PreviousDisplay => step_display_paced(&arranged, current, false, pacer).await?,
    };
    Some(Ok(build_plan(window, &arranged, current, target, command)))
}

async fn find_display_paced(
    displays: &[NativeDisplay],
    frame: &RectF,
    pacer: &Pacer<'_>,
) -> Option<Option<usize>> {
    let mut matcher = DisplayMatch::default();
    for (chunk_idx, chunk) in displays.chunks(CHUNK_ITEMS).enumerate() {
        if chunk_idx > 0 && !pacer.checkpoint().await {
            return None;
        }
        let base = chunk_idx * CHUNK_ITEMS;
        for (offset, display) in chunk.iter().enumerate() {
            matcher.observe(base + offset, display, frame);
        }
    }
    Some(matcher.finish())
}

async fn step_display_paced(
    displays: &[NativeDisplay],
    current: usize,
    forward: bool,
    pacer: &Pacer<'_>,
) -> Option<usize> {
    let mut stepper = DisplayStepper::new(current, forward);
    for chunk_idx in 0..displays.len().div_ceil(CHUNK_ITEMS) {
        if chunk_idx > 0 && !pacer.checkpoint().await {
            return None;
        }
        let base = chunk_idx * CHUNK_ITEMS;
        let end = (base + CHUNK_ITEMS).min(displays.len());
        for index in base..end {
            stepper.observe(displays, index);
        }
    }
    Some(stepper.finish())
}

async fn resolve(
    windows: Arc<dyn Windows>,
    screen: Arc<dyn Screen>,
    timer: Arc<dyn Timer>,
    system: String,
    command: SnapCommand,
    (latest, seq): (Arc<AtomicU64>, u64),
) -> Result<Outcome, Failure> {
    let pacer = Pacer { timer: &timer, latest: &latest, seq };
    let front = windows.front(Caller::default(), ()).await?;
    if pacer.is_stale() {
        return Ok(Outcome::Stale);
    }
    let Some(window) = front.filter(|window| is_eligible_on(window, &system)) else {
        return Ok(Outcome::Problem { problem: PlanProblem::NoWindow, large: false });
    };
    let mut large = false;
    if !is_macos(&system) {
        let listed = windows.list(Caller::default(), ()).await?;
        large |= listed.len() > CHUNK_ITEMS;
        if pacer.is_stale() {
            return Ok(Outcome::Stale);
        }
        let Some(ordinary) = contains_window_paced(&listed, window.id, &pacer).await else {
            return Ok(Outcome::Stale);
        };
        if !ordinary {
            return Ok(Outcome::Problem { problem: PlanProblem::NoWindow, large });
        }
    }
    let displays = screen.displays(Caller::default(), ()).await?.displays;
    large |= displays.len() > CHUNK_ITEMS;
    if pacer.is_stale() {
        return Ok(Outcome::Stale);
    }
    if displays.is_empty() {
        return Ok(Outcome::Problem { problem: PlanProblem::NoDisplay, large });
    }
    match plan_snap_paced(&window, &displays, &system, command, &pacer).await {
        None => Ok(Outcome::Stale),
        Some(Ok(_)) if pacer.is_stale() => Ok(Outcome::Stale),
        Some(Ok(plan)) => {
            let place = Place { id: plan.window_id, bounds: plan.native_frame };
            windows.place(Caller::default(), place).await?;
            Ok(Outcome::Placed { plan: Box::new(plan), large })
        }
        Some(Err(problem)) => Ok(Outcome::Problem { problem, large }),
    }
}

impl Plugin for WindowSnap {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        empty(env.t("app.title")).icon("layout-panel-left").hint(env.t("app.summary")).into()
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        let Some(parsed) = SnapCommand::parse(command) else {
            return;
        };
        self.seq += 1;
        let seq = self.seq;
        self.latest.store(seq, Ordering::Relaxed);
        let latest = Arc::clone(&self.latest);
        let windows = cx.service::<WindowsV1>();
        let screen = cx.service::<ScreenV1>();
        let timer = cx.service::<TimerV1>();
        let system = cx.system().to_owned();
        cx.run(resolve(windows, screen, timer, system, parsed, (latest, seq)), move |result| {
            Act::Resolved(seq, result)
        });
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        let Act::Resolved(seq, result) = act;
        if seq != self.seq {
            return;
        }
        match result {
            Ok(Outcome::Stale) => {}
            Ok(Outcome::Placed { plan, large }) => {
                if large {
                    cx.start_afresh(true);
                }
                self.last_plan = Some(*plan);
            }
            Ok(Outcome::Problem { problem, large }) => {
                if large {
                    cx.start_afresh(true);
                }
                self.last_plan = None;
                let key = match problem {
                    PlanProblem::NoWindow => "notice.noWindow",
                    PlanProblem::OneDisplay => "notice.oneDisplay",
                    PlanProblem::NoDisplay => "notice.noDisplay",
                };
                self.show_banner(cx.t(key).to_owned(), Tone::Plain, cx);
            }
            Err(failure) => {
                self.last_plan = None;
                self.report_failure(&failure, cx);
            }
        }
    }

    fn stop(&mut self, _cx: &mut Cx<Act>) {
        self.seq += 1;
        self.latest.store(self.seq, Ordering::Relaxed);
        self.last_plan = None;
    }
}

export!(WindowSnap);
