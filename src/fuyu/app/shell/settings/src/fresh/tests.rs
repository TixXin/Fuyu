use std::sync::Arc;

use app_kernel::Preferences;
use app_kit::{Lang, Spec, Theme, side_nav::NavSection};
use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};

use super::{
    FreshSettings, OpenFresh, SIDEBAR, Side,
    known::Known,
    pages::{ABOUT_ID, INSIDE, PAGES, above, changed, page_of, plugin_page, search, trail},
};
use crate::tests::{lock, source::Told};

const IN_LEFT_SLOT: f32 = if cfg!(target_os = "macos") {
    104.0
} else {
    22.0
};

const IN_RIGHT_SLOT: f32 = if cfg!(target_os = "macos") {
    22.0
} else {
    160.0
};

const CAPSULE: f32 = 124.5;

fn opened<'a>(
    folder: &std::path::Path,
    cx: &'a mut TestAppContext,
) -> (Preferences, &'a mut VisualTestContext) {
    let kept = Preferences::open(folder.join("settings.json")).0;
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let given = kept.clone();
    let opened = OpenFresh {
        source: Arc::new(Told::default()),
        kept: given,
        island: None,
    };
    let (_, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(opened, window, cx));
    cx.run_until_parked();
    (kept, cx)
}

fn press(x: f32, button: MouseButton, kept: &Preferences, cx: &mut VisualTestContext) -> (bool, bool) {
    let at = point(px(x), px(26.0));
    cx.simulate_mouse_down(at, button, Modifiers::none());
    cx.simulate_mouse_up(at, button, Modifiers::none());
    let travel = Theme::new(&Spec::default()).motion.travel;
    cx.executor().advance_clock(travel * 2);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let side = kept.get::<Side>(SIDEBAR).unwrap().unwrap_or_default();
    (side.open, side.on_right)
}

#[gpui::test]
fn the_button_hides_the_sidebar_and_a_right_click_moves_it_to_the_other_side(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (kept, cx) = opened(folder.path(), cx);
    let wide = cx.update(|window, _| f32::from(window.viewport_size().width));
    let right = wide - IN_RIGHT_SLOT;
    let (main, second) = (MouseButton::Left, MouseButton::Right);
    let beside = IN_LEFT_SLOT + CAPSULE;
    assert_eq!(press(beside, main, &kept, cx), (false, false));
    assert_eq!(press(IN_LEFT_SLOT, main, &kept, cx), (true, false));
    assert_eq!(press(beside, second, &kept, cx), (true, true));
    assert_eq!(press(beside, second, &kept, cx), (true, true));
    assert_eq!(press(right - CAPSULE, main, &kept, cx), (false, true));
    assert_eq!(press(right, second, &kept, cx), (true, false));
    assert_eq!(press(right, second, &kept, cx), (true, false));
    assert_eq!(press(beside, main, &kept, cx), (false, false));
}

#[gpui::test]
fn a_page_inside_a_tab_leads_back_to_where_it_was_opened(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (_, cx) = opened(folder.path(), cx);
    let view = cx.update(|window, _| window.root::<FreshSettings>().flatten().unwrap());
    let at = |cx: &VisualTestContext| view.read_with(cx, |view, _| view.at.to_string());
    view.update_in(cx, |view, window, cx| {
        view.go("look".into(), window, cx);
        view.enter("look-fade".into(), window, cx);
    });
    assert_eq!(at(cx), "look-fade");
    view.update_in(cx, |view, window, cx| view.up(window, cx));
    assert_eq!(at(cx), "look");
    view.update_in(cx, |view, window, cx| view.step(true, window, cx));
    assert_eq!(at(cx), "look-fade");
}

#[gpui::test]
fn every_page_can_be_read_out_with_the_sidebar_open_and_closed(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (_, cx) = opened(folder.path(), cx);
    let view = cx.update(|window, _| window.root::<FreshSettings>().flatten().unwrap());
    let pages: Vec<&str> = PAGES.iter().map(|page| page.0).chain(INSIDE.iter().map(|(_, page)| page.0)).chain([ABOUT_ID]).collect();
    cx.simulate_accessibility_activation();
    for _ in 0..2 {
        for page in &pages {
            println!("{page}");
            view.update_in(cx, |view, window, cx| view.go((*page).into(), window, cx));
            cx.executor().advance_clock(Theme::new(&Spec::default()).motion.travel * 2);
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            assert!(cx.update(|window, _| window.last_a11y_tree_update().is_some()), "{page}");
        }
        cx.simulate_click(point(px(IN_LEFT_SLOT + CAPSULE), px(26.0)), Modifiers::none());
        cx.run_until_parked();
    }
}

#[test]
fn a_plugin_is_one_level_below_the_page_that_lists_it() {
    let page = plugin_page("someone/unknown");
    assert_eq!(above("look"), Some("home"));
    assert_eq!(above("tuck"), Some("behavior"));
    assert_eq!(above("motion"), Some("home"));
    let inner: Vec<_> = trail("look-colors", &[], Lang::Zh, &super::SettingsLayout::default()).into_iter().map(|(id, _)| id.to_string()).collect();
    assert_eq!(inner, ["home", "home", "look", "look-colors"]);
    let inner: Vec<_> = trail("motion", &[], Lang::Zh, &super::SettingsLayout::default()).into_iter().map(|(id, _)| id.to_string()).collect();
    assert_eq!(inner, ["home", "home"]);
    let inner: Vec<_> = trail("tuck", &[], Lang::Zh, &super::SettingsLayout::default()).into_iter().map(|(id, _)| id.to_string()).collect();
    assert_eq!(inner, ["home", "home", "behavior", "tuck"]);
    assert_eq!(above(&page), Some("plugin-list"));
    let ids: Vec<_> = trail(&page, &[], Lang::Zh, &super::SettingsLayout::default()).into_iter().map(|(id, _)| id.to_string()).collect();
    assert_eq!(ids, ["home", "plugin-list", page.as_str()]);
}

