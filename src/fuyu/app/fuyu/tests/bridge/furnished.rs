use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use app_kernel::Why;
use gpui::{Modifiers, MouseButton, TestAppContext, px};
use serde_json::{Value, json};

use crate::{
    asks::{Rig, point},
    lined::{furnishing, seen},
};

fn owner(old: &str) -> &'static str {
    app_migrate::widgets::owner(old).expect("a widget that moved over").0
}

fn widgets() -> [(&'static str, Vec<String>); 2] {
    [
        (owner("launcher"), vec![point("widget/v2", "quick", r#", sizes = ["s", "m"], settings = true"#)]),
        (owner("levels"), vec![point("widget/v2", "levels", r#", sizes = ["s"]"#)]),
    ]
}

fn saved(file: &Path) -> Option<Vec<String>> {
    let kept: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    let items = kept["layout"]["items"].as_array()?;
    Some(items.iter().filter_map(|item| Some(item["widget"].as_str()?.to_owned())).collect())
}

fn furnished(cx: &mut TestAppContext, file: &Path, old: Option<String>) -> Rig {
    let [launcher, levels] = widgets();
    let file = file.to_owned();
    let rig = Rig::with(cx, furnishing, &[(launcher.0, &launcher.1), (levels.0, &levels.1)], |bridge| bridge.keeps_board(file, move || old));
    rig.ready(cx);
    rig
}

const HOME: &str = "fuyu#home";

fn right_press(rig: &mut Rig, cx: &mut TestAppContext, label: &str) {
    for _ in 0..30 {
        rig.frame(cx);
    }
    let (x, y) = rig.window.update(|window, _| {
        let scale = f64::from(window.scale_factor());
        let tree = window.last_a11y_tree_update().expect("a tree of what is drawn");
        let bounds = tree.nodes.iter().find(|(_, node)| node.label() == Some(label)).and_then(|(_, node)| node.bounds()).expect("drawn");
        (((bounds.x0 + bounds.x1) / 2.0 / scale) as f32, (bounds.y1 / scale) as f32 - 4.0)
    });
    rig.window.simulate_mouse_down(gpui::point(px(x), px(y)), MouseButton::Right, Modifiers::default());
    rig.window.simulate_mouse_up(gpui::point(px(x), px(y)), MouseButton::Right, Modifiers::default());
    rig.window.run_until_parked();
}

#[gpui::test]
fn the_old_board_comes_over_is_drawn_and_is_kept_once_the_user_changes_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("board.json");
    let items = [("levels", "s"), ("launcher", "m"), ("battery", "m")].map(|(widget, size)| json!({ "widget": widget, "size": size }));
    let old = json!({ "version": 1, "panels": [{ "id": "fuyu", "items": items }] }).to_string();
    let mut rig = furnished(cx, &file, Some(old));
    rig.open(cx, HOME);
    let (levels, quick) = ("drawn:levels:96:0", "drawn:quick:224:0");
    rig.see(cx, "both widgets", |frame, world| frame.contains(levels) && frame.contains(quick) && seen(world, owner("launcher"), "quick", true) == 1);
    rig.press(cx, quick);
    rig.see(cx, "the widget drawn again after its press", |frame, _| frame.contains("drawn:quick:224:1") && frame.contains(levels));
    assert_eq!(saved(&file), None);
    rig.press(cx, "调整布局");
    rig.press(cx, "拿掉「levels」");
    rig.see(cx, "the widget gone and the change kept", |frame, world| {
        !frame.contains("drawn:levels") && seen(world, owner("levels"), "levels", false) == 1 && saved(&file) == Some(vec!["quick".to_owned()])
    });
    rig.fold(cx);
    rig.see(cx, "nothing seen while folded", |_, world| seen(world, owner("launcher"), "quick", false) == 1);
    rig.close(cx);
}

#[gpui::test]
fn a_kept_board_wins_over_the_old_one_and_a_plugin_that_is_off_keeps_its_place(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("board.json");
    let kept = json!({ "layout": { "items": [{ "id": "1", "plugin": owner("launcher"), "widget": "quick", "size": "s" }], "made": 1 } });
    std::fs::write(&file, kept.to_string()).expect("written");
    let asked = Arc::new(Mutex::new(Vec::new()));
    let settings = Arc::clone(&asked);
    let mut rig = furnished(cx, &file, None);
    rig.bridge.on_settings(move |plugin| settings.lock().unwrap().push(plugin.to_owned()));
    rig.open(cx, HOME);
    let frame = rig.see(cx, "the kept widget", |frame, _| frame.contains("drawn:quick:96:0"));
    assert!(!frame.contains("drawn:levels"));
    rig.press(cx, "调整布局");
    right_press(&mut rig, cx, "quick，第 1 个，共 1 个，1 乘 1");
    rig.press(cx, "组件设置");
    rig.see(cx, "the settings of its plugin asked for", |_, _| *asked.lock().unwrap() == [owner("launcher")]);
    rig.runtime.block_on(rig.world.kernel.turn_off(owner("launcher"), Why::User)).expect("turned off");
    rig.see(cx, "its place without it", |frame, _| !frame.contains("drawn:quick") && frame.contains("插件没装或关着"));
    rig.close(cx);
}

#[gpui::test]
fn a_widget_whose_plugin_is_off_is_named_by_its_title_not_its_id(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("board.json");
    let kept = json!({ "layout": { "items": [{ "id": "1", "plugin": owner("launcher"), "widget": "quick", "size": "s" }], "made": 1 } });
    std::fs::write(&file, kept.to_string()).expect("written");
    let points = vec![r#"{ kind = "widget/v2", id = "quick", title = { zh = "快捷按钮", en = "Quick buttons" }, sizes = ["s", "m"] }"#.to_owned()];
    let asked = file.clone();
    let mut rig = Rig::with(cx, furnishing, &[(owner("launcher"), &points)], |bridge| bridge.keeps_board(asked, || None));
    rig.ready(cx);
    rig.open(cx, HOME);
    rig.see(cx, "the kept widget", |frame, _| frame.contains("drawn:quick"));
    rig.runtime.block_on(rig.world.kernel.turn_off(owner("launcher"), Why::User)).expect("turned off");
    rig.see(cx, "its title where it was", |frame, _| frame.contains("快捷按钮") && !frame.contains("quick"));
    rig.close(cx);
}
