use gpui::{Modifiers, TestAppContext, VisualTestContext, point, px};

use super::*;
use crate::{control::Opt, input::{MenuActivity, MenuSample}, measuring, select::Select, testing::{Log, Seen, show}, text::Text};

fn opened(cx: &mut TestAppContext, how: How) -> (Log<bool>, &mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        let inner = |_: &mut Window, _: &mut App| {
            div().child(Text::plain("words", "里面")).child(Select::new("pick", "标签", [Opt::new("a", "甲"), Opt::new("b", "乙")])).into_any_element()
        };
        let made = if how == How::Click { Popover::button("tags", Button::new("open", "标签"), inner) } else { Popover::new("tags", Text::plain("t", "看"), inner) };
        div().child(made.name("标签卡").how(how).on_open(move |open, _, _| log.add(open)))
    });
    (log, cx)
}

const AWAY: gpui::Point<Pixels> = point(px(340.0), px(390.0));
const ON: gpui::Point<Pixels> = point(px(8.0), px(8.0));

#[gpui::test]
fn a_click_opens_it_and_a_click_outside_closes_it(cx: &mut TestAppContext) {
    let (log, cx) = opened(cx, How::Click);
    cx.press(Role::Button, "标签");
    cx.need(Role::Dialog, "标签卡");
    cx.simulate_click(AWAY, Modifiers::default());
    assert!(cx.node(Role::Dialog, "标签卡").is_none());
    assert_eq!(log.take(), [true, false]);
}

#[gpui::test]
fn escape_closes_it_and_the_focus_goes_back(cx: &mut TestAppContext) {
    let (_, cx) = opened(cx, How::Click);
    cx.keys("tab");
    let before = cx.update(|window, cx| window.focused(cx));
    cx.press(Role::Button, "标签");
    cx.redraw();
    assert_ne!(cx.update(|window, cx| window.focused(cx)), before);
    cx.keys("escape");
    assert!(cx.node(Role::Dialog, "标签卡").is_none());
    assert_eq!(cx.update(|window, cx| window.focused(cx)), before);
}

#[gpui::test]
fn picking_in_a_list_inside_does_not_close_it(cx: &mut TestAppContext) {
    let (_, cx) = opened(cx, How::Click);
    cx.press(Role::Button, "标签");
    cx.press(Role::ComboBox, "标签");
    cx.press(Role::ListBoxOption, "乙");
    cx.need(Role::Dialog, "标签卡");
}

#[gpui::test]
fn resting_the_mouse_opens_it_and_leaving_closes_it(cx: &mut TestAppContext) {
    let (log, cx) = opened(cx, How::Hover);
    cx.simulate_mouse_move(AWAY, None, Modifiers::default());
    cx.redraw();
    log.take();
    cx.simulate_mouse_move(ON, None, Modifiers::default());
    assert!(cx.node(Role::Tooltip, "标签卡").is_none());
    cx.wait(250);
    cx.need(Role::Tooltip, "标签卡");
    cx.simulate_mouse_move(point(px(20.0), px(60.0)), None, Modifiers::default());
    cx.wait(400);
    cx.need(Role::Tooltip, "标签卡");
    cx.simulate_mouse_move(AWAY, None, Modifiers::default());
    cx.wait(400);
    assert!(cx.node(Role::Tooltip, "标签卡").is_none());
}

#[gpui::test]
fn it_shows_only_while_held(cx: &mut TestAppContext) {
    let (log, cx) = opened(cx, How::Hold);
    cx.simulate_mouse_down(ON, MouseButton::Left, Modifiers::default());
    cx.wait(200);
    assert!(cx.node(Role::Tooltip, "标签卡").is_none());
    cx.wait(200);
    cx.need(Role::Tooltip, "标签卡");
    cx.simulate_mouse_up(ON, MouseButton::Left, Modifiers::default());
    assert!(cx.node(Role::Tooltip, "标签卡").is_none());
    assert_eq!(log.take(), [true, false]);
}

#[gpui::test]
fn in_the_middle_it_is_held_open_from_outside(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        Popover::middle("details", true, |_, _| Text::plain("words", "里面").into_any_element()).name("详情").on_open(move |open, _, _| log.add(open))
    });
    cx.need(Role::Dialog, "详情");
    cx.simulate_click(point(px(4.0), px(4.0)), Modifiers::default());
    assert_eq!(log.take(), [false]);
    cx.need(Role::Dialog, "详情");
}

