use app_kit::{Live, slider::Slider};
use gpui::{App, AppContext, Window};

use super::{State, say, state};

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let volume = cx.new(|_| Live::number(40.0));
    vec![
        state("bound to a number", move |_, cx| {
            let bound = volume.clone();
            Slider::new("s", say(cx, "音量", "Volume"), 0.0, 100.0, 0.0).bound(volume.clone()).unit("%").reading(true).on_move(move |value, _, cx| {
                bound.update(cx, |live, cx| {
                    live.value = Some(value);
                    cx.notify();
                });
            })
        }),
        state("ends", |_, cx| {
            use gpui::ParentElement;
            app_kit::stack::Stack::new("s").child(Slider::new("a", say(cx, "最小", "Least"), 0.0, 10.0, 0.0)).child(Slider::new("b", say(cx, "最大", "Most"), 0.0, 10.0, 10.0))
        }),
        state("small steps", |_, cx| Slider::new("s", say(cx, "透明度", "Opacity"), 0.0, 1.0, 0.65).step(0.05).reading(true)),
        state("off", |_, cx| Slider::new("s", say(cx, "亮度", "Brightness"), 0.0, 100.0, 70.0).reading(true).disabled(true)),
    ]
}
