use std::sync::Arc;

use app_kernel::Preferences;
use app_kit::{Spec, Theme, form::Value};
use gpui::TestAppContext;
use serde_json::{Value as Json, json};

use crate::{Desk, FreshSettings, OpenFresh, fresh::pages};

#[gpui::test]
fn a_bad_wheel_value_leaves_the_gestures_editable(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    kept.set("island", &json!({"wheel_modifier": "bad", "gestures": {"wheel_up": "volume-up"}})).unwrap();
    let source = Arc::new(Desk::new(kept.clone()));
    let opened = OpenFresh { source, kept: kept.clone(), island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(opened, window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.go(pages::GESTURES.into(), window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        let target = Value::Text("volume-down".into());
        view.restore_gesture("island/gestures.wheel_up".into(), &target, window, cx);
    });
    cx.run_until_parked();
    let island = kept.get::<Json>("island").unwrap().unwrap();
    assert_eq!(island["gestures"]["wheel_up"], "volume-down");
    assert_eq!(island["wheel_modifier"], "bad");
}