#[gpui::test]
fn a_click_outside_gives_the_focus_back(cx: &mut TestAppContext) {
    let (_, cx) = opened(cx, How::Click);
    cx.keys("tab");
    let before = cx.update(|window, cx| window.focused(cx));
    cx.press(Role::Button, "标签");
    assert_eq!(cx.need(Role::Button, "标签").is_expanded(), Some(true));
    cx.simulate_click(AWAY, Modifiers::default());
    assert_eq!(cx.need(Role::Button, "标签").is_expanded(), Some(false));
    assert_eq!(cx.update(|window, cx| window.focused(cx)), before);
}

#[gpui::test]
fn a_button_inside_that_closes_it_gives_the_focus_back(cx: &mut TestAppContext) {
    let open = std::rc::Rc::new(std::cell::Cell::new(false));
    let held = std::rc::Rc::clone(&open);
    let cx = show(cx, move |_, _| {
        let (inner, told) = (std::rc::Rc::clone(&held), std::rc::Rc::clone(&held));
        let made = Popover::button("tags", Button::new("open", "标签"), move |_, _| {
            let inner = std::rc::Rc::clone(&inner);
            Button::new("done", "好").on_press(move |window, _| {
                inner.set(false);
                window.refresh();
            }).into_any_element()
        });
        made.name("标签卡").open(held.get()).on_open(move |open, window, _| {
            told.set(open);
            window.refresh();
        })
    });
    cx.keys("tab");
    let before = cx.update(|window, cx| window.focused(cx));
    cx.press(Role::Button, "标签");
    cx.need(Role::Dialog, "标签卡");
    cx.press(Role::Button, "好");
    assert!(cx.node(Role::Dialog, "标签卡").is_none());
    assert_eq!(cx.update(|window, cx| window.focused(cx)), before);
}

#[gpui::test]
fn middle_dialog_traps_tab_and_escape_cancels_confirmation_first(cx: &mut TestAppContext) {
    let log = Log::default();
    let closed = log.clone();
    let cx = show(cx, move |_, _| {
        let closed = closed.clone();
        div()
            .child(Button::new("outside", "外面"))
            .child(Popover::middle("modal", true, |_, _| {
                div()
                    .child(Button::new("first", "取消"))
                    .child(Button::new("second", "删除").confirm("确定删除？"))
                    .into_any_element()
            }).name("确认框").on_open(move |open, _, _| {
                if !open {
                    closed.add(());
                }
            }))
    });
    cx.keys("tab tab tab");
    assert!(cx.update(|window, cx| window.focused(cx).is_some()));
    assert!(cx.node(Role::Dialog, "确认框").is_some());
    cx.keys("shift-tab");
    assert!(cx.node(Role::Dialog, "确认框").is_some());
    cx.press(Role::Button, "删除");
    cx.need(Role::Button, "确定删除？");
    cx.keys("escape");
    assert!(log.take().is_empty());
    cx.need(Role::Dialog, "确认框");
    cx.need(Role::Button, "删除");
    cx.keys("escape");
    assert_eq!(log.take().len(), 1);
}

#[gpui::test]
fn escape_from_a_text_box_takes_back_the_question_before_it_closes(cx: &mut TestAppContext) {
    let log = Log::default();
    let closed = log.clone();
    let input = std::cell::RefCell::new(None);
    let cx = show(cx, move |window, cx| {
        use gpui::AppContext;
        let closed = closed.clone();
        let spec = crate::input::InputSpec { name: "备注".into(), ..Default::default() };
        let input = input.borrow_mut().get_or_insert_with(|| cx.new(|cx| crate::input::Input::new(spec, window, cx))).clone();
        div().child(Popover::middle("modal", true, move |_, _| {
            div()
                .child(input.clone())
                .child(Button::new("drop", "删除").shortcut("Ctrl+Enter").confirm("确定删除？"))
                .into_any_element()
        }).name("确认框").on_open(move |open, _, _| closed.add(open)))
    });
    cx.press(Role::TextInput, "备注");
    cx.wait(300);
    cx.keys("secondary-enter");
    cx.need(Role::Button, "确定删除？");
    cx.keys("escape");
    cx.need(Role::Button, "删除");
    assert!(log.take().is_empty());
    cx.keys("escape");
    assert_eq!(log.take(), [false]);
}

