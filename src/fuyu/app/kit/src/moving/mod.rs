use std::time::{Duration, Instant};

use gpui::{AnyElement, App, ElementId, IntoElement, ParentElement, RenderOnce, Styled, Window, div, ease_in_out, prelude::FluentBuilder};

use crate::{live::wake_in, theme::{Motion, curve, ease_out, lively, unit}};

pub const LONGEST: Duration = Duration::from_millis(600);
pub const LONGEST_WAIT: Duration = Duration::from_millis(400);
const SHORTEST_PULSE: Duration = Duration::from_millis(400);
const PULSE_STEP: Duration = Duration::from_millis(50);
const FARTHEST: f32 = 200.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub opacity: f32,
    pub x: f32,
    pub y: f32,
}

impl Pose {
    pub const REST: Self = Self { opacity: 1.0, x: 0.0, y: 0.0 };

    fn toward(self, other: Self, part: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * part;
        Self { opacity: mix(self.opacity, other.opacity), x: mix(self.x, other.x), y: mix(self.y, other.y) }
    }

    fn within(self) -> Self {
        let near = |at: f32| if at.is_finite() { at.clamp(-FARTHEST, FARTHEST) } else { 0.0 };
        Self { opacity: if self.opacity.is_finite() { self.opacity.clamp(0.0, 1.0) } else { 1.0 }, x: near(self.x), y: near(self.y) }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Curve {
    #[default]
    Out,
    InOut,
    Linear,
    Bezier([f32; 4]),
}

impl Curve {
    fn at(self, time: f32) -> f32 {
        match self {
            Self::Out => ease_out(time),
            Self::InOut => ease_in_out(time.clamp(0.0, 1.0)),
            Self::Linear => time.clamp(0.0, 1.0),
            Self::Bezier([x1, y1, x2, y2]) => {
                let height = |at: f32| if at.is_finite() { at.clamp(-1.0, 2.0) } else { 0.0 };
                curve([x1.clamp(0.0, 1.0), height(y1), x2.clamp(0.0, 1.0), height(y2)], time)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Course {
    pub length: Duration,
    pub wait: Duration,
    pub curve: Curve,
}

impl Default for Course {
    fn default() -> Self {
        Self { length: Motion::STANDARD.medium, wait: Duration::ZERO, curve: Curve::Out }
    }
}

impl Course {
    pub fn lasts(self) -> Duration {
        self.length.min(LONGEST) + self.wait.min(LONGEST_WAIT)
    }

    fn part(self, since: Duration) -> f32 {
        let gone = since.saturating_sub(self.wait.min(LONGEST_WAIT)).as_secs_f32();
        (gone / self.length.clamp(Duration::from_millis(1), LONGEST).as_secs_f32()).min(1.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulse {
    pub lowest: f32,
    pub length: Duration,
}

impl Pulse {
    fn at(self, since: Duration) -> f32 {
        let length = self.length.max(SHORTEST_PULSE).as_secs_f32();
        let lowest = if self.lowest.is_finite() { self.lowest.clamp(0.0, 1.0) } else { 1.0 };
        let high = 0.5 + 0.5 * (since.as_secs_f32() / length * std::f32::consts::TAU).cos();
        lowest + (1.0 - lowest) * high
    }
}

#[derive(IntoElement)]
pub struct Moving {
    id: ElementId,
    enter: Option<Pose>,
    leaving: Option<(Pose, Instant)>,
    course: Course,
    pulse: Option<Pulse>,
    grow: bool,
    child: AnyElement,
}

impl Moving {
    pub fn new(id: impl Into<ElementId>, child: impl IntoElement) -> Self {
        Self { id: id.into(), enter: None, leaving: None, course: Course::default(), pulse: None, grow: false, child: child.into_any_element() }
    }

    pub const fn enter(mut self, from: Option<Pose>) -> Self {
        self.enter = from;
        self
    }

    pub const fn leaving(mut self, to: Pose, since: Instant) -> Self {
        self.leaving = Some((to, since));
        self
    }

    pub const fn course(mut self, course: Course) -> Self {
        self.course = course;
        self
    }

    pub const fn pulse(mut self, pulse: Option<Pulse>) -> Self {
        self.pulse = pulse;
        self
    }

    pub const fn grow(mut self, grow: bool) -> Self {
        self.grow = grow;
        self
    }
}

impl RenderOnce for Moving {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = cx.background_executor().now();
        let born = *window.use_keyed_state((self.id.clone(), "born"), cx, |_, _| now).read(cx);
        let still = cx.reduce_motion() || !lively(cx);
        let since = self.leaving.map_or(born, |(_, since)| since);
        let part = if still { 1.0 } else { self.course.part(now.saturating_duration_since(since)) };
        let eased = if part >= 1.0 { 1.0 } else { self.course.curve.at(part) };
        let mut pose = match (self.leaving, self.enter) {
            (Some((to, _)), _) => Pose::REST.toward(to.within(), eased),
            (None, Some(from)) => from.within().toward(Pose::REST, eased),
            (None, None) => Pose::REST,
        };
        if part < 1.0 && (self.leaving.is_some() || self.enter.is_some()) {
            window.request_animation_frame();
        }
        let pulse = self.pulse.filter(|_| !still && self.leaving.is_none());
        wake_in((self.id, "pulse"), pulse.map(|_| PULSE_STEP), window, cx);
        if let Some(pulse) = pulse {
            pose.opacity *= pulse.at(now.saturating_duration_since(born));
        }
        div()
            .min_w_0()
            .when(self.grow, |made| made.flex_1())
            .when(pose.opacity < 1.0, |made| made.opacity(pose.opacity.max(0.0)))
            .when(pose.x != 0.0 || pose.y != 0.0, |made| made.relative().left(unit(pose.x)).top(unit(pose.y)))
            .child(self.child)
    }
}

#[cfg(test)]
mod tests;
