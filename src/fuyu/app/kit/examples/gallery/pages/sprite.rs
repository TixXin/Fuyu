use app_kit::sprite::{Frame, Sprite};
use gpui::{App, Window};

use super::{State, say, state};

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    super::image::serve(cx);
    let name = say(cx, "跳动的圆点", "Bouncing dot");
    let frames = [0, 1, 2, 3, 2, 1].map(|column| Frame { column, row: 0, millis: 120 });
    vec![state("loop, press to pause", move |_, _| Sprite::new("dot", name.clone(), "dots", (64, 64), "bounce", frames.to_vec()))]
}
