use app_render::{banner, trail};
use fuyu_view::{Amount, Banner, IconSource, Trail, button, check, slider};
use gpui::{Role, TestAppContext};
use serde_json::json;

use crate::support::{Seen, show};

#[gpui::test]
fn a_banner_shows_its_words_and_answers_its_buttons(cx: &mut TestAppContext) {
    let given = Banner {
        title: "要你批准".into(),
        body: "运行 pnpm test".into(),
        icon: Some(IconSource::Name("bell".into())),
        buttons: vec![button("允许").on("allow")],
        content: Some(Box::new(slider("音量", 0.0, 10.0, 5.0).on("volume").into())),
        on: fuyu_view::Action::of(&"open"),
        ..Banner::default()
    };
    let tree = banner(&given);
    assert_eq!(check(&tree), Ok(()));
    let (_, told, cx) = show(cx, tree);
    cx.need(Role::Label, "运行 pnpm test");
    cx.press(Role::Button, "允许");
    assert_eq!(told.take(), [json!({ "action": "\"allow\"" })]);
    cx.press(Role::Label, "运行 pnpm test");
    assert_eq!(told.take(), [json!({ "action": "\"open\"" })]);
    cx.press(Role::Slider, "音量");
    cx.wait(1000);
    let slid = told.take();
    assert!(slid.iter().all(|event| event["action"] == "\"volume\""), "{slid:?}");
}

#[gpui::test]
fn a_trail_shows_its_parts_and_can_be_pressed(cx: &mut TestAppContext) {
    let given = Trail {
        icon: Some(IconSource::Name("timer".into())),
        text: "专注".into(),
        progress: Some(Amount::Value(0.5)),
        name: "番茄钟".into(),
        on: fuyu_view::Action::of(&"timer"),
        ..Trail::default()
    };
    let tree = trail(&given);
    assert_eq!(check(&tree), Ok(()));
    let (_, told, cx) = show(cx, tree);
    cx.need(Role::Label, "专注");
    assert_eq!(cx.need(Role::ProgressIndicator, "番茄钟").numeric_value(), Some(50.0));
    cx.press(Role::Button, "番茄钟");
    assert_eq!(told.take(), [json!({ "action": "\"timer\"" })]);
}
