use app_kit::{Paint, Tone, canvas::{Canvas, Op, Tint}};
use gpui::{App, AppContext, Window};

use super::{State, say, state};

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    super::image::serve(cx);
    let name = say(cx, "日出，拖动选择位置", "Sunrise, drag to choose a point");
    let mark = cx.new(|_| (180.0, 56.0));
    vec![state("gradient, clip, path, image, pointer", move |_, cx| {
        let here = *mark.read(cx);
        let place = mark.clone();
        Canvas::new("sky", name.clone(), 360, 132, vec![
            Op::Gradient((0.0, 0.0, 360.0, 94.0), Tone::Info, Tone::Accent, true),
            Op::Clip((0.0, 0.0, 360.0, 94.0)),
            Op::Circle(here, 27.0, Tone::Warn),
            Op::Restore,
            Op::Path(vec![(0.0, 94.0), (60.0, 80.0), (113.0, 88.0), (265.0, 67.0), (360.0, 94.0)], 0.0, Tone::Dim),
            Op::Line((0.0, 95.0), (360.0, 95.0), 2.0, Tone::Plain),
            Op::Text((8.0, 104.0), format!("{:.0}, {:.0}", here.0, here.1).into(), 14.0, Tone::Plain),
            Op::Image((303.0, 100.0, 50.0, 28.0), "shot".into()),
        ]).on_point(move |(_, point), _, cx| place.update(cx, |p, cx| { *p = point; cx.notify(); }))
    }), state("own colours, one pair for light and dark", |_, cx| {
        Canvas::new("own", say(cx, "自选颜色", "Own colours"), 360, 60, vec![
            Op::Gradient((0.0, 0.0, 360.0, 60.0), Tone::Info, Tone::Info, false),
            Op::Circle((60.0, 30.0), 18.0, Tone::Plain),
            Op::Circle((120.0, 30.0), 18.0, Tone::Plain),
        ]).tints([
            Tint { ops: 0..1, from: Paint::Custom(0x6a_11cb), to: Paint::Custom(0xff_7e5f) },
            Tint { ops: 1..2, from: Paint::Picked { light: 0xff_ffff, dark: 0xff_e066, instead: Tone::Warn }, to: Paint::Custom(0xff_ffff) },
        ])
    })]
}
