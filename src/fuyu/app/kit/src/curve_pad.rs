use std::rc::Rc;

use gpui::{App, ElementId, IntoElement, KeyDownEvent, RenderOnce, SharedString, Window};

use crate::{
    Choose, Lang, Theme, Tone,
    canvas::{Canvas, Op, Phase, Spot},
    control::plain_key,
};

const SIDE: u16 = 220;
const TALL: u16 = 188;
const PAD: f32 = 14.0;
const EDGE: f32 = 8.0;
const STEPS: u16 = 48;
const SMALL_STEP: f64 = 0.01;
const LARGE_STEP: f64 = 0.05;

fn round(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

#[derive(IntoElement)]
pub struct CurvePad {
    id: ElementId,
    name: SharedString,
    points: [f64; 4],
    range: (f64, f64),
    trace: Rc<[f64]>,
    reference: Rc<[f64]>,
    send: Option<Choose<[f64; 4]>>,
}

#[derive(Clone, Copy, Default)]
struct Held {
    draft: Option<[f64; 4]>,
    handle: usize,
}

impl CurvePad {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, points: [f64; 4], range: (f64, f64)) -> Self {
        Self { id: id.into(), name: name.into(), points, range, trace: Rc::default(), reference: Rc::default(), send: None }
    }

    pub fn reference(mut self, values: impl Into<Rc<[f64]>>) -> Self {
        self.reference = values.into();
        self
    }

    pub fn trace(mut self, values: impl Into<Rc<[f64]>>) -> Self {
        self.trace = values.into();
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
        let across = f64::from((x - PAD) / Self::span()).clamp(0.0, 1.0);
        let up = f64::from((y - EDGE) / Self::rise());
        (round(across), round((self.high - up * (self.high - self.low)).clamp(self.low, self.high)))
    }

    fn nudge(self, mut points: [f64; 4], handle: usize, dx: f64, dy: f64) -> [f64; 4] {
        let x = handle * 2;
        points[x] = round((points[x] + dx).clamp(0.0, 1.0));
        points[x + 1] = round((points[x + 1] + dy).clamp(self.low, self.high));
        points
    }

    fn nearer(self, points: [f64; 4], at: Spot) -> usize {
        let away = |handle: usize| {
            let spot = self.spot(points[handle * 2], points[handle * 2 + 1]);
            (spot.0 - at.0).hypot(spot.1 - at.1)
        };
        usize::from(away(1) < away(0))
    }

    fn ops(self, [x1, y1, x2, y2]: [f64; 4], active: usize, trace: &[f64]) -> Vec<Op> {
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
        let chosen = if active == 1 { second } else { first };
        vec![
            Op::Line(start, self.spot(1.0, 0.0), 1.0, Tone::Dim),
            Op::Line(self.spot(0.0, 1.0), end, 1.0, Tone::Dim),
            Op::Line(start, first, 1.5, Tone::Dim),
            Op::Line(end, second, 1.5, Tone::Dim),
            Op::Path(line, 2.5, Tone::Accent),
            Op::Circle(start, 3.0, Tone::Plain),
            Op::Circle(end, 3.0, Tone::Plain),
            Op::Circle(chosen, 10.0, Tone::Dim),
            Op::Circle(first, 7.0, Tone::Accent),
            Op::Circle(second, 7.0, Tone::Accent),
        ]
    }
}

