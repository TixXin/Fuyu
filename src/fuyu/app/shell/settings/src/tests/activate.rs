use std::{fs, path::{Path, PathBuf}, sync::Arc};

use app_kernel::Status;
use app_kit::{Lang, Spec, Theme, install};
use fuyu_api::SettingKind;
use gpui::{
    KeyUpEvent, Keystroke, Role, TestAppContext, VisualTestContext, accesskit, px, size,
};
use serde_json::json;

use super::{
    entry, lock,
    screen::{nodes, show, show_with, wait},
    setting,
    source::{Told, card, facts},
    words,
};
use crate::{
    Command, News, Source, Target, UpdateCategory, UpdateCategoryKind, UpdateChangeGroup,
    UpdateChangeItem, UpdateChangelog, UpdateDialog, pages,
};

fn send_key(cx: &mut VisualTestContext, key: &str) {
    let os = cx.update(|_, cx| cx.platform_info().os);
    cx.simulate_keystrokes(key);
    let keystroke = Keystroke::parse_with_os(key, os).expect("valid keystroke");
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

fn focused_node(cx: &mut VisualTestContext) -> Option<accesskit::Node> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| {
        let tree = window.last_a11y_tree_update()?;
        tree.nodes.iter().find(|(id, _)| *id == tree.focus).map(|(_, node)| node.clone())
    })
}

fn tab_to(cx: &mut VisualTestContext, role: Role, label: &str) -> accesskit::Node {
    for _ in 0..80 {
        send_key(cx, "tab");
        if let Some(node) = focused_node(cx)
            && node.role() == role
            && node.label() == Some(label)
        {
            return node;
        }
    }
    let known: Vec<_> = nodes(cx)
        .into_iter()
        .filter(|node| node.role() == role)
        .filter_map(|node| node.label().map(str::to_owned))
        .collect();
    panic!("tab did not reach {role:?} {label:?}; found {known:?}");
}

