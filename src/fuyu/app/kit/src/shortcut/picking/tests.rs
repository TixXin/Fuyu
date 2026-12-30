use std::{cell::Cell, rc::Rc};

use gpui::{AppContext, Bounds, IntoElement, ParentElement, Role, TestAppContext, VisualTestContext, div};

use crate::{
    Opt, PopupStack, Spec, Theme,
    context_menu::{Menu, MenuGroup, MenuItem, MenuSpec},
    input::{MenuActivity::{Changed, Idle, Invalid, Open}, MenuSample},
    install, measuring, preview::Preview, scope,
    select::{Select, Selection},
    testing::{Log, Seen, show},
};

fn spec() -> MenuSpec {
    MenuSpec::new("菜单", vec![MenuGroup::new(vec![
        MenuItem::new("page", "更多").inside(vec![MenuGroup::new(vec![MenuItem::new("one", "一")])]),
        MenuItem::new("keep", "显示").checked(false).stays(),
        MenuItem::new("off", "不可用").disabled(true),
    ])])
}

fn select() -> Select {
    Select::new("choice", "下拉", [Opt::new("one", "一"), Opt::new("two", "二")]).value("one")
}

fn sample(cx: &mut VisualTestContext) -> MenuSample {
    cx.update(|window, cx| MenuSample::take(window, cx))
}

#[gpui::test]
fn a_whole_cycle_between_frames_only_invalidates_the_original_window(cx: &mut TestAppContext) {
    let a = cx.add_empty_window().update(|window, _| window.window_handle());
    let b = cx.add_empty_window().update(|window, _| window.window_handle());
    let missing = a.update(cx, |_, window, cx| MenuSample::take(window, cx)).unwrap();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let before = a.update(cx, |_, window, cx| MenuSample::take(window, cx)).unwrap();
    let other = b.update(cx, |_, window, cx| MenuSample::take(window, cx)).unwrap();
    a.update(cx, |_, window, cx| {
        assert_eq!(missing.check(window, cx), Invalid);
        assert_eq!(other.check(window, cx), Invalid);
        let menu = cx.new(Menu::new);
        menu.update(cx, |menu, cx| menu.open(spec(), Bounds::default(), window, cx));
        assert_eq!(before.check(window, cx), Open);
        let during = MenuSample::take(window, cx);
        menu.update(cx, |menu, cx| menu.open(spec(), Bounds::default(), window, cx));
        assert_eq!(MenuSample::take(window, cx).sequence(), Some(3));
        menu.update(cx, |menu, cx| menu.open(MenuSpec::default(), Bounds::default(), window, cx));
        assert_eq!(before.check(window, cx), Changed);
        assert_eq!(during.check(window, cx), Changed);
        let next = MenuSample::take(window, cx);
        assert_eq!(next.sequence(), Some(4));
        menu.update(cx, |menu, cx| {
            menu.close(window, cx);
            menu.open(MenuSpec::default(), Bounds::default(), window, cx);
        });
        assert_eq!(next.check(window, cx), Idle);
    }).unwrap();
    b.update(cx, |_, window, cx| {
        assert_eq!(other.check(window, cx), Idle);
        assert_eq!(before.check(window, cx), Invalid);
    }).unwrap();
    a.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
    assert_eq!(before.sequence(), None);
}

#[gpui::test]
fn pages_search_and_old_dismissals_do_not_end_a_new_menu(cx: &mut TestAppContext) {
    let menu = cx.update(|cx| cx.new(Menu::new));
    let drawn = menu.clone();
    let stack = PopupStack::default();
    let layers = stack.clone();
    let cx = show(cx, move |_, cx| {
        layers.clear();
        scope(Theme::of(cx), drawn.clone()).track_popups(Some(layers.clone()))
    });
    cx.update(|window, cx| menu.update(cx, |menu, cx| menu.open(spec(), Bounds::default(), window, cx)));
    cx.redraw();
    cx.keys("home right");
    cx.need(Role::Button, "返回 更多");
    cx.keys("escape down enter");
    cx.need(Role::MenuItemCheckBox, "显示");
    cx.update(|window, cx| {
        let mut updated = spec();
        updated.groups[0].items[1].disabled = true;
        menu.update(cx, |menu, cx| menu.respec(updated, cx));
        assert_eq!(MenuSample::take(window, cx).sequence(), Some(1));
        menu.update(cx, |menu, cx| menu.open(spec().search(), Bounds::default(), window, cx));
        assert!(stack.dismiss(window, cx));
        assert!(menu.read(cx).is_open());
        assert_eq!(MenuSample::take(window, cx).sequence(), Some(3));
    });
    cx.redraw();
    cx.simulate_input("一");
    cx.redraw();
    assert_eq!(sample(cx).sequence(), Some(3));
    cx.keys("escape");
    assert_eq!(sample(cx).sequence(), Some(4));
}