fn listed(sections: &[NavSection]) -> Vec<(String, Vec<String>)> {
    let made = sections.iter().map(|section| {
        let ids = section.items.iter().map(|item| item.id.to_string());
        (section.title.to_string(), ids.collect())
    });
    made.collect()
}

#[test]
fn a_changed_setting_is_listed_under_the_page_it_belongs_to() {
    let source = Told::default();
    assert!(changed(&Known::read(&source), Lang::Zh, &super::SettingsLayout::default()).is_empty());
    lock(&source.island).open_delay_ms += 50.0;
    let made = listed(&changed(&Known::read(&source), Lang::Zh, &super::SettingsLayout::default()));
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].0, "浮屿 › 行为 › 怎么打开");
    assert_eq!(made[0].1.len(), 1);
    assert_eq!(page_of(&made[0].1[0]), "ways-open");
}

#[test]
fn a_search_finds_pages_and_settings_in_both_languages() {
    let known = Known::read(&Told::default());
    assert!(search(" ", &known, Lang::Zh, &super::SettingsLayout::default()).is_empty());
    assert!(search("nothing like this", &known, Lang::Zh, &super::SettingsLayout::default()).is_empty());
    for query in ["关于", "about"] {
        let made = listed(&search(query, &known, Lang::Zh, &super::SettingsLayout::default()));
        assert!(made.iter().any(|(_, ids)| ids.iter().any(|id| page_of(id) == "about")));
    }
    let made = listed(&search("animation", &known, Lang::Zh, &super::SettingsLayout::default()));
    assert!(made.iter().any(|(_, ids)| ids.iter().any(|id| page_of(id) == "motion")));
}

#[test]
fn the_page_of_the_permissions_is_offered_only_where_there_are_some() {
    use fuyu_system_desktop::permission::ACCESSIBILITY;
    let layout = super::SettingsLayout::default();
    let offered = |known: &Known| {
        let listed_in = |sections: &[NavSection]| listed(sections).iter().any(|(_, ids)| ids.iter().any(|id| page_of(id) == "permissions"));
        let menu = listed_in(&super::pages::menu(Lang::Zh, &layout, &known.facts));
        let found = ["系统权限", "录屏"].map(|query| listed_in(&search(query, known, Lang::Zh, &layout)));
        (menu, found)
    };
    let mut known = Known::default();
    assert_eq!(offered(&known), (false, [false, false]));
    Arc::make_mut(&mut known.facts).permissions = vec![(ACCESSIBILITY, None)];
    assert_eq!(offered(&known), (true, [true, true]));
}

#[test]
fn rearranging_the_menu_keeps_search_and_breadcrumbs_on_the_same_page() {
    let mut file: serde_json::Value = serde_json::from_slice(include_bytes!("../../live.json")).unwrap();
    file["menu"] = serde_json::json!(["home", "general", "shortcuts", "plugin-list", "market"]);
    let more: Vec<_> = file["more"].as_array().unwrap().clone();
    file["more"] = std::iter::once(serde_json::json!("notices")).chain(more).collect();
    file["labels"]["notices"] = serde_json::json!(["我的习惯", "My habits"]);
    let layout = super::SettingsLayout::parse(&serde_json::to_vec(&file).unwrap()).unwrap();
    let menu = super::pages::menu(Lang::Zh, &layout, &crate::Facts::default());
    assert_eq!(menu[1].items[0].label, "我的习惯");
    let hits = listed(&search("my habits", &Known::default(), Lang::Zh, &layout));
    assert!(hits.iter().any(|(name, ids)| name == "我的习惯" && ids.iter().any(|id| page_of(id) == "notices")));
    assert_eq!(trail("notices", &[], Lang::En, &layout)[1].1, "My habits");
    file["more"] = serde_json::json!(["home"]);
    assert!(super::SettingsLayout::parse(&serde_json::to_vec(&file).unwrap()).is_err());
}

#[test]
fn what_is_not_a_look_moved_to_the_page_about_behavior() {
    use super::pages::{home_of_field, is_same_place};
    for (page, key, home) in [
        ("bar", "island/gestures.double_click", "gestures"), ("bar", "island/screen", "place"),
        ("opening", "island/trigger", "behavior"), ("opening", "island/close_delay_ms", "closing"), ("tuck", "island/scenes.when", "behavior"),
        ("bar", "island/shows_text", "home"), ("bar", "island/bar_height", "bar"),
        ("look", "island/corner_radius", "panel"), ("shortcuts", "island/swipe", "gestures"),
    ] {
        assert_eq!(home_of_field(page, key), Some(home), "{key}");
    }
    assert!(is_same_place("home", "behavior") && !is_same_place("home", "general"));
    assert!(is_same_place("look", "look-fade") && is_same_place("behavior", "gestures") && !is_same_place("gestures", "shortcuts"));
}
