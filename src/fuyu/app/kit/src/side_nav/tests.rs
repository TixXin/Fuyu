use std::{cell::Cell, rc::Rc};

use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext, point};

use super::*;
use crate::{Spec, testing::{Log, Seen, show, show_as}};

fn listen(picked: &'static str, cx: &mut TestAppContext) -> (Entity<NavState>, Log<String>) {
    let log = Log::default();
    let heard = log.clone();
    let state = cx.update(|cx| {
        let state = cx.new(|cx| NavState::new(picked, cx));
        cx.subscribe(&state, move |_, picked: &NavPicked, _| heard.add(picked.0.to_string())).detach();
        state
    });
    (state, log)
}

fn click_arrow(cx: &mut VisualTestContext, name: &str) {
    let title = cx.need(Role::Button, name).bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let arrow = point(px((title.x1 / scale) as f32 - 20.0), px((title.y0.midpoint(title.y1) / scale) as f32));
    cx.simulate_click(arrow, Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn the_nav_says_what_was_picked_and_skips_a_folded_group(cx: &mut TestAppContext) {
    let (state, log) = listen("home", cx);
    let cx = show(cx, move |_, _| {
        SideNav::new("nav", &state)
            .section(NavSection::new([NavItem::new("home", "首页"), NavItem::new("look", "外观")]))
            .section(NavSection::new([NavItem::new("timer", "计时器")]).titled("核心插件"))
            .foot(NavItem::new("about", "关于"))
    });
    cx.press(Role::Tab, "外观");
    assert_eq!(log.take(), ["look"]);
    cx.keys("tab down down");
    assert_eq!(log.take(), ["timer", "about"]);
    cx.press(Role::Button, "核心插件");
    cx.keys("up");
    assert_eq!(log.take(), ["look"]);
}

#[gpui::test]
fn tab_reaches_an_empty_group_below_the_fold_and_reveals_its_hint_above_the_footer(cx: &mut TestAppContext) {
    let (state, log) = listen("about", cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let spec = Spec { font_scale: 1.25, contrast: true, ..Spec::default() };
    let (_, cx) = show_as(cx, &spec, move |_, _| {
        let pages = (0..7).map(|i| NavItem::new(format!("page-{i}"), format!("页面 {i}")));
        let nav = SideNav::new("nav", &state)
            .section(NavSection::new(pages))
            .section(NavSection::default().titled("更多").empty("暂无选项"))
            .foot(NavItem::new("about", "关于"));
        div().w(px(200.0)).h(px(158.0)).child(nav)
    });
    let foot = cx.need(Role::Tab, "关于").bounds().unwrap();
    cx.keys("tab tab");
    assert_eq!(cx.need(Role::Button, "更多").is_expanded(), Some(false));
    assert!(!cx.edges(Role::Button, "更多").is_empty());
    assert!(cx.node(Role::Label, "暂无选项").is_none());
    cx.keys("enter");
    let group = cx.need(Role::Button, "更多");
    assert_eq!(group.is_expanded(), Some(true));
    assert_eq!(group.description(), Some("暂无选项"));
    let hint = cx.need(Role::Label, "暂无选项").bounds().unwrap();
    assert!(group.bounds().unwrap().y0 >= 0.0 && hint.y1 <= foot.y0);
    assert_eq!(cx.need(Role::Tab, "关于").bounds(), Some(foot));
    assert_eq!(cx.need(Role::Tab, "关于").is_selected(), Some(true));
    cx.keys("space");
    assert_eq!(cx.need(Role::Button, "更多").is_expanded(), Some(false));
    cx.keys("right right");
    assert_eq!(cx.need(Role::Button, "更多").is_expanded(), Some(true));
    cx.keys("left left shift-tab");
    assert_eq!(cx.need(Role::Button, "更多").is_expanded(), Some(false));
    assert!(log.take().is_empty());
    cx.keys("home end");
    assert_eq!(log.take(), ["page-0", "about"]);
}

#[gpui::test]
fn the_picked_page_is_in_sight_at_first_and_after_it_changes(cx: &mut TestAppContext) {
    let (state, _) = listen("page-9", cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let given = state.clone();
    let cx = show(cx, move |_, _| {
        let pages = (0..12).map(|i| NavItem::new(format!("page-{i}"), format!("页面 {i}")));
        div().w(px(200.0)).h(px(158.0)).child(SideNav::new("nav", &given).section(NavSection::new(pages)))
    });
    let mut in_sight = |name: &str| {
        cx.redraw();
        let scale = cx.update(|window, _| f64::from(window.scale_factor()));
        let row = cx.need(Role::Tab, name).bounds().unwrap();
        row.y0 >= 0.0 && row.y1 <= 158.0 * scale
    };
    assert!(in_sight("页面 9"));
    assert!(!in_sight("页面 0"));
    cx.update(|_, cx| state.update(cx, |state, cx| state.point(&"page-0".into(), cx)));
    cx.redraw();
    let row = cx.need(Role::Tab, "页面 0").bounds().unwrap();
    assert!(row.y0 >= 0.0);
}

#[gpui::test]
fn folding_a_selected_child_survives_translating_and_reordering_namesakes(cx: &mut TestAppContext) {
    let (state, log) = listen("node/log", cx);
    let switched = Rc::new(Cell::new(false));
    let en = switched.clone();
    let cx = show(cx, move |_, _| {
        let name = if en.get() { "Sync" } else { "同步" };
        let rust = NavSection::new([NavItem::new("rust/log", "Rust")]).titled(name);
        let node = NavSection::new([NavItem::new("node/log", "Node")]).titled(name);
        let nav = SideNav::new("nav", &state);
        if en.get() { nav.section(node).section(rust) } else { nav.section(rust).section(node) }
    });
    cx.keys("shift-tab left");
    switched.set(true);
    cx.redraw();
    let expanded: Vec<_> = cx.nodes().iter().filter(|n| n.label() == Some("Sync") && n.role() == Role::Button).map(|n| n.is_expanded()).collect();
    assert_eq!(expanded, [Some(false), Some(true)]);
    cx.need(Role::Tab, "Rust");
    assert!(cx.node(Role::Tab, "Node").is_none());
    cx.keys("right left right");
    cx.wait(400);
    assert_eq!(cx.need(Role::Tab, "Node").is_selected(), Some(true));
    assert!(log.take().is_empty());
}

#[gpui::test]
fn changing_children_and_clicking_the_chevron_do_not_turn_the_group_into_a_page(cx: &mut TestAppContext) {
    let (state, log) = listen("child", cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let filled = Rc::new(Cell::new(false));
    let live = filled.clone();
    let cx = show(cx, move |_, _| {
        let items = live.get().then(|| NavItem::new("child", "子页"));
        SideNav::new("nav", &state)
            .keyed_section("first", NavSection::new(items).titled("更多").empty("空"))
            .section(NavSection::default().titled("记录").empty("另一组"))
    });
    cx.press(Role::Button, "更多");
    assert!(cx.node(Role::Label, "空").is_none());
    cx.need(Role::Label, "另一组");
    filled.set(true);
    cx.redraw();
    assert!(cx.node(Role::Tab, "子页").is_none());
    click_arrow(cx, "更多");
    assert_eq!(cx.need(Role::Tab, "子页").is_selected(), Some(true));
    cx.need(Role::Label, "另一组");
    assert!(log.take().is_empty());
}

#[gpui::test]
fn two_unnamed_empty_sections_with_the_same_title_fold_separately(cx: &mut TestAppContext) {
    let (state, log) = listen("", cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let cx = show(cx, move |_, _| {
        SideNav::new("nav", &state)
            .section(NavSection::default().titled("同步").empty("甲"))
            .section(NavSection::default().titled("同步").empty("乙"))
    });
    cx.need(Role::Label, "甲");
    cx.keys("tab space");
    assert!(cx.node(Role::Label, "甲").is_none());
    cx.need(Role::Label, "乙");
    cx.keys("tab left shift-tab right");
    cx.need(Role::Label, "甲");
    assert!(cx.node(Role::Label, "乙").is_none());
    assert!(log.take().is_empty());
}

#[gpui::test]
fn a_group_page_is_still_selectable_but_its_arrow_only_folds(cx: &mut TestAppContext) {
    let (state, log) = listen("home", cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let cx = show(cx, move |_, _| {
        SideNav::new("nav", &state)
            .section(NavSection::new([NavItem::new("home", "首页")]))
            .section(NavSection::new([NavItem::new("child", "子页")]).titled("插件").picks("plugins"))
            .foot(NavItem::new("about", "关于"))
    });
    cx.keys("tab down down");
    assert_eq!(log.take(), ["plugins", "child"]);
    click_arrow(cx, "插件");
    assert!(cx.node(Role::Tab, "子页").is_none());
    cx.keys("down up right down");
    assert_eq!(log.take(), ["about", "plugins", "child"]);
    cx.press(Role::Button, "插件");
    cx.press(Role::Button, "插件");
    assert_eq!(log.take(), ["plugins"]);
    assert_eq!(cx.need(Role::Button, "插件").is_expanded(), Some(false));
}

#[gpui::test]
fn nav_rail_supports_arrow_navigation_and_enter_activation(cx: &mut TestAppContext) {
    let log = Log::default();
    let (picked, opened) = (log.clone(), log.clone());
    let cx = show(cx, move |_, _| {
        let (picked, opened) = (picked.clone(), opened.clone());
        NavRail::new("rail", "home")
            .section(NavSection::new([NavItem::new("home", "首页"), NavItem::new("look", "外观")]))
            .section(NavSection::new([NavItem::new("net", "网络")]).titled("更多"))
            .foot(NavItem::new("about", "关于"))
            .on_pick(move |id, _, _| picked.add(id.to_string()))
            .on_group(move |_, _| opened.add("group".to_owned()))
    });
    cx.keys("tab down enter down enter end enter");
    assert_eq!(log.take(), ["look", "group", "about"]);
}

#[gpui::test]
fn rows_grow_with_larger_words_and_never_shrink_with_smaller_ones(cx: &mut TestAppContext) {
    let (state, _) = listen("home", cx);
    let tall = |font_scale: f32, cx: &mut TestAppContext| {
        let state = state.clone();
        let spec = Spec { font_scale, ..Spec::default() };
        let (_, cx) = show_as(cx, &spec, move |_, _| SideNav::new("nav", &state).section(NavSection::new([NavItem::new("home", "首页")])));
        let scale = cx.update(|window, _| f64::from(window.scale_factor()));
        let row = cx.need(Role::Tab, "首页").bounds().unwrap();
        ((row.y1 - row.y0) / scale) as f32
    };
    let (small, usual, large) = (tall(0.85, cx), tall(1.0, cx), tall(1.25, cx));
    assert_eq!(small, usual);
    assert!((usual - ROW).abs() < 1.0 && (large - ROW * 1.25).abs() < 1.0, "{usual} {large}");
}

#[gpui::test]
fn a_group_page_fold_arrow_toggles_once_with_enter_and_space(cx: &mut TestAppContext) {
    let (state, log) = listen("home", cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let cx = show(cx, move |_, _| {
        SideNav::new("nav", &state)
            .section(NavSection::new([NavItem::new("home", "首页")]))
            .section(NavSection::new([NavItem::new("child", "子页")]).titled("插件").picks("plugins"))
    });
    assert_eq!(cx.need(Role::Button, "插件").is_expanded(), Some(true));
    cx.keys("tab tab enter");
    assert_eq!(cx.need(Role::Button, "插件").is_expanded(), Some(false));
    cx.keys("space");
    assert_eq!(cx.need(Role::Button, "插件").is_expanded(), Some(true));
    assert!(log.take().is_empty());
}

#[gpui::test]
fn the_picked_row_action_button_is_reached_by_keyboard_and_screen_reader(cx: &mut TestAppContext) {
    let (state, _) = listen("row-0", cx);
    let actions = Log::default();
    let heard = actions.clone();
    let cx = show(cx, move |_, _| {
        let heard = heard.clone();
        let rows = (0..8).map(|i| NavItem::new(format!("row-{i}"), format!("项 {i}")).act("rotate-ccw", format!("恢复 项 {i}")));
        div().w(px(200.0)).h(px(140.0)).child(
            SideNav::new("nav", &state)
                .section(NavSection::new(rows))
                .on_act(move |id, _, _| heard.add(id.to_string())),
        )
    });
    cx.keys("tab tab enter");
    assert_eq!(actions.take(), ["row-0"]);
    cx.keys("space");
    assert_eq!(actions.take(), ["row-0"]);
    cx.reader_press(Role::Button, "恢复 项 7");
    assert_eq!(actions.take(), ["row-7"]);
}

#[gpui::test]
fn the_first_row_action_button_is_reachable_when_no_row_is_picked(cx: &mut TestAppContext) {
    let (state, _) = listen("", cx);
    let actions = Log::default();
    let heard = actions.clone();
    let cx = show(cx, move |_, _| {
        let heard = heard.clone();
        let rows = [
            NavItem::new("plain", "无按钮"),
            NavItem::new("first-act", "甲").act("rotate-ccw", "恢复 甲"),
            NavItem::new("second-act", "乙").act("rotate-ccw", "恢复 乙"),
        ];
        SideNav::new("nav", &state)
            .section(NavSection::new(rows))
            .on_act(move |id, _, _| heard.add(id.to_string()))
    });
    cx.keys("tab tab enter");
    assert_eq!(actions.take(), ["first-act"]);
}
