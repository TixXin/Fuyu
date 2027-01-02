use std::{fs, path::{Path, PathBuf}, sync::Arc};

use app_kernel::Status;
use app_kit::{Lang, Spec, Theme, install, track_reader_presses, trigger_reader_press};
use app_shell_core::settings::Language;
use fuyu_api::SettingKind;
use gpui::{
    KeyUpEvent, Keystroke, Modifiers, Role, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, accesskit, point, px, size,
};
use serde_json::json;

use super::{
    entry, lock,
    screen::{changes, has, nodes, press, show, show_with, wait},
    setting,
    shop::good,
    source::{Said, Told, card, facts},
    words,
};
use crate::{
    Command, Facts, News, Shop, Source, Stock, Target, UpdateCategory, UpdateCategoryKind,
    UpdateChangeGroup, UpdateChangeItem, UpdateChangelog, UpdateDialog, pages,
};

fn send_key(cx: &mut VisualTestContext, key: &str) {
    let os = cx.update(|_, cx| cx.platform_info().os);
    cx.simulate_keystrokes(key);
    let keystroke = Keystroke::parse_with_os(key, os).expect("valid keystroke");
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

fn enable_readers(cx: &mut VisualTestContext) {
    cx.update(|_, cx| track_reader_presses(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn reader_press(cx: &mut VisualTestContext, role: Role, label: &str) {
    let node = nodes(cx)
        .into_iter()
        .find(|node| node.role() == role && node.label() == Some(label))
        .unwrap_or_else(|| panic!("missing {role:?} {label:?}"));
    let bounds = node.bounds().expect("drawn node bounds");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let middle = point(
        px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32),
        px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32),
    );
    match cx.update(|_, cx| trigger_reader_press(middle, cx)) {
        Some(read) => cx.update(|window, cx| read(window, cx)),
        None => cx.simulate_click(middle, Modifiers::default()),
    }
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
    tab_where(cx, role, label, |found| found == label)
}

fn tab_to_starting(cx: &mut VisualTestContext, role: Role, prefix: &str) -> accesskit::Node {
    tab_where(cx, role, prefix, |found| found.starts_with(prefix))
}

fn tab_where(
    cx: &mut VisualTestContext,
    role: Role,
    wanted: &str,
    matches: impl Fn(&str) -> bool,
) -> accesskit::Node {
    for _ in 0..80 {
        send_key(cx, "tab");
        if let Some(node) = focused_node(cx)
            && node.role() == role
            && node.label().is_some_and(&matches)
        {
            return node;
        }
    }
    let known: Vec<_> = nodes(cx)
        .into_iter()
        .filter(|node| node.role() == role)
        .filter_map(|node| node.label().map(str::to_owned))
        .collect();
    panic!("tab did not reach {role:?} {wanted:?}; found {known:?}");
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
        if rel.starts_with("tests/") || rel.ends_with("tests.rs") {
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
fn about_link_cards_and_market_list_rows_activate_out_of_view(cx: &mut TestAppContext) {
    let goods: Vec<_> = (0..30)
        .map(|i| {
            let mut item = good(&format!("item-{i:02}"), None);
            item.notes = words(&format!("详情 {i}"), &format!("Detail of item {i}"));
            item
        })
        .collect();
    let shop = Shop { stock: Stock::Ready, goods, by_itself: true, ..Shop::default() };
    let state = Facts { shop: Some(shop), ..facts() };
    let (_, shown, cx) = show_with(cx, state, Target::Page(pages::UPDATES), 980.0);
    let all = nodes(cx);
    for name in ["Release notes", "Website", "Report an issue", "Source code"] {
        let node = all
            .iter()
            .find(|node| node.role() == Role::Button && node.label() == Some(name))
            .unwrap_or_else(|| panic!("missing about link button {name}"));
        assert!(node.supports_action(accesskit::Action::Click), "{name} should support click");
        assert!(node.supports_action(accesskit::Action::Focus), "{name} should be focusable");
    }

    cx.update(|window, cx| shown.update(cx, |view, cx| view.visit(Target::Page(pages::MARKET), window, cx)));
    cx.run_until_parked();
    press(cx, Role::Tab, "List");
    tab_to(cx, Role::Button, "item-00: Details");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let before_bounds = nodes(cx)
        .into_iter()
        .find(|node| node.role() == Role::Button && node.label() == Some("item-00: Details"))
        .and_then(|node| node.bounds())
        .expect("focused market list row in view");
    let before_y = (before_bounds.y0 + before_bounds.y1) / 2.0 / scale;
    assert!((200.0..872.0).contains(&before_y), "expected item-00 in view, got before_y={before_y}");
    for _ in 0..2 {
        cx.simulate_event(ScrollEvent {
            position: point(px(600.0), px(600.0)),
            delta: ScrollDelta::Pixels(point(px(0.0), px(-2000.0))),
            ..ScrollEvent::default()
        });
        cx.run_until_parked();
    }
    enable_readers(cx);
    let bounds = nodes(cx)
        .into_iter()
        .find(|node| node.role() == Role::Button && node.label() == Some("item-00: Details"))
        .and_then(|node| node.bounds())
        .expect("focused market list row stays mounted out of view");
    let center_y = (bounds.y0 + bounds.y1) / 2.0 / scale;
    assert!(!(200.0..872.0).contains(&center_y), "expected item-00 scrolled out of view, got center_y={center_y}");
    assert!(!has(cx, "Detail of item 0"));
    reader_press(cx, Role::Button, "item-00: Details");
    assert!(has(cx, "Detail of item 0") && has(cx, "Close"));
}

#[gpui::test]
fn shortcuts_controls_work_out_of_view_and_keep_keyboard_focus_after_listening(cx: &mut TestAppContext) {
    let mut state = facts();
    state.commands.clear();
    for i in 0..10 {
        state.commands.push(Command {
            plugin: crate::island_keys::OWNER.into(),
            plugin_title: crate::island_keys::title(),
            id: format!("open-{i}"),
            title: words("打开", &format!("Open {i}")),
            hint: words("", ""),
            key: if i == 0 { "Ctrl+Shift+K".into() } else { String::new() },
            usual: String::new(),
            not_free: None,
            held_by: None,
        });
    }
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

    tab_to(cx, Role::Button, "Find by key");
    send_key(cx, "enter");
    assert_eq!(
        focused_node(cx).and_then(|node| node.label().map(str::to_owned)).as_deref(),
        Some("Press keys… (Esc to cancel)"),
    );
    send_key(cx, "escape");
    assert_eq!(
        focused_node(cx).and_then(|node| node.label().map(str::to_owned)).as_deref(),
        Some("Find by key"),
    );

    tab_to(cx, Role::Button, "Set 1");
    send_key(cx, "enter");
    let set_after = nodes(cx)
        .into_iter()
        .find(|node| node.role() == Role::Button && node.label() == Some("Set 1"))
        .expect("Set filter chip after enter");
    assert_eq!(set_after.toggled(), Some(accesskit::Toggled::True));
    tab_to(cx, Role::Button, "All");
    send_key(cx, "enter");

    tab_to(cx, Role::Button, "Open 0, Ctrl+Shift+K");
    send_key(cx, "enter");
    assert_eq!(
        focused_node(cx).and_then(|node| node.label().map(str::to_owned)).as_deref(),
        Some("Open 0, Press the new keys"),
    );
    send_key(cx, "escape");
    assert_eq!(
        focused_node(cx).and_then(|node| node.label().map(str::to_owned)).as_deref(),
        Some("Open 0, Ctrl+Shift+K"),
    );

    cx.simulate_resize(size(px(980.0), px(240.0)));
    enable_readers(cx);
    reader_press(cx, Role::Button, "Open 9, Record");
    assert!(
        nodes(cx)
            .iter()
            .any(|node| node.role() == Role::Button && node.label() == Some("Open 9, Press the new keys")),
    );
}

#[gpui::test]
fn update_dialog_expandable_item_toggles_once_with_keys_and_out_of_view_reader(cx: &mut TestAppContext) {
    cx.update(|cx| install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
    let told = Arc::new(Told::default());
    let items: Vec<_> = (0..10)
        .map(|i| UpdateChangeItem {
            title: format!("Fix {i}"),
            detail: "Detailed release note".into(),
            ..UpdateChangeItem::default()
        })
        .collect();
    lock(&told.facts).updates = Some(News {
        changelog: UpdateChangelog {
            categories: vec![UpdateCategory {
                kind: UpdateCategoryKind::Fixed,
                groups: vec![UpdateChangeGroup { name: String::new(), items }],
            }],
            ..UpdateChangelog::default()
        },
        ..News::default()
    });
    let source: Arc<dyn Source> = told;
    let (_, cx) = cx.add_window_view(move |_, _| UpdateDialog::new(Arc::clone(&source)));
    cx.simulate_resize(size(px(580.0), px(240.0)));
    cx.simulate_accessibility_activation();
    enable_readers(cx);

    let item = tab_to(cx, Role::Button, "Fix 0");
    assert_eq!(item.is_expanded(), Some(true));
    send_key(cx, "space");
    let after_space = nodes(cx)
        .into_iter()
        .find(|node| node.role() == Role::Button && node.label() == Some("Fix 0"))
        .expect("Fix 0 button");
    assert_eq!(after_space.is_expanded(), Some(false));
    send_key(cx, "enter");
    let after_enter = nodes(cx)
        .into_iter()
        .find(|node| node.role() == Role::Button && node.label() == Some("Fix 0"))
        .expect("Fix 0 button");
    assert_eq!(after_enter.is_expanded(), Some(true));

    reader_press(cx, Role::Button, "Fix 9");
    let tail = nodes(cx)
        .into_iter()
        .find(|node| node.role() == Role::Button && node.label() == Some("Fix 9"))
        .expect("Fix 9 button");
    assert_eq!(tail.is_expanded(), Some(false));
}

#[gpui::test]
fn search_results_fold_button_does_not_open_group_and_out_of_view_row_activates(cx: &mut TestAppContext) {
    let mut state = facts();
    state.cards = (0..6).map(|i| card(&format!("plugin-{i}"), Status::Idle)).collect();
    state.entries = (0..6)
        .map(|i| {
            entry(
                &format!("plugin-{i}"),
                vec![
                    setting(&format!("alpha-{i}"), SettingKind::Toggle, json!(true)),
                    setting(&format!("beta-{i}"), SettingKind::Toggle, json!(false)),
                ],
            )
        })
        .collect();
    let (_, shown, cx) = show_with(cx, state, Target::Page(pages::GENERAL), 980.0);
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("plugin");
    wait(cx);

    let group_label = "Plugins › plugin-0";
    let fold_label = "Fold or unfold · Plugins › plugin-0";
    tab_to(cx, Role::Button, fold_label);
    send_key(cx, "enter");
    let heading = nodes(cx)
        .into_iter()
        .find(|node| node.role() == Role::Button && node.label() == Some(group_label))
        .expect("group heading");
    assert_eq!(heading.is_expanded(), Some(false));
    assert_eq!(shown.read_with(cx, |view, _| view.shown_page()), pages::GENERAL);

    send_key(cx, "shift-tab");
    let focused = focused_node(cx).expect("focused heading");
    assert_eq!(focused.role(), Role::Button);
    assert_eq!(focused.label(), Some(group_label));
    send_key(cx, "enter");
    assert_eq!(shown.read_with(cx, |view, _| view.shown_page()), "plugin:plugin-0");

    cx.simulate_resize(size(px(980.0), px(220.0)));
    enable_readers(cx);
    reader_press(cx, Role::ListBoxOption, "beta-5");
    assert_eq!(shown.read_with(cx, |view, _| view.shown_page()), "plugin:plugin-5");
}

#[gpui::test]
fn changed_sidebar_restore_action_is_reachable_without_selection_and_returns_focus(cx: &mut TestAppContext) {
    let (told, shown, cx) = show(cx, Target::Page(pages::GENERAL), 980.0);
    press(cx, Role::ComboBox, "App language");
    press(cx, Role::ListBoxOption, "中文");
    assert_eq!(told.take(), [Said::Language(Language::Chinese)]);
    cx.update(|window, cx| shown.update(cx, |view, cx| view.visit(Target::Page(pages::UPDATES), window, cx)));
    cx.run_until_parked();
    changes(cx);

    tab_to_starting(cx, Role::Button, "Restore default · ");
    send_key(cx, "enter");
    wait(cx);
    assert_eq!(told.take(), [Said::Language(Language::System)]);
    assert!(focused_node(cx).is_some(), "focus should not drop to an orphan handle");
}