#[gpui::test]
fn click_popover_tracks_window_activity_isolates_shortcuts_and_closes_on_deactivation(cx: &mut TestAppContext) {
    let other = cx.add_empty_window().update(|window, _| window.window_handle());
    let hits = Log::default();
    let recorded = hits.clone();
    let cx = show(cx, move |_, _| {
        let outside = recorded.clone();
        let inside = recorded.clone();
        let popup = Popover::button("more", Button::new("open", "更多"), move |_, _| {
            Button::new("inside", "内层").shortcut("Ctrl+Alt+Y")
                .on_press({
                    let inside = inside.clone();
                    move |_, _| inside.add("inside")
                })
                .into_any_element()
        })
        .name("更多操作")
        .own_shortcuts();
        div()
            .child(Button::new("outside", "外层").shortcut("Ctrl+Alt+Y").on_press(move |_, _| outside.add("outside")))
            .child(Button::new("plain", "别处").shortcut("Ctrl+Alt+N").on_press({
                let behind = recorded.clone();
                move |_, _| behind.add("behind")
            }))
            .child(popup)
    });
    let start = cx.update(|window, cx| MenuSample::take(window, cx));
    let other_sample = cx.update(|_, cx| other.update(cx, |_, window, cx| MenuSample::take(window, cx)).unwrap());

    cx.press(Role::Button, "更多");
    cx.need(Role::Dialog, "更多操作");
    assert_eq!(cx.update(|window, cx| start.check(window, cx)), MenuActivity::Open);
    assert_eq!(cx.update(|_, cx| other.update(cx, |_, window, cx| other_sample.check(window, cx)).unwrap()), MenuActivity::Idle);

    cx.keys("secondary-alt-n");
    cx.keys("secondary-alt-y");
    assert_eq!(hits.take(), ["inside"]);

    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let before_close = cx.update(|_, cx| cx.background_executor().now());
    cx.wait(20);
    cx.deactivate_window();
    assert!(cx.node(Role::Dialog, "更多操作").is_none());
    let closed_at = cx.update(|window, cx| {
        assert_eq!(start.check(window, cx), MenuActivity::Changed);
        start.changed_at(window, cx).unwrap()
    });
    assert!(closed_at > before_close);

    cx.keys("secondary-alt-n");
    assert_eq!(hits.take(), ["behind"]);
}

