use app_kit::form::Value;
use gpui::TestAppContext;

use super::{
    source::Said,
    screen::{has, show},
};
use crate::{
    Target,
    pages::{self, LOOK, MARKET, PLUGINS, PROVIDERS, SHORTCUTS, UPDATES},
};

#[test]
fn the_old_routes_have_one_owner_each() {
    for (old, page) in [
        ("plugin-settings", PLUGINS), ("keys", SHORTCUTS), ("sideDocks", "wings"),
        ("pluginsV3", PLUGINS), ("pluginMarket", MARKET), ("theme", LOOK), ("about", UPDATES),
    ] {
        assert_eq!(pages::find(old).unwrap().id, page);
        assert!(!pages::ids().any(|id| id == old));
    }
}

#[gpui::test]
fn moved_fields_resolve_after_loading_and_write_their_original_keys(cx: &mut TestAppContext) {
    let target = Target::Field { page: "panel", plugin: None, key: "island/corner_radius".into() };
    let (told, shown, cx) = show(cx, target, 1120.0);
    assert_eq!(shown.read_with(cx, |shown, _| shown.shown_page()), "panel");
    let form = shown.read_with(cx, |shown, _| shown.form());
    assert_eq!(form.read_with(cx, |form, _| form.value("island/corner_radius")), Some(Value::Number(24.0)));
    assert!(told.take().is_empty());
    shown.update_in(cx, |shown, _, cx| {
        shown.change("island/corner_radius", Value::Number(18.0), cx);
    });
    cx.run_until_parked();
    assert!(matches!(told.take().as_slice(), [Said::Island(island)] if island.corner_radius == 18.0));
    shown.update_in(cx, |shown, window, cx| {
        shown.visit(Target::Plugin("deputy".into()), window, cx);
    });
    cx.run_until_parked();
    assert_eq!(shown.read_with(cx, |shown, _| shown.shown_page()), PROVIDERS);
}

#[gpui::test]
fn an_uninstalled_target_never_opens_an_unrelated_plugin(cx: &mut TestAppContext) {
    let (_, shown, cx) = show(cx, Target::Plugin("gone".into()), 680.0);
    assert_eq!(shown.read_with(cx, |shown, _| shown.shown_page()), MARKET);
    assert!(!has(cx, "sound"));
}