impl RenderOnce for CurvePad {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let lang = Theme::of(cx).lang;
        let held = window.use_keyed_state((self.id.clone(), "held"), cx, |_, _| Held::default());
        let plot = Plot { low: self.range.0, high: self.range.1 };
        let saved = self.points;
        let current = *held.read(cx);
        let trace = if current.draft.is_some() { Rc::default() } else { self.trace };
        let shown = current.draft.unwrap_or(saved);
        let send = self.send;
        let key_send = send.clone();
        let key_held = held.clone();
        let mut ops = plot.ops(shown, current.handle, &trace);
        if self.reference.len() > 1 {
            let last = (self.reference.len() - 1) as f64;
            let path = self.reference.iter().enumerate().map(|(at, value)| plot.spot(at as f64 / last, value.clamp(plot.low, plot.high))).collect();
            ops.insert(0, Op::Path(path, 1.0, Tone::Dim));
        }
        let hint = match lang {
            Lang::Zh => "方向键微调 0.01，Shift+方向键步进 0.05，空格或 1/2 切换控制点，Esc 取消拖动",
            Lang::En => "Arrows nudge 0.01, Shift+arrows 0.05, Space or 1/2 switches point, Esc cancels drag",
        };
        let value = format!("P{}: ({:.2}, {:.2}), ({:.2}, {:.2})", current.handle + 1, shown[0], shown[1], shown[2], shown[3]);
        Canvas::new(self.id, self.name, SIDE, TALL, ops)
            .hint(hint)
            .value(value)
            .on_key(move |event: &KeyDownEvent, window, cx| {
                let stroke = &event.keystroke;
                if stroke.key == "escape" && !stroke.modifiers.modified() && !event.is_held {
                    return key_held.update(cx, |held, cx| {
                        let had = held.draft.take().is_some();
                        if had {
                            cx.notify();
                        }
                        had
                    });
                }
                let Some(key) = plain_key(event) else { return false };
                let step = if stroke.modifiers.shift { LARGE_STEP } else { SMALL_STEP };
                match key {
                    "space" | "enter" if !stroke.modifiers.shift && !event.is_held => {
                        key_held.update(cx, |held, cx| {
                            held.handle = 1 - held.handle;
                            cx.notify();
                        });
                        true
                    }
                    "1" | "2" if !stroke.modifiers.shift => {
                        let next = usize::from(key == "2");
                        key_held.update(cx, |held, cx| {
                            if held.handle != next {
                                held.handle = next;
                                cx.notify();
                            }
                        });
                        true
                    }
                    "left" | "right" | "up" | "down" => {
                        let (dx, dy) = match key {
                            "left" => (-step, 0.0),
                            "right" => (step, 0.0),
                            "up" => (0.0, step),
                            _ => (0.0, -step),
                        };
                        let changed = key_held.update(cx, |held, cx| {
                            let before = held.draft.unwrap_or(saved);
                            let next = plot.nudge(before, held.handle, dx, dy);
                            if next == before {
                                return None;
                            }
                            held.draft = None;
                            cx.notify();
                            Some(next)
                        });
                        if let Some(next) = changed && let Some(send) = &key_send {
                            send(next, window, cx);
                        }
                        true
                    }
                    _ => false,
                }
            })
            .on_point(move |(phase, at), window, cx| {
                if phase == Phase::Cancel {
                    held.update(cx, |held, cx| {
                        held.draft = None;
                        cx.notify();
                    });
                    return;
                }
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
                if done && points != saved && let Some(send) = &send {
                    send(points, window, cx);
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use gpui::TestAppContext;

    use super::*;
    use crate::testing::{Seen, show};

    #[test]
    fn nudge_moves_only_selected_handle_and_clamps_to_bounds() {
        let plot = Plot { low: -0.3, high: 1.3 };
        let start = [0.22, 1.0, 0.36, 1.0];
        assert_eq!(plot.nudge(start, 0, 0.01, -0.05), [0.23, 0.95, 0.36, 1.0]);
        assert_eq!(plot.nudge(start, 1, 5.0, 5.0), [0.22, 1.0, 1.0, 1.3]);
        assert_eq!(plot.nudge(start, 0, -5.0, -5.0), [0.0, -0.3, 0.36, 1.0]);
    }

    #[gpui::test]
    fn keyboard_nudges_without_teleporting_or_emitting_empty_writes(cx: &mut TestAppContext) {
        let sent = Rc::new(RefCell::new(Vec::<[f64; 4]>::new()));
        let logged = Rc::clone(&sent);
        let value = Rc::new(RefCell::new([0.0, 0.0, 1.0, 1.0]));
        let shown = Rc::clone(&value);
        let cx = show(cx, move |_, _| {
            let logged = Rc::clone(&logged);
            let shown = Rc::clone(&shown);
            let current = *shown.borrow();
            CurvePad::new("curve", "曲线", current, (-0.3, 1.3)).on_change(move |next, _, _| {
                *shown.borrow_mut() = next;
                logged.borrow_mut().push(next);
            })
        });
        cx.need(gpui::Role::Button, "曲线");
        cx.keys("tab left");
        assert!(sent.borrow().is_empty());
        cx.keys("right shift-up");
        assert_eq!(*sent.borrow(), [[0.01, 0.0, 1.0, 1.0], [0.01, 0.05, 1.0, 1.0]]);
        sent.borrow_mut().clear();
        cx.keys("space right");
        assert!(sent.borrow().is_empty());
        cx.keys("left shift-down");
        assert_eq!(*sent.borrow(), [[0.01, 0.05, 0.99, 1.0], [0.01, 0.05, 0.99, 0.95]]);
    }
}
