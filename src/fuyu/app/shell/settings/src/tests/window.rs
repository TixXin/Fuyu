use std::sync::Arc;

use app_kernel::Status;
use app_kit::{Lang, Spec, Theme, form::Value, install};
use app_shell_core::settings::Shade;
use fuyu_api::SettingKind;
use gpui::{
    Entity, Modifiers, Role, TestAppContext, VisualTestContext, accesskit, point, px, size,
};
use serde_json::json;

use super::{
    entry, hanging, lock, sample, setting,
    source::{Said, Told, card, facts},
};
use crate::{
    Act, Facts, OpenSettings, SettingsWindow, Target, Word, open,
    pages::{CHANGED, OVERVIEW, PLUGIN_SETTINGS, PLUGINS, SHORTCUTS},
};

pub fn show(
    cx: &mut TestAppContext,
    target: Target,
    width: f32,
) -> (Arc<Told>, Entity<SettingsWindow>, &mut VisualTestContext) {
    show_with(cx, facts(), target, width)
}

pub fn show_with(
    cx: &mut TestAppContext,
    facts: Facts,
    target: Target,
    width: f32,
) -> (Arc<Told>, Entity<SettingsWindow>, &mut VisualTestContext) {
    let told = Arc::new(Told::default());
    *lock(&told.facts) = facts;
    let spec = Spec {
        lang: Lang::En,
        ..Spec::default()
    };
    cx.update(|cx| install(Theme::new(&spec), cx));
    let given = Arc::clone(&told);
    let (shown, cx) =
        cx.add_window_view(|window, cx| SettingsWindow::new(given, target, window, cx));
    cx.simulate_resize(size(px(width), px(900.0)));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    (told, shown, cx)
}

pub fn nodes(cx: &mut VisualTestContext) -> Vec<accesskit::Node> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| {
        window
            .last_a11y_tree_update()
            .map(|tree| tree.nodes.iter().map(|(_, node)| node.clone()).collect())
            .unwrap_or_default()
    })
}

pub fn has(cx: &mut VisualTestContext, name: &str) -> bool {
    nodes(cx).iter().any(|node| node.label() == Some(name))
}

pub fn press(cx: &mut VisualTestContext, role: Role, name: &str) {
    let all = nodes(cx);
    let node = all
        .iter()
        .find(|node| node.role() == role && node.label() == Some(name))
        .unwrap_or_else(|| {
            let known: Vec<_> = all.iter().filter_map(|node| node.label()).collect();
            panic!("no {role:?} named {name} among {known:?}")
        });
    let bounds = node.bounds().expect("it is somewhere");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let centre = point(
        px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32),
        px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32),
    );
    cx.simulate_click(centre, Modifiers::default());
    cx.run_until_parked();
}

pub fn wait(cx: &mut VisualTestContext) {
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
}

fn page(shown: &Entity<SettingsWindow>, cx: &VisualTestContext) -> &'static str {
    shown.read_with(cx, |shown, _| shown.page())
}

#[gpui::test]
fn it_starts_on_the_overview_and_a_name_turns_the_page(cx: &mut TestAppContext) {
    let (_, shown, cx) = show(cx, Target::Overview, 980.0);
    assert_eq!(page(&shown, cx), OVERVIEW);
    assert!(has(cx, "Plugins on 1"));
    assert!(!has(cx, "Opening and closing"));
    press(cx, Role::Tab, "Island and appearance");
    assert_eq!(page(&shown, cx), "look");
    press(cx, Role::Tab, "Opening and closing");
    assert_eq!(page(&shown, cx), "opening");
    assert!(has(cx, "Open the island by"));
}

#[gpui::test]
fn a_page_nobody_knows_is_the_overview(cx: &mut TestAppContext) {
    let (_, shown, cx) = show(cx, Target::Page("nowhere"), 980.0);
    assert_eq!(page(&shown, cx), OVERVIEW);
}

#[gpui::test]
fn a_switch_takes_effect_at_once_and_is_listed_as_changed(cx: &mut TestAppContext) {
    let (told, shown, cx) = show(cx, Target::Page("keys"), 980.0);
    press(cx, Role::Switch, "Page arrows beside the panel");
    let said = told.take();
    assert!(matches!(said.as_slice(), [Said::Island(now)] if !now.arrows));
    press(cx, Role::Tab, "Home");
    press(cx, Role::Tab, "Changed by me");
    assert_eq!(page(&shown, cx), CHANGED);
    assert!(has(cx, "Page arrows beside the panel"));
    press(cx, Role::Switch, "Page arrows beside the panel");
    assert!(lock(&told.island).arrows);
    assert!(has(cx, "Everything is at its default"));
}

