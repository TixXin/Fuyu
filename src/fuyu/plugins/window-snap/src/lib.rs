pub mod model;
mod services;

use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Banner, IconSource, Tone, empty};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts, export};
use fuyu_system_base::timer::Wait;
use fuyu_system_capture::screen::Display;
use fuyu_system_desktop::windows::Window;
use serde::{Deserialize, Serialize};

use crate::model::{
    NativeDisplay, PlanProblem, RectF, SnapCommand, SnapPlan, arrange_one, build_plan, display_order_cmp, is_eligible,
    is_macos, native_display, plan_snap, primary_unit_of,
};
use crate::services::{Screen, ScreenV1, Timer, TimerV1, Windows, WindowsV1};

pub const BANNER: &str = "notice";
pub const NOTICE_TTL_MS: u64 = 4_000;
const CHUNK_DISPLAYS: usize = 256;

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Planned(Box<SnapPlan>),
    Problem(PlanProblem),
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSnap {
    #[serde(skip)]
    seq: u64,
    #[serde(skip)]
    last_plan: Option<SnapPlan>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    #[serde(skip)]
    Resolved(u64, Result<Outcome, Failure>),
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
            Failure::NOT_READY | Failure::UNSUPPORTED => (cx.t("notice.serviceUnavailable").to_owned(), Tone::Warn),
            Failure::TIMEOUT => (cx.t("notice.timedOut").to_owned(), Tone::Warn),
            Failure::TOO_LARGE => (cx.t("notice.tooLarge").to_owned(), Tone::Warn),
            _ => {
                let message = failure.message.trim();
                let body = if message.is_empty() {
                    cx.t("notice.failedGeneric").to_owned()
                } else {
                    cx.tf("notice.failed", &[("why", &message)])
                };
                (body, Tone::Danger)
            }
        };
        self.show_banner(body, tone, cx);
    }
}

fn is_quiet_code(code: &str) -> bool {
    matches!(code, "protected" | Failure::NOT_FOUND | "gone" | "rate-limited")
}

async fn yield_turn(timer: &Arc<dyn Timer>) {
    let _ = timer.wait(Caller::default(), Wait { millis: 0 }).await;
}

async fn plan_snap_paced(
    window: &Window,
    displays: &[Display],
    system: &str,
    command: SnapCommand,
    timer: &Arc<dyn Timer>,
) -> Result<SnapPlan, PlanProblem> {
    if displays.len() <= CHUNK_DISPLAYS {
        return plan_snap(Some(window), displays, system, command);
    }
    if command.moves_display() && displays.len() < 2 {
        return Err(PlanProblem::OneDisplay);
    }
    let macos = is_macos(system);
    let mut arranged = Vec::with_capacity(displays.len());
    for (index, chunk) in displays.chunks(CHUNK_DISPLAYS).enumerate() {
        if index > 0 {
            yield_turn(timer).await;
        }
        for display in chunk {
            arranged.push(native_display(display, macos));
        }
    }
    let primary_unit = primary_unit_of(&arranged);
    for (index, chunk) in arranged.chunks_mut(CHUNK_DISPLAYS).enumerate() {
        if index > 0 {
            yield_turn(timer).await;
        }
        for display in chunk {
            arrange_one(display, primary_unit);
        }
    }
    let frame = RectF::from_bounds(window.bounds);
    let current = find_display_paced(&arranged, &frame, timer).await.ok_or(PlanProblem::NoDisplay)?;
    let target = match command {
        SnapCommand::Layout(_) => current,
        SnapCommand::NextDisplay => step_display_paced(&arranged, current, true, timer).await,
        SnapCommand::PreviousDisplay => step_display_paced(&arranged, current, false, timer).await,
    };
    Ok(build_plan(window, &arranged, current, target, command))
}

