use app_shell_core::{
    open::{collapse::CollapseMode, session::OpenedBy},
    pages::layout::{Dock, Sides},
    settings::IslandSettings,
};
use gpui::{Pixels, Point, TestAppContext, point, px};

use super::{AWAY, BAR, Bench, bench, bench_with, notice, page, trail};
use crate::{Deed, Face, PageEntry};

#[gpui::test]
fn hovering_opens_the_island_and_leaving_closes_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(BAR);
    assert!(bench.ask(|island, _, _| island.is_open()));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    assert!(bench.shows("inside a"));
    bench.move_to(AWAY);
    assert!(!bench.ask(|island, _, _| island.is_open()));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    assert!(!bench.shows("inside a"));
}

#[gpui::test]
fn the_words_stay_where_they_are_while_the_shell_grows_and_shrinks(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    let mut seen = Vec::new();
    for _ in 0..40 {
        bench.wait(16);
        seen.extend(bench.label_left("inside a"));
    }
    bench.ask(|island, window, cx| island.fold(window, cx));
    for _ in 0..10 {
        bench.wait(8);
        seen.extend(bench.label_left("inside a"));
    }
    assert!(seen.len() > 40);
    assert!(seen.iter().all(|left| *left == seen[0]), "{seen:?}");
}

#[gpui::test]
fn a_delay_is_waited_out_and_leaving_early_cancels_it(cx: &mut TestAppContext) {
    let settings = IslandSettings {
        open_delay_ms: 300.0,
        ..IslandSettings::default()
    };
    let mut bench = bench_with(cx, settings);
    bench.move_to(BAR);
    bench.wait(200);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(AWAY);
    bench.wait(500);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(BAR);
    bench.wait(300);
    bench.redraw();
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn the_click_right_after_a_hover_open_keeps_it_open(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let blank = point(px(500.0), px(25.0));
    bench.move_to(BAR);
    bench.wait(300);
    bench.click(blank);
    assert_eq!(bench.face(), Face::Panel);
    bench.click(blank);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn escape_and_a_press_outside_close_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    for by_key in [true, false] {
        bench.ask(|island, window, cx| island.unfold(OpenedBy::Shortcut, window, cx));
        bench.wait(1_000);
        assert_eq!(bench.face(), Face::Panel);
        if by_key {
            bench.keys("escape");
        } else {
            bench.ask(|island, window, cx| island.pressed_outside(window, cx));
        }
        bench.wait(1_000);
        assert_eq!(bench.face(), Face::Bar);
    }
}

#[gpui::test]
fn closing_by_hand_only_shows_a_button_and_ignores_the_rest(cx: &mut TestAppContext) {
    let settings = IslandSettings {
        collapse: CollapseMode::Manual,
        ..IslandSettings::default()
    };
    let mut bench = bench_with(cx, settings);
    bench.move_to(BAR);
    bench.wait(1_000);
    bench.move_to(AWAY);
    bench.ask(|island, window, cx| island.pressed_outside(window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    bench.press("收起");
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn an_item_on_the_bar_opens_the_page_it_belongs_to(cx: &mut TestAppContext) {
    let settings = IslandSettings {
        open_delay_ms: 900.0,
        ..IslandSettings::default()
    };
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, _, cx| {
        island.set_trail(vec![trail("x", Some("b")), trail("y", None)], cx);
    });
    bench.wait(500);
    bench.press("trail y：some words");
    assert_eq!(bench.face(), Face::Bar);
    bench.press("trail x：some words");
    assert_eq!(bench.active().as_deref(), Some("b"));
    let pressed = |key: &'static str| Deed::TrailPressed { key: key.into() };
    let deeds = bench.deeds();
    assert!(deeds.contains(&pressed("x")) && deeds.contains(&pressed("y")));
}

#[gpui::test]
fn a_key_press_does_not_look_like_the_pointer_leaving(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.move_to(BAR);
    bench.wait(1_000);
    bench.keys("right");
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn a_page_that_is_smaller_does_not_push_the_pointer_out(cx: &mut TestAppContext) {
    const LOW: Point<Pixels> = point(px(500.0), px(390.0));
    let mut bench = bench(cx);
    let tall = PageEntry {
        height: Some(412.0),
        ..page("a")
    };
    bench.ask(|island, window, cx| {
        island.set_pages(vec![tall, page("b")], cx);
        island.unfold(OpenedBy::Hover, window, cx);
    });
    bench.wait(1_000);
    bench.move_to(LOW);
    bench.ask(|island, window, cx| island.go("b", window, cx));
    bench.wait(1_000);
    assert!(bench.ask(|island, _, _| island.panel_size().height) < 390.0);
    bench.move_to(point(px(505.0), px(385.0)));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    assert!(!bench.ask(|island, _, _| island.covers((500.0, 390.0))));
    bench.move_to(point(px(500.0), px(450.0)));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn hiding_the_window_counts_as_leaving(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.move_to(BAR);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    bench.ask(|island, window, cx| {
        island.show(false, window, cx);
        island.show(false, window, cx);
    });
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.deeds();
    bench.move_to(point(px(505.0), px(12.0)));
    bench.keys("down");
    assert!(!bench.ask(|island, _, _| island.is_open()));
    bench.click(BAR);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    assert!(bench.deeds().is_empty());
    bench.move_to(AWAY);
    bench.ask(|island, window, cx| island.show(true, window, cx));
    bench.redraw();
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(BAR);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    assert!(bench.shows("inside a"));
}

#[gpui::test]
fn an_island_hidden_while_open_or_with_a_card_is_at_rest_when_shown_again(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(1_000);
    assert!(bench.shows("inside a"));
    let height = |bench: &mut Bench<'_>| bench.ask(|island, _, _| island.covers((500.0, 100.0)));
    assert!(height(&mut bench));
    bench.ask(|island, window, cx| {
        island.show(false, window, cx);
        island.fold(window, cx);
        island.show(true, window, cx);
    });
    assert!(!height(&mut bench) && !bench.shows("inside a"));
    assert_eq!(bench.face(), Face::Bar);

    bench.ask(|island, window, cx| island.notify_user(notice("a", "1"), window, cx));
    bench.wait(1_000);
    assert!(bench.shows("go 1"));
    bench.ask(|island, window, cx| {
        island.show(false, window, cx);
        island.dismiss("a", "1", window, cx);
        island.show(true, window, cx);
    });
    assert!(!bench.shows("go 1"));
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn a_page_can_ask_to_stay_open(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, _, cx| island.hold_page("a", true, cx));
    bench.move_to(BAR);
    bench.wait(1_000);
    bench.move_to(AWAY);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    bench.press("收起");
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn a_late_hold_keeps_the_page_visible_until_escape_reaches_the_panel(cx: &mut TestAppContext) {
    let mut bench = leaving(cx);
    bench.ask(|island, _, cx| island.hold_page("a", true, cx));
    bench.wait(600);
    assert_eq!(bench.face(), Face::Panel);
    assert!(bench.shows("收起") && bench.shows("inside a"));
    assert!(!bench.deeds().iter().any(|deed| matches!(deed, Deed::PageSeen { seen: false, .. })));
    bench.ask(|island, window, cx| island.pressed_outside(window, cx));
    bench.host.takes_escape.set(true);
    bench.keys("escape");
    assert_eq!(bench.face(), Face::Panel);
    bench.host.takes_escape.set(false);
    bench.keys("escape");
    assert_eq!(bench.face(), Face::Bar);
}

fn delayed() -> IslandSettings {
    IslandSettings {
        close_delay_ms: 500.0,
        ..IslandSettings::default()
    }
}

fn leaving(cx: &mut TestAppContext) -> Bench<'_> {
    let mut bench = bench_with(cx, delayed());
    bench.move_to(BAR);
    bench.wait(1_000);
    bench.move_to(AWAY);
    bench.wait(100);
    assert_eq!(bench.face(), Face::Panel);
    bench
}

#[gpui::test]
fn releasing_a_hold_needs_a_new_leave_and_a_full_delay(cx: &mut TestAppContext) {
    let mut bench = leaving(cx);
    bench.ask(|island, _, cx| island.hold_page("a", true, cx));
    bench.wait(100);
    bench.ask(|island, _, cx| island.hold_page("a", false, cx));
    bench.wait(600);
    assert_eq!(bench.face(), Face::Panel);
    assert!(!bench.shows("收起"));
    bench.move_to(BAR);
    bench.move_to(AWAY);
    bench.wait(400);
    assert_eq!(bench.face(), Face::Panel);
    bench.move_to(BAR);
    bench.wait(200);
    assert_eq!(bench.face(), Face::Panel);
    bench.move_to(AWAY);
    bench.wait(400);
    assert_eq!(bench.face(), Face::Panel);
    bench.wait(150);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn a_different_pages_hold_and_release_do_not_change_the_deadline(cx: &mut TestAppContext) {
    let mut bench = leaving(cx);
    bench.ask(|island, _, cx| {
        island.hold_page("b", true, cx);
        island.hold_page("c", true, cx);
        island.hold_page("c", false, cx);
    });
    assert!(!bench.shows("收起"));
    bench.wait(450);
    assert_eq!(bench.face(), Face::Bar);
    bench.ask(|island, window, cx| island.open_at(Some("b"), OpenedBy::Click, window, cx));
    bench.wait(1_000);
    assert!(bench.shows("收起"));
    bench.ask(|island, window, cx| island.plugin_stopped("b", window, cx));
    assert!(!bench.shows("收起"));
    bench.move_to(BAR);
    bench.move_to(AWAY);
    bench.wait(550);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn turning_or_replacing_the_page_discards_its_pending_close(cx: &mut TestAppContext) {
    let mut bench = leaving(cx);
    bench.ask(|island, window, cx| island.go("b", window, cx));
    bench.wait(600);
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.active().as_deref(), Some("b"));
    bench.move_to(BAR);
    bench.move_to(AWAY);
    bench.ask(|island, _, cx| island.set_pages(vec![page("a"), page("c")], cx));
    bench.wait(600);
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.active().as_deref(), Some("a"));
    bench.ask(|island, _, cx| {
        island.hold_page("a", true, cx);
        island.set_pages(vec![page("c")], cx);
        island.set_pages(vec![page("a"), page("c")], cx);
    });
    bench.ask(|island, window, cx| island.go("a", window, cx));
    assert!(!bench.shows("收起"));
    bench.move_to(BAR);
    bench.move_to(AWAY);
    bench.wait(550);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn hiding_and_showing_the_island_does_not_reuse_a_leave(cx: &mut TestAppContext) {
    let mut bench = leaving(cx);
    bench.ask(|island, window, cx| {
        island.show(false, window, cx);
        island.pressed_outside(window, cx);
        island.show(true, window, cx);
    });
    bench.wait(600);
    assert_eq!(bench.face(), Face::Panel);
    bench.move_to(BAR);
    bench.move_to(AWAY);
    bench.wait(550);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn a_page_override_is_checked_again_at_the_deadline(cx: &mut TestAppContext) {
    let mut bench = leaving(cx);
    let mut settings = delayed();
    settings.collapse_by_page.insert("a".into(), CollapseMode::Manual);
    bench.ask(|island, _, cx| island.set_settings(settings, cx));
    bench.wait(600);
    assert!(bench.shows("收起") && bench.shows("inside a"));
    bench.ask(|island, _, cx| island.set_settings(delayed(), cx));
    bench.wait(600);
    assert_eq!(bench.face(), Face::Panel);
    bench.ask(|island, window, cx| island.pressed_outside(window, cx));
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn fullscreen_quiet_on_another_screen_is_checked_at_the_deadline(cx: &mut TestAppContext) {
    let mut bench = leaving(cx);
    let mut settings = delayed();
    settings.scenes.quiet_in_fullscreen = true;
    bench.ask(|island, window, cx| {
        island.set_settings(settings, cx);
        island.fullscreen.somewhere = true;
        island.look_around(None, window, cx);
    });
    bench.wait(600);
    assert_eq!(bench.face(), Face::Panel);
    bench.ask(|island, window, cx| {
        island.fullscreen.somewhere = false;
        island.look_around(None, window, cx);
    });
    bench.wait(600);
    assert_eq!(bench.face(), Face::Panel);
    bench.move_to(BAR);
    bench.move_to(AWAY);
    bench.wait(550);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn changing_the_visible_pages_revokes_pending_closes(cx: &mut TestAppContext) {
    let mut bench = leaving(cx);
    let mut settings = delayed();
    settings.layout.set_hidden("a", true);
    settings.layout.docks.insert("b".into(), Dock::Left);
    bench.ask(|island, _, cx| island.set_settings(settings, cx));
    bench.wait(600);
    assert_eq!(bench.active().as_deref(), Some("b"));
    assert_eq!(bench.face(), Face::Panel);
    bench.move_to(BAR);
    bench.move_to(AWAY);
    bench.ask(|island, _, cx| island.set_sides(Sides { left: true, right: false }, cx));
    bench.wait(600);
    assert_eq!(bench.active().as_deref(), Some("c"));
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn a_returning_page_fills_the_empty_panel_and_cancels_its_pending_close(cx: &mut TestAppContext) {
    let mut settings = delayed();
    settings.layout.set_dock("a", Dock::Left);
    let mut bench = bench_with(cx, settings);
    let left = Sides { left: true, right: false };
    bench.ask(|island, _, cx| {
        island.set_pages(vec![PageEntry { height: Some(412.0), ..page("a") }], cx);
    });
    bench.move_to(BAR);
    bench.wait(1_000);
    assert!(bench.shows("inside a"));
    bench.deeds();
    bench.ask(|island, _, cx| island.set_sides(left, cx));
    assert_eq!(bench.active(), None);
    assert_eq!(bench.deeds(), [Deed::PageSeen { key: "a".into(), seen: false }]);
    bench.move_to(AWAY);
    bench.wait(100);
    bench.ask(|island, _, cx| island.set_sides(Sides::default(), cx));
    bench.wait(600);
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.active().as_deref(), Some("a"));
    assert!(bench.nodes().iter().any(|node| {
        node.role() == gpui::Role::Tab && node.label() == Some("page a") && node.is_selected() == Some(true)
    }));
    assert!(bench.shows("inside a"));
    assert_eq!(bench.ask(|island, _, _| island.panel_size().height), 412.0);
    assert_eq!(bench.deeds(), [Deed::PageSeen { key: "a".into(), seen: true }]);
}

#[gpui::test]
fn wings_return_pages_in_order_without_replacing_the_last_choice(cx: &mut TestAppContext) {
    let (a, b) = ("rust#main", "node#main");
    let mut settings = IslandSettings::default();
    settings.layout.set_dock(a, Dock::Left);
    settings.layout.set_dock(b, Dock::Right);
    settings.layout.order = vec![b.into(), a.into()];
    let mut bench = bench_with(cx, settings);
    let same_title = |key| PageEntry { title: "Library".into(), ..page(key) };
    let seen = |key: &'static str, seen| Deed::PageSeen { key: key.into(), seen };
    bench.ask(|island, window, cx| {
        island.set_pages(vec![same_title(a), same_title(b)], cx);
        island.remember_last_page(Some(a.into()));
        island.set_sides(Sides { left: true, right: true }, cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    assert_eq!(bench.active(), None);
    assert!(bench.deeds().is_empty());
    bench.ask(|island, _, cx| island.set_sides(Sides::default(), cx));
    assert_eq!(bench.active().as_deref(), Some(b));
    assert_eq!(bench.deeds(), [seen(b, true)]);
    bench.ask(|island, _, cx| island.set_sides(Sides { left: false, right: true }, cx));
    assert_eq!(bench.deeds(), [seen(b, false), seen(a, true)]);
    bench.ask(|island, _, cx| island.set_sides(Sides { left: true, right: false }, cx));
    assert_eq!(bench.deeds(), [seen(a, false), seen(b, true)]);
    bench.ask(|island, window, cx| {
        island.fold(window, cx);
        island.set_sides(Sides::default(), cx);
    });
    assert!(!bench.ask(|island, _, _| island.is_open()));
    assert_eq!(bench.deeds(), [seen(b, false)]);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    assert_eq!(bench.active().as_deref(), Some(a));
    assert_eq!(bench.deeds(), [seen(a, true)]);
}

#[gpui::test]
fn an_explicit_reminder_survives_repeated_sides_but_not_an_ordinary_reopen(cx: &mut TestAppContext) {
    let mut settings = IslandSettings::default();
    settings.layout.hidden = vec!["a".into(), "b".into(), "c".into()];
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, window, cx| island.open_page_of("b", window, cx));
    bench.wait(1_000);
    assert!(bench.shows("inside b"));
    bench.deeds();
    bench.ask(|island, _, cx| {
        island.set_pages(vec![page("a"), page("b"), page("c")], cx);
        island.set_sides(Sides::default(), cx);
    });
    assert_eq!(bench.active().as_deref(), Some("b"));
    assert!(bench.deeds().is_empty());
    bench.ask(|island, window, cx| {
        island.fold(window, cx);
        island.unfold(OpenedBy::Shortcut, window, cx);
    });
    assert_eq!(bench.active(), None);
    assert_eq!(bench.deeds(), [Deed::PageSeen { key: "b".into(), seen: false }]);
}

#[gpui::test]
fn a_returning_tab_leaves_the_held_page_and_its_scroll_alone(cx: &mut TestAppContext) {
    let mut settings = IslandSettings::default();
    settings.layout.set_dock("a", Dock::Left);
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, window, cx| {
        let tall = PageEntry { title: "tall".into(), ..page("b") };
        island.set_pages(vec![page("a"), tall], cx);
        island.set_sides(Sides { left: true, right: false }, cx);
        island.unfold(OpenedBy::Click, window, cx);
        island.hold_page("b", true, cx);
    });
    bench.wait(1_000);
    bench.wheel(point(px(500.0), px(200.0)), -300.0);
    let offset = |bench: &mut Bench<'_>| bench.ask(|island, _, _| island.scroll.offset().y);
    let before = offset(&mut bench);
    assert!(before < px(-100.0));
    bench.deeds();
    bench.ask(|island, _, cx| island.set_sides(Sides::default(), cx));
    assert!(bench.shows("page a") && bench.shows("收起"));
    assert_eq!(bench.active().as_deref(), Some("b"));
    assert_eq!(offset(&mut bench), before);
    assert!(bench.deeds().is_empty());
}

#[gpui::test]
fn a_page_returning_while_hidden_is_seen_only_when_the_island_is_shown(cx: &mut TestAppContext) {
    let mut settings = IslandSettings::default();
    settings.layout.set_dock("a", Dock::Right);
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, window, cx| {
        island.set_pages(vec![page("a")], cx);
        island.set_sides(Sides { left: false, right: true }, cx);
        island.unfold(OpenedBy::Click, window, cx);
        island.show(false, window, cx);
        island.set_sides(Sides::default(), cx);
    });
    assert!(bench.deeds().is_empty());
    bench.ask(|island, window, cx| island.show(true, window, cx));
    bench.wait(1_000);
    assert!(bench.shows("inside a"));
    assert_eq!(bench.deeds(), [Deed::PageSeen { key: "a".into(), seen: true }]);
}

#[gpui::test]
fn an_open_menu_cannot_pick_a_page_that_just_moved_to_a_wing(cx: &mut TestAppContext) {
    let mut settings = IslandSettings::default();
    settings.panel.width = 480.0;
    settings.layout.set_dock("z", Dock::Left);
    let mut bench = bench_with(cx, settings);
    let keys = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "y", "z"];
    bench.ask(|island, window, cx| {
        island.set_pages(keys.into_iter().map(page).collect(), cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    bench.wait(1_000);
    bench.press("更多页面");
    bench.wait(1_000);
    assert!(bench.shows("page z"));
    bench.deeds();
    bench.ask(|island, _, cx| island.set_sides(Sides { left: true, right: false }, cx));
    assert!(!bench.shows("page z"));
    assert!(bench.shows("inside a"));
    assert!(bench.deeds().is_empty());
}

#[gpui::test]
fn a_hold_also_interrupts_the_current_pages_idle_wait(cx: &mut TestAppContext) {
    let mut settings = IslandSettings::default();
    settings.scenes.when_idle = true;
    settings.tuck.idle_seconds = 5.0;
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(3_000);
    bench.ask(|island, _, cx| island.hold_page("a", true, cx));
    bench.wait(6_000);
    assert_eq!(bench.face(), Face::Panel);
    bench.ask(|island, _, cx| island.hold_page("a", false, cx));
    bench.wait(4_000);
    assert_eq!(bench.face(), Face::Panel);
    bench.wait(1_500);
    assert_eq!(bench.face(), Face::Strip);
}

#[gpui::test]
fn editing_cancels_a_hover_turn_but_leaves_tab_clicks_alone(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, IslandSettings {
        hover_switch: true,
        hover_switch_delay_ms: 300.0,
        ..IslandSettings::default()
    });
    bench.move_to(BAR);
    bench.wait(1_000);
    let (left, top, right, bottom) = bench.sides("page b").unwrap();
    let tab = point(px(((left + right) / 2.0) as f32), px(((top + bottom) / 2.0) as f32));
    bench.move_to(tab);
    bench.wait(50);
    bench.ask(|island, _, cx| island.hold_page("a", true, cx));
    bench.wait(50);
    bench.ask(|island, _, cx| island.hold_page("a", false, cx));
    bench.wait(400);
    assert_eq!(bench.active().as_deref(), Some("a"));
    bench.ask(|island, _, cx| island.hold_page("a", true, cx));
    bench.move_to(BAR);
    bench.move_to(point(tab.x + px(2.0), tab.y));
    bench.wait(400);
    assert_eq!(bench.active().as_deref(), Some("a"));
    bench.press("page b");
    assert_eq!(bench.active().as_deref(), Some("b"));
    assert!(!bench.shows("收起"));
}

#[gpui::test]
fn reopening_cancels_the_temporary_islands_pending_return(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.temporary(true, window, cx);
        island.unfold(OpenedBy::Click, window, cx);
        island.fold(window, cx);
    });
    bench.wait(9_000);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(2_000);
    assert_eq!(bench.host.visits_ended.get(), 0);
    bench.ask(|island, window, cx| island.fold(window, cx));
    bench.wait(10_000);
    assert_eq!(bench.host.visits_ended.get(), 1);
}
