use std::rc::Rc;

use gpui::{App, ElementId, IntoElement, RenderOnce, SharedString, Window};

use crate::{
    Choose, Tone,
    canvas::{Canvas, Op, Phase, Spot},
};

const SIDE: u16 = 220;
const TALL: u16 = 188;
const PAD: f32 = 14.0;
const EDGE: f32 = 8.0;
const STEPS: u16 = 48;

#[derive(IntoElement)]
pub struct CurvePad {
    id: ElementId,
    name: SharedString,
    points: [f64; 4],
    range: (f64, f64),
    trace: Vec<f64>,
    reference: Vec<f64>,
    send: Option<Choose<[f64; 4]>>,
}

#[derive(Clone, Copy, Default)]
struct Held {
    draft: Option<[f64; 4]>,
    handle: usize,
}

impl CurvePad {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, points: [f64; 4], range: (f64, f64)) -> Self {
        Self { id: id.into(), name: name.into(), points, range, trace: Vec::new(), reference: Vec::new(), send: None }
    }

    pub fn reference(mut self, values: Vec<f64>) -> Self {
        self.reference = values;
        self
    }

    pub fn trace(mut self, values: Vec<f64>) -> Self {
        self.trace = values;
        self
    }

    pub fn on_change(mut self, send: impl Fn([f64; 4], &mut Window, &mut App) + 'static) -> Self {
        self.send = Some(Rc::new(send));
        self
    }
}

#[derive(Clone, Copy)]
struct Plot {
    low: f64,
    high: f64,
}

impl Plot {
    fn span() -> f32 {
        f32::from(SIDE) - PAD * 2.0
    }

    fn rise() -> f32 {
        f32::from(TALL) - EDGE * 2.0
    }

    fn spot(self, x: f64, y: f64) -> Spot {
        let up = (self.high - y) / (self.high - self.low);
        (PAD + x as f32 * Self::span(), EDGE + up as f32 * Self::rise())
    }

    fn value(self, (x, y): Spot) -> (f64, f64) {
        let round = |value: f64| (value * 100.0).round() / 100.0;
        let across = f64::from((x - PAD) / Self::span()).clamp(0.0, 1.0);
        let up = f64::from((y - EDGE) / Self::rise());
        (round(across), round((self.high - up * (self.high - self.low)).clamp(self.low, self.high)))
    }

    fn nearer(self, points: [f64; 4], at: Spot) -> usize {
        let away = |handle: usize| {
            let spot = self.spot(points[handle * 2], points[handle * 2 + 1]);
            (spot.0 - at.0).hypot(spot.1 - at.1)
        };
        usize::from(away(1) < away(0))
    }

    fn ops(self, [x1, y1, x2, y2]: [f64; 4], trace: &[f64]) -> Vec<Op> {
        let axis = |first: f64, second: f64, at: f64| {
            let rest = 1.0 - at;
            3.0 * rest * rest * at * first + 3.0 * rest * at * at * second + at * at * at
        };
        let mut line: Vec<Spot> = (0..=STEPS)
            .map(|step| {
                let at = f64::from(step) / f64::from(STEPS);
                self.spot(axis(x1, x2, at), axis(y1, y2, at))
            })
            .collect();
        if trace.len() > 1 {
            let last = (trace.len() - 1) as f64;
            line = trace.iter().enumerate().map(|(at, value)| self.spot(at as f64 / last, value.clamp(self.low, self.high))).collect();
        }
        let (start, end, first, second) = (self.spot(0.0, 0.0), self.spot(1.0, 1.0), self.spot(x1, y1), self.spot(x2, y2));
        vec![
            Op::Line(start, self.spot(1.0, 0.0), 1.0, Tone::Dim),
            Op::Line(self.spot(0.0, 1.0), end, 1.0, Tone::Dim),
            Op::Line(start, first, 1.5, Tone::Dim),
            Op::Line(end, second, 1.5, Tone::Dim),
            Op::Path(line, 2.5, Tone::Accent),
            Op::Circle(start, 3.0, Tone::Plain),
            Op::Circle(end, 3.0, Tone::Plain),
            Op::Circle(first, 7.0, Tone::Accent),
            Op::Circle(second, 7.0, Tone::Accent),
        ]
    }
}

impl RenderOnce for CurvePad {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let held = window.use_keyed_state((self.id.clone(), "held"), cx, |_, _| Held::default());
        let plot = Plot { low: self.range.0, high: self.range.1 };
        let saved = self.points;
        let draft = held.read(cx).draft;
        let trace = if draft.is_some() { Vec::new() } else { self.trace };
        let shown = draft.unwrap_or(saved);
        let send = self.send;
        let mut ops = plot.ops(shown, &trace);
        if self.reference.len() > 1 {
            let last = (self.reference.len() - 1) as f64;
            let path = self.reference.into_iter().enumerate().map(|(at, value)| plot.spot(at as f64 / last, value.clamp(plot.low, plot.high))).collect();
            ops.insert(0, Op::Path(path, 1.0, Tone::Dim));
        }
        Canvas::new(self.id, self.name, SIDE, TALL, ops).on_point(move |(phase, at), window, cx| {
            let done = matches!(phase, Phase::Click | Phase::End);
            let points = held.update(cx, |held, cx| {
                let mut points = held.draft.unwrap_or(saved);
                if matches!(phase, Phase::Click | Phase::Start) {
                    held.handle = plot.nearer(points, at);
                }
                let (x, y) = plot.value(at);
                points[held.handle * 2] = x;
                points[held.handle * 2 + 1] = y;
                held.draft = (!done).then_some(points);
                cx.notify();
                points
            });
            if done && let Some(send) = &send {
                send(points, window, cx);
            }
        })
    }
}
