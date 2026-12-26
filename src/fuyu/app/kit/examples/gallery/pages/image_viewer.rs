use app_kit::image::Source;
use app_kit::image_viewer::{ImageViewer, Laid, ViewerSpec};
use gpui::{App, AppContext, ParentElement, Styled, Window, div, rems};

use super::{State, image::serve, say, state};

fn shown(name: &'static str, tall: f32, spec: ViewerSpec, quarters: u8, cx: &mut App) -> State {
    let viewer = cx.new(|cx| {
        let mut viewer = ImageViewer::new(spec, cx);
        if quarters > 0 {
            viewer.turn(quarters, cx);
        }
        viewer
    });
    state(name, move |_, _| div().h(rems(tall / 16.0)).child(viewer.clone()))
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    serve(cx);
    let of = |key: &'static str, name| ViewerSpec::new(Source::Key(key.into()), name);
    let name = say(cx, "桌面截图", "Screenshot");
    let laid = |text, x: f32, y: f32, width: f32, height: f32| Laid { text, x, y, width, height, ..Laid::default() };
    let words = vec![
        laid(say(cx, "设置", "Settings"), 100.0, 80.0, 400.0, 110.0),
        laid(say(cx, "把窗口贴到屏幕边上会自己收起来，鼠标碰一下再出来。这一段很长，字会变小。", "Push the window to the edge and it tucks itself away; touch it to bring it back. Long words get smaller."), 100.0, 260.0, 900.0, 240.0),
        Laid { back: Some(0x1f_3a5f), front: Some(0xff_ffff), ..laid(say(cx, "知道了", "Got it"), 1100.0, 700.0, 360.0, 120.0) },
    ];
    vec![
        shown("whole", 240.0, of("shot", name.clone()), 0, cx),
        shown("words on top", 240.0, ViewerSpec { words, tools: false, ..of("shot", name.clone()) }, 0, cx),
        shown("turned, see-through, no buttons", 200.0, ViewerSpec { opacity: 0.5, tools: false, ..of("shot", name.clone()) }, 1, cx),
        shown("gone", 100.0, of("gone", name), 0, cx),
    ]
}