#[gpui::test]
fn it_says_where_the_file_from_before_is_kept(cx: &mut TestAppContext) {
    let (told, _, cx) = show(cx, Target::Page("keys"), 980.0);
    *lock(&told.aside) = Some("before-7.json".into());
    press(cx, Role::Switch, "Page arrows beside the panel");
    let said = Word::SetAside.text(Lang::En);
    assert!(has(cx, &format!("{said}: before-7.json")));
}

#[gpui::test]
fn what_could_not_be_saved_is_said_and_shown_as_it_was(cx: &mut TestAppContext) {
    let (told, _, cx) = show(cx, Target::Page("keys"), 980.0);
    *lock(&told.refuses) = true;
    press(cx, Role::Switch, "Page arrows beside the panel");
    assert!(has(cx, "Not saved: disk full"));
    let all = nodes(cx);
    let switch = all
        .iter()
        .find(|node| {
            node.label() == Some("Page arrows beside the panel") && node.toggled().is_some()
        })
        .expect("the switch");
    assert_eq!(switch.toggled(), Some(accesskit::Toggled::True));
}

#[gpui::test]
fn a_plugin_setting_is_stored_with_its_plugin(cx: &mut TestAppContext) {
    let (told, shown, cx) = show(cx, Target::Plugin("first".into()), 980.0);
    assert_eq!(page(&shown, cx), PLUGINS);
    press(cx, Role::Switch, "sound");
    let stored = Said::Set("first".into(), "sound".into(), Some(json!(false)));
    assert_eq!(told.take(), [stored]);
    wait(cx);
    press(cx, Role::Switch, "sound");
    assert_eq!(
        told.take(),
        [Said::Set("first".into(), "sound".into(), None)]
    );
}

fn both() -> Facts {
    Facts {
        entries: sample(),
        ..facts()
    }
}

fn names(cx: &mut VisualTestContext) -> Vec<String> {
    let all = nodes(cx);
    let rows = all.iter().filter(|node| node.role() == Role::ListItem);
    rows.filter_map(|node| node.label().map(str::to_owned))
        .collect()
}

#[gpui::test]
fn only_the_plugin_picked_by_name_shows_its_settings(cx: &mut TestAppContext) {
    let mut facts = both();
    facts.entries.push(entry("bare", Vec::new()));
    let (_, _, cx) = show_with(cx, facts, Target::Page(PLUGIN_SETTINGS), 980.0);
    assert_eq!(names(cx), ["first", "second"]);
    assert!(has(cx, "sound") && !has(cx, "count"));
    press(cx, Role::ListItem, "second");
    assert!(has(cx, "count") && !has(cx, "sound"));
    press(cx, Role::ListItem, "first");
    assert!(has(cx, "sound") && !has(cx, "count"));
    press(cx, Role::Tab, "Shortcuts");
    press(cx, Role::Tab, "Installed plugins");
    assert!(has(cx, "sound") && !has(cx, "count"));
}