fn collect_sources(folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).expect("settings src readable") {
        let path = entry.expect("dir entry readable").path();
        if path.is_dir() {
            collect_sources(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_compiled_settings_file_uses_bare_on_click() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_sources(&root, &mut files);
    let mut bare = Vec::new();
    for path in files {
        let rel = path.strip_prefix(&root).expect("under src").to_string_lossy().replace('\\', "/");
        if rel == "fresh/market/goods.rs" || rel.starts_with("tests/") || rel.ends_with("tests.rs") {
            continue;
        }
        let clicks = fs::read_to_string(&path).unwrap_or_default().matches(".on_click(").count();
        if clicks > 0 {
            bare.push(format!("{rel} has {clicks} bare on_click"));
        }
    }
    bare.sort();
    assert!(bare.is_empty(), "{}", bare.join("\n"));
}

#[gpui::test]
fn about_link_cards_are_focusable_buttons_with_click_action(cx: &mut TestAppContext) {
    let (_, _, cx) = show(cx, Target::Page(pages::UPDATES), 980.0);
    let all = nodes(cx);
    for name in ["Release notes", "Website", "Report an issue", "Source code"] {
        let node = all
            .iter()
            .find(|node| node.role() == Role::Button && node.label() == Some(name))
            .unwrap_or_else(|| panic!("missing about link button {name}"));
        assert!(node.supports_action(accesskit::Action::Click), "{name} should support click");
        assert!(node.supports_action(accesskit::Action::Focus), "{name} should be focusable");
    }
}

#[gpui::test]
fn shortcuts_filter_chips_and_record_slots_support_keyboard_focus_and_toggle(cx: &mut TestAppContext) {
    let mut state = facts();
    state.commands.push(Command {
        plugin: "demo".into(),
        plugin_title: words("演示", "Demo"),
        id: "open".into(),
        title: words("打开", "Open demo"),
        hint: words("", ""),
        key: "Ctrl+Shift+K".into(),
        usual: "Ctrl+Shift+K".into(),
        not_free: None,
        held_by: None,
    });
    let (_, _, cx) = show_with(cx, state, Target::Page(pages::SHORTCUTS), 980.0);
    let all = nodes(cx);
    let all_chip = all
        .iter()
        .find(|node| node.role() == Role::Button && node.label() == Some("All"))
        .expect("All filter chip");
    assert_eq!(all_chip.toggled(), Some(accesskit::Toggled::True));
    let set_chip = all
        .iter()
        .find(|node| node.role() == Role::Button && node.label() == Some("Set 1"))
        .expect("Set filter chip");
    assert_eq!(set_chip.toggled(), Some(accesskit::Toggled::False));
    assert!(set_chip.supports_action(accesskit::Action::Focus));
    let record = all
        .iter()
        .find(|node| node.role() == Role::Button && node.label() == Some("Open demo, Ctrl+Shift+K"))
        .expect("shortcut record slot");
    assert!(record.supports_action(accesskit::Action::Focus));
    assert!(record.supports_action(accesskit::Action::Click));

    tab_to(cx, Role::Button, "Set 1");
    send_key(cx, "enter");
    let updated = nodes(cx);
    let set_chip = updated
        .iter()
        .find(|node| node.role() == Role::Button && node.label() == Some("Set 1"))
        .expect("Set filter chip after enter");
    assert_eq!(set_chip.toggled(), Some(accesskit::Toggled::True));
}

#[gpui::test]
fn update_dialog_expandable_item_is_a_focusable_button_that_toggles_once(cx: &mut TestAppContext) {
    cx.update(|cx| install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
    let told = Arc::new(Told::default());
    lock(&told.facts).updates = Some(News {
        changelog: UpdateChangelog {
            categories: vec![UpdateCategory {
                kind: UpdateCategoryKind::Fixed,
                groups: vec![UpdateChangeGroup {
                    name: String::new(),
                    items: vec![UpdateChangeItem {
                        title: "Fix focus".into(),
                        detail: "Detailed release note".into(),
                        ..UpdateChangeItem::default()
                    }],
                }],
            }],
            ..UpdateChangelog::default()
        },
        ..News::default()
    });
    let source: Arc<dyn Source> = told;
    let (_, cx) = cx.add_window_view(move |_, _| UpdateDialog::new(Arc::clone(&source)));
    cx.simulate_resize(size(px(580.0), px(640.0)));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();

    let item = tab_to(cx, Role::Button, "Fix focus");
    assert_eq!(item.is_expanded(), Some(true));
    assert!(item.supports_action(accesskit::Action::Click));
    send_key(cx, "space");
    let after_space = nodes(cx)
        .into_iter()
        .find(|node| node.role() == Role::Button && node.label() == Some("Fix focus"))
        .expect("Fix focus button");
    assert_eq!(after_space.is_expanded(), Some(false));
    send_key(cx, "enter");
    let after_enter = nodes(cx)
        .into_iter()
        .find(|node| node.role() == Role::Button && node.label() == Some("Fix focus"))
        .expect("Fix focus button");
    assert_eq!(after_enter.is_expanded(), Some(true));
}

#[gpui::test]
fn search_results_fold_button_does_not_open_group_and_heading_activates_once(cx: &mut TestAppContext) {
    let mut state = facts();
    state.cards = vec![card("first", Status::Idle)];
    state.entries = vec![entry(
        "first",
        vec![
            setting("alpha", SettingKind::Toggle, json!(true)),
            setting("beta", SettingKind::Toggle, json!(false)),
        ],
    )];
    let (_, shown, cx) = show_with(cx, state, Target::Page(pages::GENERAL), 980.0);
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("first");
    wait(cx);

    let fold_label = "Fold or unfold · first";
    tab_to(cx, Role::Button, fold_label);
    send_key(cx, "enter");
    let heading = nodes(cx)
        .into_iter()
        .find(|node| node.role() == Role::Button && node.label() == Some("first"))
        .expect("group heading");
    assert_eq!(heading.is_expanded(), Some(false));
    assert_eq!(shown.read_with(cx, |view, _| view.shown_page()), pages::GENERAL);

    send_key(cx, "shift-tab");
    let focused = focused_node(cx).expect("focused heading");
    assert_eq!(focused.role(), Role::Button);
    assert_eq!(focused.label(), Some("first"));
    send_key(cx, "enter");
    assert_eq!(shown.read_with(cx, |view, _| view.shown_page()), "plugin:first");
}