#[gpui::test]
fn a_select_outlives_an_overlapping_menu_and_reports_finish_after_cleanup(cx: &mut TestAppContext) {
    let log = Log::default();
    let heard = log.clone();
    let cx = show(cx, move |_, _| {
        let heard = heard.clone();
        select().on_selection(move |event, window, cx| {
            let kind = match event {
                Selection::Opened => "打开",
                Selection::Cancelled => "取消",
                Selection::Reselected(_) => "重选",
                Selection::Changed(_) => "更改",
            };
            heard.add((kind, MenuSample::take(window, cx).check(window, cx)));
        })
    });
    let start = sample(cx);
    cx.keys("tab enter");
    cx.update(|window, cx| {
        let menu = cx.new(Menu::new);
        menu.update(cx, |menu, cx| {
            menu.open(spec(), Bounds::default(), window, cx);
            menu.close(window, cx);
            menu.close(window, cx);
        });
        assert_eq!(start.check(window, cx), Open);
        assert_eq!(MenuSample::take(window, cx).sequence(), Some(3));
    });
    cx.keys("enter");
    assert_eq!(cx.update(|window, cx| start.check(window, cx)), Changed);
    cx.keys("enter down enter enter escape");
    assert_eq!(log.take(), [("打开", Open), ("重选", Idle), ("打开", Open), ("更改", Idle), ("打开", Open), ("取消", Idle)]);
    assert_eq!(sample(cx).sequence(), Some(8));
}

#[gpui::test]
fn a_dismissal_saved_by_an_old_layer_cannot_cancel_the_reopened_select(cx: &mut TestAppContext) {
    let first = PopupStack::default();
    let old = first.clone();
    let keep = Rc::new(Cell::new(true));
    let current = keep.clone();
    let cx = show(cx, move |_, cx| {
        let stack = current.get().then(|| {
            old.clear();
            old.clone()
        });
        scope(Theme::of(cx), select()).track_popups(stack)
    });
    cx.keys("tab enter");
    cx.need(Role::ListBoxOption, "一");
    keep.set(false);
    cx.keys("escape enter");
    cx.update(|window, cx| {
        assert!(first.dismiss(window, cx));
        let now = MenuSample::take(window, cx);
        assert_eq!(now.sequence(), Some(3));
        assert_eq!(now.check(window, cx), Open);
    });
    cx.simulate_click(gpui::point(gpui::px(320.0), gpui::px(370.0)), gpui::Modifiers::default());
    cx.redraw();
    assert_eq!(sample(cx).sequence(), Some(4));
}

#[gpui::test]
fn disabling_or_removing_a_select_and_losing_activation_finish_once(cx: &mut TestAppContext) {
    let mode = Rc::new(Cell::new(0));
    let rendering = mode.clone();
    let cx = show(cx, move |_, _| {
        div().children((rendering.get() != 2).then(|| select().disabled(rendering.get() == 1)))
    });
    cx.press(Role::ComboBox, "下拉");
    mode.set(1);
    cx.redraw();
    cx.redraw();
    assert_eq!(sample(cx).sequence(), Some(2));
    mode.set(0);
    cx.press(Role::ComboBox, "下拉");
    mode.set(2);
    cx.redraw();
    cx.redraw();
    assert_eq!(sample(cx).sequence(), Some(4));
    mode.set(0);
    cx.press(Role::ComboBox, "下拉");
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.deactivate_window();
    assert_eq!(sample(cx).sequence(), Some(6));
}

#[gpui::test]
fn measuring_and_previews_leave_no_session_and_releasing_a_keyless_menu_ends_it(cx: &mut TestAppContext) {
    let menu = cx.update(|cx| cx.new(Menu::new));
    let cx = show(cx, |_, _| Preview::new("preview", "预览", (300.0, 80.0), |window, cx| {
        let still = cx.new(Menu::new);
        still.update(cx, |menu, cx| menu.open(spec(), Bounds::default(), window, cx));
        div().child(still).child(select()).into_any_element()
    }));
    cx.redraw();
    assert_eq!(sample(cx).sequence(), Some(0));
    cx.update(|window, cx| {
        measuring(window, cx, |window, cx| {
            menu.update(cx, |menu, cx| menu.open(spec(), Bounds::default(), window, cx));
            assert!(!menu.read(cx).is_open());
        });
        menu.update(cx, |menu, cx| menu.open(spec(), Bounds::default(), window, cx));
        measuring(window, cx, |window, cx| menu.update(cx, |menu, cx| menu.close(window, cx)));
        assert_eq!(MenuSample::take(window, cx).sequence(), Some(1));
    });
    drop(menu);
    cx.redraw();
    let next = sample(cx);
    assert_eq!(next.sequence(), Some(2));
    assert_eq!(cx.update(|window, cx| next.check(window, cx)), Idle);
}
