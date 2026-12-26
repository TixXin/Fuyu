use app_kit::form::Value;
use fuyu_api::{PluginRuntime, SettingKind};
use gpui::{Role, TestAppContext, px, size};
use serde_json::json;

use super::{
    entry, setting,
    source::{Said, facts},
    window::{has, nodes, press, show, show_with, wait},
};
use crate::{
    Target,
    pages::{self, GROUPS, LOOK, MARKET, PLUGINS, PROVIDERS, SHORTCUTS, UPDATES},
};

#[test]
fn seven_landings_and_the_old_routes_have_one_owner_each() {
    let homes: Vec<_> = GROUPS.iter().map(|group| group.pages[0].id).collect();
    assert_eq!(homes, ["overview", "look", "plugins", "providers", "shortcuts", "market", "general"]);
    for (old, page) in [
        ("plugin-settings", PLUGINS), ("keys", SHORTCUTS), ("sideDocks", "wings"),
        ("pluginsV3", PLUGINS), ("pluginMarket", MARKET), ("theme", LOOK), ("about", UPDATES),
    ] {
        assert_eq!(pages::find(old).unwrap().id, page);
        assert!(!pages::ids().any(|id| id == old));
    }
}

#[test]
fn old_requests_are_taken_once_and_expire_after_ten_seconds() {
    let request = r#"{"requestedAt":50,"section":"pluginsV3","plugin":"first","key":"sound"}"#;
    let mut saved = Some(request.to_owned());
    assert_eq!(Target::take_focus(&mut saved, 10_049), Some(Target::Field {
        page: PLUGINS, plugin: Some("first".into()), key: "sound".into(),
    }));
    assert!(Target::take_focus(&mut saved, 10_049).is_none());
    for now in [49, 10_050] {
        let mut saved = Some(request.to_owned());
        assert_eq!(Target::take_focus(&mut saved, now), None);
        assert!(saved.is_none());
    }
    let mut saved = Some(r#"{"requestedAt":50,"section":"updates","tab":"plugins"}"#.into());
    assert_eq!(Target::take_focus(&mut saved, 51), Some(Target::Page(PLUGINS)));
}

#[gpui::test]
fn moved_fields_resolve_after_loading_and_write_their_original_keys(cx: &mut TestAppContext) {
    let target = Target::Field { page: "panel", plugin: None, key: "island/corner_radius".into() };
    let (told, shown, cx) = show(cx, target, 1120.0);
    assert_eq!(shown.read_with(cx, |shown, _| shown.page()), LOOK);
    let form = shown.read_with(cx, |shown, _| shown.form.clone());
    assert_eq!(form.read_with(cx, |form, _| form.value("island/corner_radius")), Some(Value::Number(24.0)));
    assert!(told.take().is_empty());
    shown.update_in(cx, |shown, window, cx| {
        shown.change("island/corner_radius", &Value::Number(18.0), window, cx);
    });
    cx.run_until_parked();
    assert!(matches!(told.take().as_slice(), [Said::Island(island)] if island.corner_radius == 18.0));
    shown.update_in(cx, |shown, window, cx| {
        shown.go(Target::Plugin("deputy".into()), window, cx);
    });
    cx.run_until_parked();
    assert_eq!(shown.read_with(cx, |shown, _| shown.page()), PROVIDERS);
}

#[gpui::test]
fn an_uninstalled_target_never_opens_an_unrelated_plugin(cx: &mut TestAppContext) {
    let (_, shown, cx) = show(cx, Target::Plugin("gone".into()), 680.0);
    assert_eq!(shown.read_with(cx, |shown, _| shown.page()), MARKET);
    assert!(!has(cx, "sound"));
}

#[gpui::test]
fn compact_navigation_and_search_share_the_same_pages(cx: &mut TestAppContext) {
    let (_, shown, cx) = show(cx, Target::Overview, 480.0);
    cx.simulate_resize(size(px(480.0), px(400.0)));
    press(cx, Role::Button, "Island and appearance");
    press(cx, Role::MenuItemRadio, "Closed island");
    assert_eq!(shown.read_with(cx, |shown, _| shown.page()), "bar");
    assert_eq!(nodes(cx).iter().filter(|node| node.label() == Some("Search settings")
        && node.role() == Role::TextInput).count(), 1);
    cx.simulate_keystrokes("secondary-k");
    cx.simulate_input("kjj");
    wait(cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(shown.read_with(cx, |shown, _| shown.page()), SHORTCUTS);
    press(cx, Role::Button, "Back to results");
    assert!(shown.read_with(cx, |shown, _| shown.query == "kjj"));
}

#[gpui::test]
fn direct_search_switches_use_the_original_plugin_and_do_not_index_values(cx: &mut TestAppContext) {
    let mut facts = facts();
    facts.cards[0].runtime = PluginRuntime::Node;
    let mut plugin = entry("first", vec![
        setting("sound", SettingKind::Toggle, json!(true)),
        setting("folder", SettingKind::Folder, json!("")),
    ]);
    plugin.values.insert("folder".into(), json!("private-folder-value"));
    facts.entries = vec![plugin];
    let (told, shown, cx) = show_with(cx, facts, Target::Overview, 980.0);
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("private-folder-value");
    wait(cx);
    assert!(shown.read_with(cx, |shown, _| shown.hits.is_empty()));
    press(cx, Role::Button, "Clear search");
    cx.simulate_input("node first sound");
    wait(cx);
    press(cx, Role::Switch, "sound");
    assert_eq!(told.take(), [Said::Set("first".into(), "sound".into(), Some(json!(false)))]);
    assert!(shown.read_with(cx, |shown, _| shown.query == "node first sound"));
    press(cx, Role::Button, "Clear search");
    cx.simulate_input("Ctrl+Shift+W");
    wait(cx);
    assert!(shown.read_with(cx, |shown, _| shown.hits.iter().any(|hit| hit.page == SHORTCUTS)));
}
