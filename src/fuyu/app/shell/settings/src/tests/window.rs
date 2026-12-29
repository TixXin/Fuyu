use std::{collections::BTreeMap, sync::Arc};

use app_kernel::{Preferences, Status};
use app_kit::{Lang, Spec, Theme, form::Value, install};
use fuyu_api::Manifest;
use app_shell_core::settings::Shade;
use gpui::{Entity, Role, TestAppContext, VisualTestContext, accesskit, px, size};
use serde_json::json;

use super::{
    lock, sample,
    screen::{changes, has, nodes, press, show, show_with, wait},
    source::{Said, card, facts}};
use crate::{
    Act, Desk, Entry, Facts, FreshSettings, OpenFresh, Source, Target, Word,
    pages::PLUGINS};

fn page(shown: &Entity<FreshSettings>, cx: &VisualTestContext) -> String {
    shown.read_with(cx, |shown, _| shown.shown_page())
}

#[gpui::test]
fn a_page_nobody_knows_is_the_overview(cx: &mut TestAppContext) {
    let (_, shown, cx) = show(cx, Target::Page("nowhere"), 980.0);
    assert_eq!(page(&shown, cx), "look");
}

#[gpui::test]
fn a_switch_takes_effect_at_once_and_is_listed_as_changed(cx: &mut TestAppContext) {
    let (told, _, cx) = show(cx, Target::Field { page: "keys", plugin: None, key: "island/arrows".into() }, 980.0);
    press(cx, Role::Switch, "Page arrows beside the panel");
    let said = told.take();
    assert!(matches!(said.as_slice(), [Said::Island(now)] if !now.arrows));
    changes(cx);
        assert!(has(cx, "Page arrows beside the panel"));
    press(cx, Role::Switch, "Page arrows beside the panel");
    assert!(lock(&told.island).arrows);
    assert!(has(cx, "Everything is at its default"));
}

#[gpui::test]
fn it_says_where_the_file_from_before_is_kept(cx: &mut TestAppContext) {
    let (told, _, cx) = show(cx, Target::Field { page: "keys", plugin: None, key: "island/arrows".into() }, 980.0);
    *lock(&told.aside) = Some("before-7.json".into());
    press(cx, Role::Switch, "Page arrows beside the panel");
    let said = Word::SetAside.text(Lang::En);
    assert!(has(cx, &format!("{said}. before-7.json")));
}

#[gpui::test]
fn what_could_not_be_saved_is_said_and_shown_as_it_was(cx: &mut TestAppContext) {
    let (told, _, cx) = show(cx, Target::Field { page: "keys", plugin: None, key: "island/arrows".into() }, 980.0);
    *lock(&told.refuses) = true;
    press(cx, Role::Switch, "Page arrows beside the panel");
    assert!(has(cx, "Not saved. The disk is full"));
    let all = nodes(cx);
    let switch = all
        .iter()
        .find(|node| {
            node.label() == Some("Page arrows beside the panel") && node.toggled().is_some()
        })
        .expect("the switch");
    assert_eq!(switch.toggled(), Some(accesskit::Toggled::True));
}

fn both() -> Facts {
    Facts {
        entries: sample(),
        ..facts()
    }
}

#[gpui::test]
fn only_the_plugin_picked_by_name_shows_its_settings(cx: &mut TestAppContext) {
    let mut facts = both();
    facts.cards = ["first", "second"].map(|name| card(name, Status::Idle)).to_vec();
    let (_, shown, cx) = show_with(cx, facts, Target::Page(PLUGINS), 980.0);
    press(cx, Role::Button, "Its settings · first");
    assert!(has(cx, "sound") && !has(cx, "count"));
    cx.update(|window, cx| shown.update(cx, |shown, cx| shown.visit(Target::Page(PLUGINS), window, cx)));
    cx.run_until_parked();
    press(cx, Role::Button, "Its settings · second");
    assert!(has(cx, "count") && !has(cx, "sound"));
}

#[gpui::test]
fn a_narrow_window_returns_to_the_same_plugin_list(cx: &mut TestAppContext) {
    for width in [480.0, 760.0] {
        let mut facts = both();
        facts.cards = ["first", "second"].map(|name| card(name, Status::Idle)).to_vec();
        let (_, shown, cx) = show_with(cx, facts, Target::Page(PLUGINS), width);
        press(cx, Role::Button, "Its settings · second");
        assert!(has(cx, "count") && !has(cx, "sound"));
        press(cx, Role::Button, if cfg!(target_os = "macos") { "Back ⌘[" } else { "Back Alt+Left" });
        assert_eq!(page(&shown, cx), "plugin-list");
        assert!(has(cx, "Enabled · first") && has(cx, "Enabled · second"));
    }
}