async fn find_display_paced(displays: &[NativeDisplay], frame: &RectF, timer: &Arc<dyn Timer>) -> Option<usize> {
    let mut best_overlap: Option<(usize, f64)> = None;
    let mut best_distance: Option<(usize, f64)> = None;
    for (chunk_idx, chunk) in displays.chunks(CHUNK_DISPLAYS).enumerate() {
        if chunk_idx > 0 {
            yield_turn(timer).await;
        }
        let base = chunk_idx * CHUNK_DISPLAYS;
        for (offset, display) in chunk.iter().enumerate() {
            let index = base + offset;
            let area = display.bounds.overlap(frame);
            if area > 0.0 && best_overlap.is_none_or(|(_, best)| area.total_cmp(&best).is_gt()) {
                best_overlap = Some((index, area));
            }
            if best_overlap.is_none() {
                let dist = display.bounds.center_distance(frame);
                if best_distance.is_none_or(|(_, best)| dist.total_cmp(&best).is_lt()) {
                    best_distance = Some((index, dist));
                }
            }
        }
    }
    best_overlap.or(best_distance).map(|(index, _)| index)
}

async fn step_display_paced(
    displays: &[NativeDisplay],
    current: usize,
    forward: bool,
    timer: &Arc<dyn Timer>,
) -> usize {
    let anchor = &displays[current];
    let mut wrap = current;
    let mut neighbor: Option<usize> = None;
    for (chunk_idx, chunk) in displays.chunks(CHUNK_DISPLAYS).enumerate() {
        if chunk_idx > 0 {
            yield_turn(timer).await;
        }
        let base = chunk_idx * CHUNK_DISPLAYS;
        for (offset, candidate) in chunk.iter().enumerate() {
            let index = base + offset;
            if forward {
                if display_order_cmp(candidate, index, &displays[wrap], wrap).is_lt() {
                    wrap = index;
                }
                if display_order_cmp(candidate, index, anchor, current).is_gt()
                    && neighbor.is_none_or(|best| display_order_cmp(candidate, index, &displays[best], best).is_lt())
                {
                    neighbor = Some(index);
                }
            } else {
                if display_order_cmp(candidate, index, &displays[wrap], wrap).is_gt() {
                    wrap = index;
                }
                if display_order_cmp(candidate, index, anchor, current).is_lt()
                    && neighbor.is_none_or(|best| display_order_cmp(candidate, index, &displays[best], best).is_gt())
                {
                    neighbor = Some(index);
                }
            }
        }
    }
    neighbor.unwrap_or(wrap)
}

async fn resolve(
    windows: Arc<dyn Windows>,
    screen: Arc<dyn Screen>,
    timer: Arc<dyn Timer>,
    system: String,
    command: SnapCommand,
) -> Result<Outcome, Failure> {
    let front = windows.front(Caller::default(), ()).await?;
    let Some(window) = front.filter(is_eligible) else {
        return Ok(Outcome::Problem(PlanProblem::NoWindow));
    };
    let displays = screen.displays(Caller::default(), ()).await?.displays;
    if displays.is_empty() {
        return Ok(Outcome::Problem(PlanProblem::NoDisplay));
    }
    match plan_snap_paced(&window, &displays, &system, command, &timer).await {
        Ok(plan) => Ok(Outcome::Planned(Box::new(plan))),
        Err(problem) => Ok(Outcome::Problem(problem)),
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
        let windows = cx.service::<WindowsV1>();
        let screen = cx.service::<ScreenV1>();
        let timer = cx.service::<TimerV1>();
        let system = cx.system().to_owned();
        cx.run(resolve(windows, screen, timer, system, parsed), move |result| Act::Resolved(seq, result));
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        let Act::Resolved(seq, result) = act;
        if seq != self.seq {
            return;
        }
        match result {
            Ok(Outcome::Planned(plan)) => {
                self.last_plan = Some(*plan);
                self.show_banner(cx.t("notice.needMoveApi").to_owned(), Tone::Warn, cx);
            }
            Ok(Outcome::Problem(problem)) => {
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
        self.last_plan = None;
    }
}

export!(WindowSnap);
