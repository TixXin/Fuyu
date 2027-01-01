use std::time::Duration;

use app_kit::{Size, moving::{Course, Curve, Moving, Pose, Pulse}, stack::{Fill, Stack}, text::Text};
use gpui::{App, ParentElement, Window};

use super::{State, say, state};

fn block(cx: &App, id: u32) -> Stack {
    Stack::new(("b", id)).fill(Fill::Card).padded(Size::M).child(Text::plain("t", say(cx, "依次进场", "One after another")))
}

pub fn states(_: &mut Window, _: &mut App) -> Vec<State> {
    vec![
        state("comes in one by one", |_, cx| {
            Stack::new("s").children((0_u32..4).map(|at| {
                let wait = Duration::from_millis(u64::from(at) * 60);
                Moving::new(("m", at), block(cx, at)).enter(Some(Pose { opacity: 0.0, x: 0.0, y: 12.0 })).course(Course { wait, ..Course::default() })
            }))
        }),
        state("own curve", |_, cx| {
            let course = Course { length: Duration::from_millis(500), wait: Duration::ZERO, curve: Curve::Bezier([0.3, 1.4, 0.6, 1.0]) };
            Moving::new("m", block(cx, 0)).enter(Some(Pose { opacity: 0.0, x: -40.0, y: 0.0 })).course(course)
        }),
        state("breathing", |_, cx| Moving::new("m", block(cx, 0)).pulse(Some(Pulse { lowest: 0.35, length: Duration::from_millis(1600) }))),
    ]
}
