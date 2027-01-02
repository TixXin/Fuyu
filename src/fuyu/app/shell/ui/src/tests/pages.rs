use app_shell_core::{
    arbiter::attention::{Cause, DISMISSALS, Refused},
    open::session::OpenedBy,
    settings::IslandSettings,
};
use gpui::{SharedString, TestAppContext, point, px};

use super::{Bench, bench, page};
use crate::{Deed, Face, HeaderEntry, PageEntry, Standing};

fn opened(cx: &mut TestAppContext) -> Bench<'_> {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(1_000);
    bench
}

fn seen(key: &'static str, seen: bool) -> Deed {
    Deed::PageSeen {
        key: key.into(),
        seen,
    }
}

#[gpui::test]
fn tabs_arrows_and_shortcuts_turn_the_page(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    assert_eq!(bench.active().as_deref(), Some("a"));
    bench.press("page c");
    assert_eq!(bench.active().as_deref(), Some("c"));
    bench.press("上一页：page b");
    assert_eq!(bench.active().as_deref(), Some("b"));
    assert_eq!(bench.face(), Face::Panel);
    bench.press("下一页：page c");
    assert_eq!(bench.active().as_deref(), Some("c"));
    for (key, page) in [
        ("alt-1", "a"),
        ("right", "b"),
        ("left", "a"),
        ("ctrl-tab", "b"),
        ("ctrl-shift-tab", "a"),
    ] {
        bench.keys(key);
        assert_eq!(bench.active().as_deref(), Some(page), "{key}");
    }
    assert_eq!(bench.face(), Face::Panel);
    bench.keys("up");
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn every_choice_of_modifiers_turns_to_a_page_with_a_digit(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    let mac = cfg!(target_os = "macos");
    for (choice, second, third) in [
        ("Alt", "alt-2", "alt-3"),
        ("Ctrl", "ctrl-2", "ctrl-3"),
        ("Ctrl+Alt", "ctrl-alt-2", "ctrl-alt-3"),
        ("Alt+Shift", if mac { "alt-@" } else { "alt-shift-2" }, if mac { "alt-#" } else { "alt-shift-3" }),
        ("Ctrl+Shift", if mac { "ctrl-@" } else { "ctrl-shift-2" }, if mac { "ctrl-#" } else { "ctrl-shift-3" }),
    ] {
        let settings = IslandSettings {
            digits: choice.into(),
            ..crate::tests::plain()
        };
        bench.ask(|island, window, cx| {
            island.set_settings(settings, cx);
            island.go("a", window, cx);
        });
        for (key, page) in [(second, "b"), (third, "c")] {
            bench.keys(key);
            assert_eq!(bench.active().as_deref(), Some(page), "{key} for {choice}");
        }
    }
}

#[gpui::test]
fn arrows_stay_in_a_filled_text_box_and_leave_an_empty_one(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    let pages = vec![page("a"), page("box"), page("c")];
    bench.ask(|island, window, cx| {
        island.set_pages(pages, cx);
        island.go("box", window, cx);
    });
    bench.wait(1_000);
    bench.keys("h i");
    for key in ["right", "left", "left", "left", "up"] {
        bench.keys(key);
        assert_eq!(bench.active().as_deref(), Some("box"), "{key}");
        assert_eq!(bench.face(), Face::Panel, "{key}");
    }
    bench.keys("delete delete right");
    assert_eq!(bench.active().as_deref(), Some("c"));
}

#[gpui::test]
fn keys_still_arrive_after_leaving_a_page_that_held_the_focus(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    let pages = vec![page("a"), page("box"), page("c")];
    bench.ask(|island, window, cx| {
        island.set_pages(pages, cx);
        island.go("box", window, cx);
    });
    bench.wait(1_000);
    for (key, page) in [("ctrl-tab", "c"), ("ctrl-tab", "a"), ("ctrl-tab", "box"), ("ctrl-shift-tab", "a"), ("alt-3", "c")] {
        bench.keys(key);
        bench.wait(1_000);
        assert_eq!(bench.active().as_deref(), Some(page), "{key} to {page}");
    }
}

#[gpui::test]
fn the_host_hears_which_page_is_on_screen(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    let last = |key: &'static str| Deed::LastPage { key: key.into() };
    assert_eq!(bench.deeds(), [last("a"), seen("a", true)]);
    bench.ask(|island, window, cx| island.go("b", window, cx));
    assert_eq!(
        bench.deeds(),
        [last("b"), seen("a", false), seen("b", true)]
    );
    bench.ask(|island, window, cx| island.fold(window, cx));
    assert_eq!(bench.deeds(), [seen("b", false)]);
}

#[gpui::test]
fn it_opens_where_it_was_left_and_forgets_a_page_that_is_gone(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.ask(|island, window, cx| {
        island.go("b", window, cx);
        island.fold(window, cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    assert_eq!(bench.active().as_deref(), Some("b"));
    bench.ask(|island, _, cx| island.set_pages(vec![page("a"), page("c")], cx));
    assert_eq!(bench.active().as_deref(), Some("a"));
    bench.ask(|island, _, cx| island.set_pages(Vec::new(), cx));
    assert_eq!(bench.face(), Face::Panel);
    assert!(bench.shows("暂无可显示的页面"));
    assert!(!bench.shows("打开设置"));
}

#[gpui::test]
fn hidden_pages_offer_settings_without_revealing_or_reopening_a_page(cx: &mut TestAppContext) {
    use app_shell_core::pages::layout::{Dock, Sides};

    let mut settings = crate::tests::plain();
    settings.layout.hidden = vec!["a".into(), "b".into(), "c".into()];
    settings.layout.set_dock("a", Dock::Left);
    settings.layout.set_dock("missing", Dock::Right);
    let mut bench = super::bench_with(cx, settings);
    bench.ask(|island, window, cx| {
        island.set_sides(Sides { left: true, right: true }, cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    bench.wait(1_000);
    assert!(bench.shows("所有页面都已隐藏"));
    assert!(!bench.shows("page a"));
    bench.press("打开设置");
    assert_eq!(bench.host.settings.get(), 1);
    assert_eq!(bench.active(), None);
    assert!(bench.deeds().is_empty());
    bench.ask(|island, _, cx| island.set_pages(Vec::new(), cx));
    assert!(bench.shows("暂无可显示的页面"));
    assert!(!bench.shows("打开设置"));
}

#[gpui::test]
fn only_enabled_wings_with_visible_pages_are_named(cx: &mut TestAppContext) {
    use app_shell_core::pages::layout::{Dock, Sides};

    let mut settings = crate::tests::plain();
    settings.layout.set_dock("a", Dock::Left);
    settings.layout.set_dock("b", Dock::Right);
    settings.layout.set_hidden("c", true);
    settings.layout.set_hidden("removed", true);
    let mut bench = super::bench_with(cx, settings);
    bench.ask(|island, window, cx| {
        island.set_sides(Sides { left: true, right: true }, cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    bench.wait(1_000);
    assert!(bench.nodes().iter().any(|node| {
        node.label() == Some("页面在左右两翼") && node.description() == Some("其余页面已隐藏")
    }));
    assert!(!bench.shows("page c"));
    for (key, location) in [("a", "页面在左翼"), ("b", "页面在右翼")] {
        bench.ask(|island, _, cx| island.set_pages(vec![page(key)], cx));
        assert!(bench.nodes().iter().any(|node| {
            node.label() == Some(location) && node.description().is_none()
        }));
        assert!(!bench.shows("打开设置"));
    }
    assert!(bench.deeds().is_empty());
    bench.ask(|island, _, cx| island.set_sides(Sides { left: true, right: false }, cx));
    assert!(bench.shows("inside b"));
    assert_eq!(bench.deeds(), [seen("b", true)]);
}

#[gpui::test]
fn a_page_whose_plugin_is_not_there_says_so_and_can_be_retried(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    let standing = |standing| {
        vec![PageEntry {
            standing,
            ..page("a")
        }]
    };
    bench.ask(|island, _, cx| island.set_pages(standing(Standing::Starting), cx));
    assert!(bench.shows("加载中") && !bench.shows("inside a"));
    bench.ask(|island, _, cx| island.set_pages(standing(Standing::Stuck), cx));
    assert!(bench.shows("没反应"));
    bench.deeds();
    bench.press("重试");
    let retry = Deed::Retry { plugin: "a".into() };
    assert_eq!(bench.deeds(), [retry]);
}

#[gpui::test]
fn a_plugin_opens_only_its_own_page_and_loses_that_when_it_is_folded_away(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let jump = |bench: &mut Bench<'_>, page: &str| {
        bench.ask(|island, window, cx| island.jump("b", page, Cause::Plugin, window, cx))
    };
    assert_eq!(jump(&mut bench, "a"), Err(Refused::NotItsPage));
    assert_eq!(bench.face(), Face::Bar);
    for _ in 0..DISMISSALS {
        assert_eq!(jump(&mut bench, "b"), Ok(()));
        assert_eq!(bench.active().as_deref(), Some("b"));
        bench.ask(|island, window, cx| island.fold(window, cx));
    }
    assert_eq!(jump(&mut bench, "b"), Err(Refused::Demoted));
}

fn request_page(bench: &mut Bench<'_>, plugin: &str, page: &str) -> Result<(), Refused> {
    bench.ask(|island, window, cx| island.jump(plugin, page, Cause::Plugin, window, cx))
}

#[gpui::test]
fn a_held_page_keeps_its_scroll_and_visibility_until_a_fresh_request(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.ask(|island, _, cx| {
        let sibling = PageEntry {
            plugin: "a".into(),
            ..page("second")
        };
        island.set_pages(vec![tall("a"), sibling, page("b")], cx);
        island.hold_page("a", true, cx);
    });
    bench.redraw();
    bench.wheel(point(px(500.0), px(200.0)), -300.0);
    let offset = |bench: &mut Bench<'_>| bench.ask(|island, _, _| island.scroll.offset());
    let before = offset(&mut bench);
    assert!(before.y < px(-100.0));
    bench.deeds();
    assert_eq!(request_page(&mut bench, "b", "a"), Err(Refused::NotItsPage));
    assert_eq!(request_page(&mut bench, "b", "gone"), Err(Refused::NotItsPage));
    assert_eq!(request_page(&mut bench, "a", "a"), Ok(()));
    assert_eq!(
        request_page(&mut bench, "a", "second"),
        Err(Refused::CurrentPageHeld)
    );
    assert_eq!(request_page(&mut bench, "b", "b"), Err(Refused::CurrentPageHeld));
    assert_eq!(offset(&mut bench), before);
    bench.ask(|island, _, cx| island.hold_page("a", false, cx));
    bench.wait(1_000);
    assert_eq!(bench.active().as_deref(), Some("a"));
    assert_eq!(bench.deeds(), []);
    assert_eq!(request_page(&mut bench, "b", "b"), Ok(()));
    assert_eq!(bench.active().as_deref(), Some("b"));
    assert_eq!(
        bench.deeds(),
        [Deed::LastPage { key: "b".into() }, seen("a", false), seen("b", true)]
    );
}

#[gpui::test]
fn only_a_fresh_user_event_can_jump_past_a_hold(cx: &mut TestAppContext) {
    use app_shell_core::arbiter::{attention::USER_EVENT_MS, desk::Wishes};

    let mut bench = opened(cx);
    let at = bench.ask(|island, _, cx| {
        let mut wishes = Wishes::default();
        wishes.sources_off.insert(("b".into(), "muted".into()));
        wishes.sources_on.insert(("b".into(), "enabled".into()));
        island.set_wishes(wishes);
        island.hold_page("a", true, cx);
        crate::island::now(cx)
    });
    let mut jump = |cause| bench.ask(|island, window, cx| island.jump("b", "b", cause, window, cx));
    assert_eq!(jump(Cause::Source("muted".into())), Err(Refused::SwitchedOff));
    assert_eq!(jump(Cause::Source("enabled".into())), Err(Refused::CurrentPageHeld));
    let stale = Cause::UserEvent { at: at - USER_EVENT_MS - 1.0 };
    assert_eq!(jump(stale), Err(Refused::CurrentPageHeld));
    assert_eq!(jump(Cause::UserEvent { at }), Ok(()));
    assert_eq!(bench.active().as_deref(), Some("b"));
}

#[gpui::test]
fn typing_continues_after_a_blocked_jump_and_the_user_can_still_turn(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.ask(|island, window, cx| {
        island.set_pages(vec![page("a"), page("box"), page("c")], cx);
        island.go("box", window, cx);
        island.hold_page("box", true, cx);
    });
    bench.wait(1_000);
    bench.press("search box");
    bench.keys("a");
    let focus = bench.cx.update(|window, cx| window.focused(cx));
    assert!(focus.is_some());
    assert_eq!(request_page(&mut bench, "c", "c"), Err(Refused::CurrentPageHeld));
    assert_eq!(bench.cx.update(|window, cx| window.focused(cx)), focus);
    bench.keys("b");
    let nodes = bench.nodes();
    let editor = nodes.iter().find(|n| n.label() == Some("search box")).unwrap();
    assert_eq!(editor.value(), Some("ab"));
    bench.keys("ctrl-tab");
    assert_eq!(bench.active().as_deref(), Some("c"));
    assert_eq!(request_page(&mut bench, "a", "a"), Ok(()));
    assert_eq!(bench.active().as_deref(), Some("a"));
}

#[gpui::test]
fn a_background_request_leaves_the_menu_for_the_user_to_close(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.ask(|island, window, cx| {
        island.set_pages(vec![page("menu"), page("b")], cx);
        island.go("menu", window, cx);
        island.hold_page("menu", true, cx);
    });
    bench.wait(1_000);
    bench.press("low button");
    assert!(bench.shows("long menu"));
    assert_eq!(request_page(&mut bench, "b", "b"), Err(Refused::CurrentPageHeld));
    assert!(bench.shows("long menu"));
    bench.keys("escape");
    assert!(!bench.shows("long menu"));
    assert_eq!(bench.active().as_deref(), Some("menu"));
    bench.press("收起");
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    assert_eq!(request_page(&mut bench, "b", "b"), Ok(()));
    assert_eq!(bench.active().as_deref(), Some("b"));
}

#[gpui::test]
fn a_hold_does_not_swallow_approval_buttons_or_a_notice_click(cx: &mut TestAppContext) {
    use super::banner::{answers, approval};

    let mut bench = opened(cx);
    bench.ask(|island, _, cx| island.hold_page("a", true, cx));
    for action in ["deny", "allow"] {
        bench.ask(|island, window, cx| island.notify_user(approval(action), window, cx));
        bench.wait(1_000);
        bench.wait(1_000);
        bench.deeds();
        assert_eq!(request_page(&mut bench, "b", "b"), Err(Refused::CurrentPageHeld));
        assert!(bench.deeds().is_empty());
        bench.press(action);
        assert_eq!(answers(&bench), [action]);
        assert_eq!(bench.active().as_deref(), Some("a"));
    }
    bench.ask(|island, window, cx| island.notify_user(super::notice("c", "next"), window, cx));
    bench.wait(500);
    bench.press("title next");
    assert_eq!(bench.active().as_deref(), Some("c"));
}

#[gpui::test]
fn a_hold_respects_quiet_and_does_not_follow_a_reinstalled_page(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.ask(|island, window, cx| {
        island.hold_page("a", true, cx);
        island.set_quiet(true, window, cx);
    });
    assert_eq!(request_page(&mut bench, "b", "b"), Err(Refused::Quiet));
    bench.ask(|island, window, cx| {
        island.set_quiet(false, window, cx);
        island.open_at(Some("b"), OpenedBy::Shortcut, window, cx);
    });
    assert_eq!(bench.active().as_deref(), Some("b"));
    bench.ask(|island, window, cx| {
        island.set_pages(vec![page("b")], cx);
        island.set_pages(vec![page("a"), page("b")], cx);
        island.go("a", window, cx);
    });
    assert_eq!(request_page(&mut bench, "b", "b"), Ok(()));
    bench.ask(|island, window, cx| {
        island.hold_page("b", true, cx);
        island.plugin_stopped("b", window, cx);
    });
    assert_eq!(request_page(&mut bench, "a", "a"), Ok(()));
}

fn tall(key: &'static str) -> PageEntry {
    PageEntry {
        title: "tall".into(),
        ..page(key)
    }
}

#[gpui::test]
fn the_up_key_first_goes_back_to_the_top_of_the_page(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.ask(|island, window, cx| {
        island.set_pages(vec![tall("a"), page("b")], cx);
        island.go("a", window, cx);
    });
    bench.redraw();
    bench.wheel(point(px(500.0), px(200.0)), -300.0);
    assert!(bench.ask(|island, _, _| island.scroll.offset().y) < px(-100.0));
    bench.keys("up");
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.ask(|island, _, _| island.scroll.offset().y), px(0.0));
    bench.keys("up");
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn one_page_alone_has_nothing_beside_it(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    assert!(bench.shows("下一页：page b") && bench.shows("上一页：page c"));
    bench.ask(|island, _, cx| island.set_pages(vec![page("a")], cx));
    assert!(!bench.shows("下一页：page a"));
}

#[gpui::test]
fn the_settings_button_is_there_with_and_without_pages(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    bench.press("设置");
    bench.ask(|island, _, cx| island.set_pages(Vec::new(), cx));
    bench.wait(1_000);
    bench.press("设置");
    assert_eq!(bench.host.settings.get(), 2);
}

#[gpui::test]
fn a_header_button_shows_only_on_its_pages_and_the_host_hears_which_ones_show(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx);
    let header = |key: &'static str, pages: &[&'static str]| HeaderEntry {
        key: key.into(),
        plugin: key.into(),
        pages: pages.iter().map(|page| (*page).into()).collect(),
    };
    let headers = vec![header("all", &[]), header("only", &["b"])];
    bench.ask(|island, _, cx| island.set_headers(headers, cx));
    assert!(bench.host.headers.take().is_empty());
    bench.ask(|island, window, cx| island.open_at(Some("a"), OpenedBy::Click, window, cx));
    bench.wait(1_000);
    assert!(bench.shows("header all") && !bench.shows("header only"));
    bench.ask(|island, window, cx| island.go("b", window, cx));
    assert!(bench.shows("header all") && bench.shows("header only"));
    bench.ask(|island, window, cx| island.plugin_stopped("all", window, cx));
    assert!(!bench.shows("header all") && bench.shows("header only"));
    bench.ask(|island, window, cx| island.fold(window, cx));
    let seen = |keys: &[&'static str]| {
        keys.iter()
            .map(|key| SharedString::from(*key))
            .collect::<Vec<_>>()
    };
    let heard = [&["all"][..], &["only", "all"], &["only"], &[]].map(seen);
    assert_eq!(bench.host.headers.take(), heard);
}

#[gpui::test]
fn hiding_a_manual_panel_stops_and_restores_the_page_and_header(cx: &mut TestAppContext) {
    let mut bench = super::bench_with(cx, IslandSettings {
        collapse: app_shell_core::open::collapse::CollapseMode::Manual,
        ..crate::tests::plain()
    });
    bench.ask(|island, window, cx| {
        island.set_headers(vec![HeaderEntry { key: "all".into(), plugin: "one".into(), pages: Vec::new() }], cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    bench.wait(1000);
    bench.deeds();
    bench.host.headers.take();
    bench.ask(|island, window, cx| island.show(false, window, cx));
    assert!(bench.deeds().contains(&seen("a", false)));
    assert_eq!(bench.host.headers.take(), [Vec::<SharedString>::new()]);
    bench.ask(|island, window, cx| island.show(true, window, cx));
    assert!(bench.deeds().contains(&seen("a", true)));
    assert_eq!(bench.host.headers.take(), [vec![SharedString::from("all")]]);
}

#[gpui::test]
fn page_arrows_stay_inside_the_panel_at_every_corner_radius(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    for radius in [8.0, 20.0, 32.0] {
        let settings = IslandSettings {
            corner_radius: radius,
            ..crate::tests::plain()
        };
        bench.ask(|island, _, cx| island.set_settings(settings, cx));
        bench.redraw();
        let (panel_left, _, panel_right, _) = bench.sides("浮屿").expect("island");
        let (prev_left, _, prev_right, _) = bench.sides("上一页：page c").expect("previous arrow");
        let (next_left, _, next_right, _) = bench.sides("下一页：page b").expect("next arrow");
        assert!(prev_left >= panel_left + 3.0, "radius {radius}: prev {prev_left} vs {panel_left}");
        assert!(prev_right - prev_left >= 16.0, "radius {radius}: prev width");
        assert!(next_right <= panel_right - 3.0, "radius {radius}: next {next_right} vs {panel_right}");
        assert!(next_right - next_left >= 16.0, "radius {radius}: next width");
    }
}

#[gpui::test]
fn a_single_trackpad_swipe_turns_only_one_panel_page(cx: &mut TestAppContext) {
    let mut bench = opened(cx);
    let (left, top, right, bottom) = bench.sides("浮屿").expect("island");
    let center = point(px(((left + right) / 2.0) as f32), px(((top + bottom) / 2.0) as f32));
    let send = |bench: &mut Bench<'_>, phase: gpui::TouchPhase, dx: f32| {
        bench.cx.simulate_event(gpui::ScrollEvent {
            position: center,
            delta: gpui::ScrollDelta::Pixels(point(px(dx), px(0.0))),
            touch_phase: phase,
            ..gpui::ScrollEvent::default()
        });
        bench.wait(16);
    };
    send(&mut bench, gpui::TouchPhase::Started, 0.0);
    send(&mut bench, gpui::TouchPhase::Started, -16.0);
    send(&mut bench, gpui::TouchPhase::Moved, -32.0);
    send(&mut bench, gpui::TouchPhase::Moved, -48.0);
    send(&mut bench, gpui::TouchPhase::Moved, -36.0);
    send(&mut bench, gpui::TouchPhase::Ended, 0.0);
    for dx in [-10.0, -24.0, -34.0, -28.0, 3.0, -20.0, -36.0, -40.0, -24.0] {
        send(&mut bench, gpui::TouchPhase::Moved, dx);
    }
    assert_eq!(bench.active().as_deref(), Some("b"));

    send(&mut bench, gpui::TouchPhase::Started, 0.0);
    send(&mut bench, gpui::TouchPhase::Started, -25.0);
    send(&mut bench, gpui::TouchPhase::Moved, -40.0);
    send(&mut bench, gpui::TouchPhase::Moved, -40.0);
    send(&mut bench, gpui::TouchPhase::Ended, 0.0);
    assert_eq!(bench.active().as_deref(), Some("c"));
}