#[gpui::test]
fn a_setting_found_by_searching_opens_its_plugin(cx: &mut TestAppContext) {
    let (_, shown, cx) = show_with(cx, both(), Target::Overview, 980.0);
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("second count");
    wait(cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(page(&shown, cx), "plugin:second");
    assert!(has(cx, "count") && !has(cx, "sound"));
}

#[gpui::test]
fn asked_for_a_plugin_with_nothing_to_set_it_opens_that_plugin(cx: &mut TestAppContext) {
    let mut facts = facts();
    facts.cards.push(card("bare", Status::Idle));
    let (_, shown, cx) = show_with(cx, facts, Target::Plugin("bare".into()), 980.0);
    assert_eq!(page(&shown, cx), "plugin:bare");
    assert!(has(cx, "It has not touched anything outside itself"));
}

#[gpui::test]
fn with_nothing_to_set_the_plugin_page_says_so(cx: &mut TestAppContext) {
    let facts = Facts { entries: Vec::new(), cards: Vec::new(), ..facts() };
    let (_, _, cx) = show_with(cx, facts, Target::Page(PLUGINS), 980.0);
    assert!(has(cx, "No plugins installed"));
    press(cx, Role::Button, "Browse plugins");
    assert!(has(cx, "The market has not been read yet"));
}

#[gpui::test]
fn a_drawn_block_of_a_plugin_that_is_off_starts_it(cx: &mut TestAppContext) {
    let manifest: Manifest = serde_json::from_value(json!({
        "id": "second", "version": "1.0.0", "license": "MIT", "icon": "puzzle",
        "title": { "zh": "中second", "en": "second" }, "summary": { "zh": "简介", "en": "About it" },
        "points": [{ "kind": "settings.page/v2", "id": "sample", "title": { "zh": "样子", "en": "Sample" } }],
    })).unwrap();
    let mut facts = facts();
    facts.entries.push(Entry::from_manifest(&manifest, Ok(BTreeMap::new()), false));
    let (told, _, cx) = show_with(cx, facts, Target::Plugin("second".into()), 980.0);
    press(cx, Role::Button, "Start and retry");
    assert_eq!(told.take(), [Said::Act("second".into(), Act::TurnOn)]);
}

#[gpui::test]
fn plugins_are_turned_on_and_off(cx: &mut TestAppContext) {
    let (told, _, cx) = show(cx, Target::Page(PLUGINS), 980.0);
    press(cx, Role::Switch, "Enabled · first");
    press(cx, Role::Switch, "Enabled · second");
    let said = [
        Said::Act("first".into(), Act::TurnOff),
        Said::Act("second".into(), Act::TurnOn),
    ];
    assert_eq!(told.take(), said);
}

#[gpui::test]
fn uninstalling_asks_first_and_says_what_goes(cx: &mut TestAppContext) {
    let (told, _, cx) = show(cx, Target::Page(PLUGINS), 480.0);
    press(cx, Role::Button, "first · Rust plugin · About it · Running");
    cx.simulate_resize(size(px(480.0), px(3000.0)));
    cx.run_until_parked();
    assert!(has(cx, "It has not touched anything outside itself"));
    press(cx, Role::Button, "Uninstall and delete its data");
    assert!(told.take().is_empty());
    wait(cx);
    let ask = "Press again; its data and saved passwords cannot be recovered";
    let wide = cx.update(|window, _| f64::from(window.scale_factor())) * 480.0;
    let asking = nodes(cx)
        .into_iter()
        .find(|node| node.label() == Some(ask))
        .expect("the second press is asked for");
    let right = asking.bounds().map_or(f64::MAX, |bounds| bounds.x1);
    assert!(right <= wide + 1.0, "the question ends at {right}");
    press(cx, Role::Button, ask);
    let act = Act::Uninstall { keep_data: false };
    assert_eq!(told.take(), [Said::Act("first".into(), act)]);
}

#[gpui::test]
fn searching_finds_either_language_and_enter_goes_there(cx: &mut TestAppContext) {
    let (_, shown, cx) = show(cx, Target::Overview, 980.0);
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("翻页箭头");
    wait(cx);
    assert!(has(cx, "Page arrows beside the panel"));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(page(&shown, cx), "gestures");
    assert!(has(cx, "Page arrows beside the panel"));
}

#[gpui::test]
fn the_arrow_walks_through_what_was_found_and_enter_goes_there(cx: &mut TestAppContext) {
    let (_, shown, cx) = show(cx, Target::Overview, 980.0);
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("page arrows");
    cx.simulate_keystrokes("backspace");
    wait(cx);
    cx.simulate_keystrokes("down down enter");
    cx.run_until_parked();
    assert_eq!(page(&shown, cx), "gestures");
}

#[gpui::test]
fn escape_leaves_the_search_and_keeps_the_window(cx: &mut TestAppContext) {
    let (_, shown, cx) = show(cx, Target::Overview, 980.0);
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("tuck");
    wait(cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(shown.read_with(cx, |shown, _| shown.query().is_empty()));
    cx.simulate_keystrokes("escape escape");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
}

#[gpui::test]
fn a_look_is_kept_apart_from_the_island(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let desk = Arc::new(Desk::new(Preferences::open(folder.path().join("settings.json")).0));
    let island = desk.island().0;
    let opened = OpenFresh {
        source: desk.clone(),
        kept: Preferences::open(folder.path().join("window.json")).0,
        island: None,
    };
    let (shown, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(opened, window, cx));
    cx.run_until_parked();
    cx.update(|window, cx| shown.update(cx, |shown, cx| shown.visit(Target::Field { page: "look", plugin: None, key: "look/shade".into() }, window, cx)));
    cx.run_until_parked();
    cx.update(|_, cx| shown.update(cx, |shown, cx| shown.change("look/shade", Value::Text("light".into()), cx)));
    cx.run_until_parked();
    assert_eq!(desk.look().0.shade, Shade::Light);
    assert_eq!(desk.island().0, island);
    let found = cx.update(|_, cx| shown.update(cx, |shown, _| shown.listed()));
    assert!(found.iter().any(|row| row.ends_with("look/shade")), "{found:?}");
}

#[gpui::test]
fn a_plugin_found_by_searching_opens_that_plugin(cx: &mut TestAppContext) {
    let mut facts = facts();
    let ids = ["one", "two", "sought"];
    facts.entries.clear();
    facts.cards = ids.map(|name| card(name, Status::Idle)).to_vec();
    let (_, shown, cx) = show_with(cx, facts, Target::Overview, 980.0);
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("sought");
    wait(cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(page(&shown, cx), "plugin:sought");
}