#[gpui::test]
fn a_narrow_window_returns_to_the_same_plugin_list(cx: &mut TestAppContext) {
    for width in [480.0, 760.0] {
        let (_, _, cx) = show_with(cx, both(), Target::Plugin("second".into()), width);
        assert_eq!(names(cx), [""; 0]);
        assert!(has(cx, "count") && !has(cx, "sound"));
        press(cx, Role::Button, "Back to plugins");
        assert_eq!(names(cx), ["first", "second"]);
        press(cx, Role::ListItem, "first");
        assert!(has(cx, "sound") && !has(cx, "count"));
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
    assert_eq!(page(&shown, cx), PLUGINS);
    assert!(has(cx, "count") && !has(cx, "sound"));
}

#[gpui::test]
fn asked_for_a_plugin_with_nothing_to_set_it_opens_that_plugin(cx: &mut TestAppContext) {
    let mut facts = facts();
    facts.cards.push(card("bare", Status::Idle));
    let (_, shown, cx) = show_with(cx, facts, Target::Plugin("bare".into()), 980.0);
    assert_eq!(page(&shown, cx), PLUGINS);
    assert!(has(cx, "It has not touched anything outside itself"));
}

#[gpui::test]
fn with_nothing_to_set_the_plugin_page_says_so(cx: &mut TestAppContext) {
    let (_, _, cx) = show_with(cx, Facts::default(), Target::Page(PLUGIN_SETTINGS), 980.0);
    assert!(has(cx, "No plugins installed"));
    press(cx, Role::Button, "Browse plugins");
    assert!(has(cx, "The market has not been read yet"));
}

#[gpui::test]
fn plugins_are_turned_on_and_off(cx: &mut TestAppContext) {
    let (told, _, cx) = show(cx, Target::Page(PLUGINS), 980.0);
    press(cx, Role::Switch, "first: On");
    press(cx, Role::Switch, "second: On");
    let said = [
        Said::Act("first".into(), Act::TurnOff),
        Said::Act("second".into(), Act::TurnOn),
    ];
    assert_eq!(told.take(), said);
}

#[gpui::test]
fn uninstalling_asks_first_and_says_what_goes(cx: &mut TestAppContext) {
    let (told, _, cx) = show(cx, Target::Page(PLUGINS), 480.0);
    press(cx, Role::ListItem, "first");
    press(cx, Role::Button, "first: Details");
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
fn a_plugin_that_failed_is_named_on_the_overview(cx: &mut TestAppContext) {
    let (told, shown, cx) = show(cx, Target::Overview, 980.0);
    let broken = Status::Broken { why: "bad".into() };
    lock(&told.facts).cards = vec![card("first", broken)];
    cx.update(|window, cx| shown.update(cx, |shown, cx| shown.reload(window, cx)));
    cx.run_until_parked();
    assert!(has(cx, "Plugins in trouble 1"));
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
    assert_eq!(page(&shown, cx), SHORTCUTS);
    assert!(has(cx, "Page arrows beside the panel"));
}

#[gpui::test]
fn the_arrow_walks_through_what_was_found_and_enter_goes_there(cx: &mut TestAppContext) {
    let (_, shown, cx) = show(cx, Target::Overview, 980.0);
    cx.simulate_keystrokes("secondary-k");
    cx.simulate_input("page arrows");
    cx.simulate_keystrokes("backspace down enter");
    cx.run_until_parked();
    assert_eq!(page(&shown, cx), SHORTCUTS);
    assert!(shown.read_with(cx, |shown, _| shown.query.is_empty()));
}

#[gpui::test]
async fn the_place_is_kept_when_the_window_closes_and_when_the_program_ends(
    cx: &mut TestAppContext,
) {
    for ends in [false, true] {
        let told = Arc::new(Told::default());
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let source = Arc::clone(&told);
        let opening = cx.update(|cx| {
            let target = Target::Overview;
            open(OpenSettings { source, target }, cx)
        });
        let window = opening.await.expect("it is a window");
        cx.simulate_window_resize(window.into(), size(px(1_000.0), px(800.0)));
        cx.run_until_parked();
        assert!(lock(&told.place).is_none());
        if ends {
            cx.update(|cx| cx.shutdown());
        } else {
            window
                .update(cx, |_, window, _| window.remove_window())
                .expect("it is open");
        }
        cx.run_until_parked();
        assert_eq!(
            lock(&told.place).map(|place| (place.width, place.height)),
            Some((1_000.0, 800.0))
        );
    }
}

#[gpui::test]
fn escape_leaves_the_search_first_and_then_closes(cx: &mut TestAppContext) {
    let (_, shown, cx) = show(cx, Target::Overview, 980.0);
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("tuck");
    wait(cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(shown.read_with(cx, |shown, _| shown.query.is_empty()));
    assert_eq!(cx.windows().len(), 1);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn a_narrow_window_keeps_every_page_within_reach(cx: &mut TestAppContext) {
    let (_, shown, cx) = show(cx, Target::Overview, 480.0);
    press(cx, Role::Button, "Shortcuts");
    assert_eq!(page(&shown, cx), SHORTCUTS);
    let wide = cx.update(|window, _| f64::from(window.scale_factor())) * 480.0;
    for node in nodes(cx) {
        let right = node.bounds().map_or(0.0, |bounds| bounds.x1);
        assert!(right <= wide + 1.0, "{:?} ends at {right}", node.label());
    }
}

#[gpui::test]
fn a_look_is_kept_apart_from_the_island(cx: &mut TestAppContext) {
    let (told, _, cx) = show(cx, Target::Page("look"), 980.0);
    press(cx, Role::RadioButton, "Light");
    let said = told.take();
    assert!(matches!(said.as_slice(), [Said::Look(now)] if now.shade == Shade::Light));
    press(cx, Role::Tab, "Home");
    press(cx, Role::Tab, "Changed by me");
    assert!(has(cx, "Dark or light"));
}

#[gpui::test]
fn a_change_right_before_the_window_closes_is_still_saved(cx: &mut TestAppContext) {
    let (told, shown, cx) = show(cx, Target::Page("keys"), 980.0);
    cx.update(move |window, cx| {
        shown.update(cx, |shown, cx| {
            shown.change("first sound", &Value::Flag(false), window, cx);
            shown.change("island/arrows", &Value::Flag(false), window, cx);
        });
        window.remove_window();
    });
    cx.run_until_parked();
    let said = told.take();
    let [Said::Set(plugin, key, value), Said::Island(island)] = said.as_slice() else {
        panic!("{said:?}");
    };
    assert_eq!((plugin.as_str(), key.as_str()), ("first", "sound"));
    assert_eq!((value, island.arrows), (&Some(json!(false)), false));
}

#[gpui::test]
fn words_still_being_typed_are_saved_when_the_window_closes_or_turns(cx: &mut TestAppContext) {
    for closes in [true, false] {
        let mut facts = facts();
        facts.entries = vec![entry(
            "first",
            vec![setting("city", SettingKind::Text, json!(""))],
        )];
        let (told, shown, cx) = show_with(cx, facts, Target::Page(PLUGIN_SETTINGS), 980.0);
        press(cx, Role::TextInput, "city");
        cx.simulate_input("Oslo");
        assert_eq!(told.take(), []);
        cx.update(move |window, cx| {
            if closes {
                window.remove_window();
            } else {
                shown.update(cx, |shown, cx| shown.go(Target::Overview, window, cx));
            }
        });
        cx.run_until_parked();
        let city = Said::Set("first".into(), "city".into(), Some(json!("Oslo")));
        assert_eq!(told.take(), [city]);
    }
}

#[gpui::test]
fn a_plugin_found_by_searching_is_selected_without_reordering_the_list(cx: &mut TestAppContext) {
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
    assert_eq!(page(&shown, cx), PLUGINS);
    assert_eq!(names(cx), ["one", "sought", "two"]);
    assert!(has(cx, "sought: Details"));
    assert!(!has(cx, "one: Details"));
}

#[gpui::test]
fn a_switch_shows_and_hides_what_hangs_on_it_and_leaves_its_value_alone(cx: &mut TestAppContext) {
    let mut facts = facts();
    let mut entry = hanging();
    entry.values.insert("volume".into(), json!("35"));
    facts.entries = vec![entry];
    let (told, shown, cx) = show_with(cx, facts, Target::Page(PLUGIN_SETTINGS), 980.0);
    assert!(has(cx, "volume"));
    press(cx, Role::Switch, "sound");
    assert!(!has(cx, "volume"));
    let off = Said::Set("first".into(), "sound".into(), Some(json!(false)));
    assert_eq!(told.take(), [off]);
    press(cx, Role::Tab, "Home");
    press(cx, Role::Tab, "Changed by me");
    assert!(has(cx, "sound") && !has(cx, "volume"));
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("volume");
    wait(cx);
    assert!(shown.read_with(cx, |shown, _| shown.hits.iter().any(|hit|
        hit.title == "volume" && hit.field.as_deref() == Some("first sound") && hit.toggle.is_none()
    )));
    cx.simulate_keystrokes("escape");
    press(cx, Role::Tab, "Installed plugins");
    press(cx, Role::Switch, "sound");
    let all = nodes(cx);
    let volume = all
        .iter()
        .find(|node| node.role() == Role::TextInput && node.label() == Some("volume"));
    assert_eq!(volume.and_then(|node| node.value()), Some("35"));
    let on = Said::Set("first".into(), "sound".into(), None);
    assert_eq!(told.take(), [on]);
}