#[gpui::test]
fn middle_button_popover_stays_open_on_deactivation_and_measuring_keeps_picking(cx: &mut TestAppContext) {
    struct Wrap {
        measure: bool,
        child: AnyElement,
    }
    impl gpui::Element for Wrap {
        type RequestLayoutState = ();
        type PrepaintState = ();
        fn id(&self) -> Option<ElementId> { None }
        fn source_location(&self) -> Option<&'static std::panic::Location<'static>> { None }
        fn request_layout(&mut self, _: Option<&gpui::GlobalElementId>, _: Option<&gpui::InspectorElementId>, window: &mut Window, cx: &mut App) -> (gpui::LayoutId, ()) {
            let id = if self.measure {
                measuring(window, cx, |window, cx| self.child.request_layout(window, cx))
            } else {
                self.child.request_layout(window, cx)
            };
            (id, ())
        }
        fn prepaint(&mut self, _: Option<&gpui::GlobalElementId>, _: Option<&gpui::InspectorElementId>, _: Bounds<Pixels>, (): &mut (), window: &mut Window, cx: &mut App) {
            self.child.prepaint(window, cx);
        }
        fn paint(&mut self, _: Option<&gpui::GlobalElementId>, _: Option<&gpui::InspectorElementId>, _: Bounds<Pixels>, (): &mut (), (): &mut (), window: &mut Window, cx: &mut App) {
            self.child.paint(window, cx);
        }
    }

    let measure = std::rc::Rc::new(std::cell::Cell::new(false));
    let probe = std::rc::Rc::clone(&measure);
    let cx = show(cx, move |_, _| {
        let modal = Popover::button("modal", Button::new("open-modal", "详情"), |_, _| {
            Text::plain("body", "内容").into_any_element()
        })
        .name("详情框")
        .in_the_middle()
        .into_any_element();
        Wrap { measure: probe.get(), child: modal }
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let start = cx.update(|window, cx| MenuSample::take(window, cx));

    cx.press(Role::Button, "详情");
    cx.need(Role::Dialog, "详情框");
    let opened = cx.update(|window, cx| MenuSample::take(window, cx));
    assert_eq!(cx.update(|window, cx| start.check(window, cx)), MenuActivity::Open);

    measure.set(true);
    cx.redraw();
    cx.update(|window, cx| {
        assert_eq!(MenuSample::take(window, cx).sequence(), opened.sequence());
        assert_eq!(start.check(window, cx), MenuActivity::Open);
    });

    measure.set(false);
    cx.redraw();
    cx.deactivate_window();
    cx.need(Role::Dialog, "详情框");
    assert_eq!(cx.update(|window, cx| start.check(window, cx)), MenuActivity::Open);
}

#[gpui::test]
fn opening_searchable_select_or_menu_inside_keeps_popover_open(cx: &mut TestAppContext) {
    use crate::context_menu::{ContextMenu, MenuButton, MenuGroup, MenuItem, MenuSpec};
    let picked = Log::default();
    let seen = picked.clone();
    let outside_focus: std::rc::Rc<std::cell::RefCell<Option<FocusHandle>>> = std::rc::Rc::default();
    let extra = std::rc::Rc::clone(&outside_focus);
    let cx = show(cx, move |_, _| {
        let seen = seen.clone();
        let outside = extra.borrow().clone();
        let inner = move |_: &mut Window, _: &mut App| {
            let (one, two) = (seen.clone(), seen.clone());
            div()
                .flex()
                .flex_col()
                .child(Select::new("pick", "带搜索", [Opt::new("a", "甲"), Opt::new("b", "乙")]).search(true))
                .child(MenuButton::new("more", |_, _| MenuSpec::new("更多", vec![MenuGroup::new(vec![MenuItem::new("x", "操作")])])).name("菜单钮").on_pick(move |id, _, _| one.add(id)))
                .child(ContextMenu::new("ctx", |_, _| MenuSpec::new("右键", vec![MenuGroup::new(vec![MenuItem::new("y", "右键项")])]), Text::plain("row", "右键区")).on_pick(move |id, _, _| two.add(id)))
                .into_any_element()
        };
        div()
            .child(Popover::button("pop", Button::new("open", "打开"), inner).name("外层弹层"))
            .when_some(outside, |made, handle| made.child(div().size(px(8.0)).track_focus(&handle)))
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.press(Role::Button, "打开");
    cx.need(Role::Dialog, "外层弹层");
    cx.press(Role::ComboBox, "带搜索");
    cx.redraw();
    cx.need(Role::Dialog, "外层弹层");
    cx.press(Role::ListBoxOption, "乙");
    cx.need(Role::Dialog, "外层弹层");
    cx.press(Role::Button, "菜单钮");
    cx.redraw();
    cx.need(Role::Dialog, "外层弹层");
    cx.press(Role::MenuItem, "操作");
    cx.need(Role::Dialog, "外层弹层");
    assert_eq!(picked.take(), ["x"]);
    let row = cx.need(Role::Label, "右键区").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let middle = point(px(((row.x0 + row.x1) / 2.0 / scale) as f32), px(((row.y0 + row.y1) / 2.0 / scale) as f32));
    cx.simulate_mouse_down(middle, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(middle, MouseButton::Right, Modifiers::default());
    cx.redraw();
    cx.need(Role::Dialog, "外层弹层");
    cx.press(Role::MenuItem, "右键项");
    cx.need(Role::Dialog, "外层弹层");
    assert_eq!(picked.take(), ["y"]);

    cx.update(|window, cx| {
        let handle = cx.focus_handle();
        *outside_focus.borrow_mut() = Some(handle.clone());
        window.focus(&handle, cx);
    });
    cx.redraw();
    assert!(cx.node(Role::Dialog, "外层弹层").is_none());
}
