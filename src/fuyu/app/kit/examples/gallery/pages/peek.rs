use std::{rc::Rc, time::Duration};

use app_kit::{
    image::{Decoded, Frame},
    peek::{LoadShot, Peek, Shot},
    text::Text,
};
use gpui::{App, ParentElement, Styled, Task, Window, div};

use super::{State, say, state};

fn drawn(shade: u8) -> Decoded {
    let (width, height) = (320, 200);
    let bgra = (0..width * height).flat_map(|at| [shade, (at % width / 2) as u8, (at / width) as u8, 255]).collect();
    Decoded { width, height, frames: vec![Frame { width, height, bgra, delay: Duration::ZERO }] }
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let words = say(cx, "鼠标停在这一行上看预览图", "Rest the mouse on this line to see the pictures");
    let name = say(cx, "预览图", "Preview pictures");
    vec![state("resting on it", move |_, _| {
        let shots = (0..3).map(|at| Shot { key: format!("shot {at}").into(), name: format!("{name} {}", at + 1).into(), width: 320, height: 200 }).collect();
        let load: LoadShot = Rc::new(|at, _, _| Task::ready(Some(drawn(60 + 80 * at as u8))));
        Peek::new("peek", name.clone(), shots, load, div().w_full().child(Text::plain("line", words.clone())))
    })]
}
