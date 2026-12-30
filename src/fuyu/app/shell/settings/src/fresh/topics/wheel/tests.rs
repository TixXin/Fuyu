use std::sync::Arc;

use app_kernel::Preferences;
use app_kit::{Spec, Theme, form::Value};
use gpui::{Role, TestAppContext};
use serde_json::json;

use crate::{
    Desk, FreshSettings, OpenFresh, Source,
    fresh::pages,
    tests::screen::{has_starting, press_starting},
};

#[gpui::test]
fn a_wheel_save_that_fails_after_the_window_closed_is_shown_in_the_next_one(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let source = Arc::new(Desk::new(kept.clone()));
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let opened = OpenFresh { source: source.clone(), kept: kept.clone(), island: None };
    let (view, first) = cx.add_window_view(move |window, cx| FreshSettings::new(opened, window, cx));
    first.run_until_parked();
    view.update_in(first, |view, window, cx| view.go(pages::GESTURES.into(), window, cx));
    first.run_until_parked();
    kept.set("island", &json!({"wheel_switch": "bad"})).unwrap();
    view.update_in(first, |view, window, cx| {
        view.choose_wheel(&"island/wheel_switch".into(), &Value::Flag(true), window, cx);
        window.remove_window();
    });
    drop(view);
    first.run_until_parked();
    assert_eq!(source.save_issues().unwrap().view().entries.len(), 1);

    let opened = OpenFresh { source: source.clone(), kept, island: None };
    let (_next, next) = cx.add_window_view(move |window, cx| FreshSettings::new(opened, window, cx));
    next.simulate_accessibility_activation();
    next.run_until_parked();
    press_starting(next, Role::Button, "查看未保存的更改");
    assert!(has_starting(next, "在页头滚动翻页"));
    press_starting(next, Role::Button, "已阅");
    assert!(source.save_issues().unwrap().view().entries.is_empty());
}
