use fuyu_view::{CanvasOp, canvas};
use gpui::{Role, TestAppContext};
use serde_json::json;

use crate::support::{Seen, act, show};

#[gpui::test]
fn frames_are_replaced_before_resolving_images_and_points_use_plugin_units(cx: &mut TestAppContext) {
    let frame = |key: &str| canvas("轨迹", 800, 200, [CanvasOp::Image { area: (0.0, 0.0, 80.0, 20.0), asset: key.into() }]).on("point");
    let (page, told, cx) = show(cx, fuyu_view::text("图"));
    let asked = crate::widgets::pictures(cx);
    cx.update(|window, cx| page.update(cx, |page, cx| {
        for key in ["old.png", "last.png"] {
            page.set(frame(key).into(), window, cx);
        }
    }));
    cx.redraw();
    assert_eq!(*asked.borrow(), ["plug/last.png"]);
    cx.need(Role::Button, "轨迹");
    cx.keys("tab right enter");
    assert_eq!(told.take(), [act("point", json!({"phase": "click", "x": 401.0, "y": 100.0}))]);
}

#[gpui::test]
fn a_duplicate_chunk_is_not_copied_twice(cx: &mut TestAppContext) {
    use fuyu_view::{ChatAppend, ChatBlock, ChatTurn, chat};
    let turn = ChatTurn::new("a", "助手", [ChatBlock::Text("答".into())]);
    let (page, _, cx) = show(cx, chat("ask", "问答", [turn]).writing(0));
    cx.need(Role::ListItem, "助手 · 正在输入");
    for _ in 0..2 {
        let append = ChatAppend { turn: "a".into(), seq: 1, text: "案".into(), done: true };
        crate::support::set(&page, cx, chat("ask", "问答", []).append(append));
    }
    assert_eq!(cx.need(Role::ListItem, "助手").description(), Some("答案"));
    cx.press(Role::Button, "复制");
    assert_eq!(cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())).as_deref(), Some("答案"));
}

#[gpui::test]
fn a_sprite_loads_its_atlas_once_for_multiple_frames_and_qr_never_opens_a_file(cx: &mut TestAppContext) {
    use fuyu_view::{Node, SpriteFrame, column, qr, sprite};
    let (page, _, cx) = show(cx, fuyu_view::text("图"));
    let asked = crate::widgets::pictures(cx);
    let frames = [0, 1].map(|column| SpriteFrame { column, row: 0, millis: 100 });
    let sheet = sprite("灯", "assets/dots.png", (1, 1), "idle", frames).height(32);
    let tree = column([Node::from(sheet), qr("文件", "二维码").width(100).into()]);
    crate::support::set(&page, cx, tree);
    cx.wait(200);
    cx.need(Role::Button, "灯");
    cx.need(Role::Image, "二维码");
    assert_eq!(*asked.borrow(), ["plug/assets/dots.png"]);
}
