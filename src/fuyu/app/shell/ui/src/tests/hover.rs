use app_shell_core::{
    arbiter::{attention::Cause, banner::Closed, desk::Reply, lane::Lane, notices::Notices},
    bar::{items::{Placement, Zone}, room::WidthMode},
    open::{
        collapse::Trigger,
        heading::{Heading, Sample},
        linger::Bounds,
        session::{OpenedBy, Session},
    },
    pages::start::StartPage,
    settings::IslandSettings,
};
use gpui::{Pixels, Point, TestAppContext, point, px};

use super::{AWAY, BAR, Bench, bench, bench_with, notice, page, trail};
use crate::{Deed, Face, TrailEntry};

fn middle(bench: &mut Bench<'_>, label: &str) -> Point<Pixels> {
    let (left, top, right, bottom) = bench.sides(label).unwrap();
    point(
        px(((left + right) / 2.0) as f32),
        px(((top + bottom) / 2.0) as f32),
    )
}

fn put(bench: &mut Bench<'_>, entries: Vec<TrailEntry>) {
    bench.ask(|island, _, cx| island.set_trail(entries, cx));
    bench.redraw();
}

fn pressed(key: &'static str) -> Deed {
    Deed::TrailPressed { key: key.into() }
}

#[test]
fn a_button_has_no_deadline_but_a_pointer_heading_for_it_does() {
    let buttons = [Bounds { left: 90.0, top: 5.0, right: 110.0, bottom: 30.0 }];
    let mut heading = Heading::default();
    let mut session = Session::default();
    session.hover(true, IslandSettings::default().hover_rules(false, true), 0.0);
    heading.moved(Sample { x: 10.0, y: 20.0, at: 100.0 });
    heading.moved(Sample { x: 50.0, y: 20.0, at: 200.0 });
    session.wait_to_open(heading.wait(&buttons, Some(0.0), 230.0).unwrap());
    let due = session.due_at().unwrap();
    assert!(due > 230.0 && due < 1_000.0);
    assert!(heading.wait(&buttons, Some(0.0), due).is_none());
    heading.moved(Sample { x: 85.0, y: 20.0, at: 240.0 });
    let on_button = heading.wait(&buttons, Some(0.0), 240.0).unwrap();
    session.wait_to_open(on_button);
    assert_eq!(on_button.due_at(), None);
    assert_eq!(session.due_at(), None);
    assert_eq!(session.tick(60_240.0), None);
}

fn fixed(trigger: Trigger) -> IslandSettings {
    IslandSettings {
        trigger,
        bar_mode: WidthMode::Fixed,
        open_delay_ms: 900.0,
        ..IslandSettings::default()
    }
}

fn mic(key: &'static str) -> TrailEntry {
    TrailEntry { text: "".into(), ..trail(key, None) }
}

#[gpui::test]
fn moving_between_buttons_and_then_to_blank_space_spends_the_delay_once(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, fixed(Trigger::Hover));
    put(&mut bench, vec![mic("rust"), mic("node")]);
    let rust = middle(&mut bench, "trail rust");
    let node = middle(&mut bench, "trail node");
    bench.move_to(rust);
    bench.wait(60_000);
    bench.move_to(node);
    bench.wait(1_000);
    bench.move_to(node);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(BAR);
    assert_eq!(bench.face(), Face::Panel);
    bench.wait(300);
    let blank = point(px(500.0), px(25.0));
    bench.click(blank);
    assert_eq!(bench.face(), Face::Panel);
    bench.click(blank);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(rust);
    bench.move_to(BAR);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(AWAY);
    bench.move_to(BAR);
    bench.wait(800);
    assert_eq!(bench.face(), Face::Bar);
    bench.wait(120);
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn remeasuring_an_unchanged_button_keeps_waiting_until_it_moves(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, fixed(Trigger::Hover));
    put(&mut bench, vec![mic("rust")]);
    let at = middle(&mut bench, "trail rust");
    bench.move_to(at);
    bench.wait(1_000);
    put(&mut bench, vec![mic("node")]);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    let wide = IslandSettings { bar_fixed_width: 660.0, ..fixed(Trigger::Hover) };
    bench.ask(|island, _, cx| island.set_settings(wide, cx));
    bench.redraw();
    bench.wait(100);
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn a_parked_hover_does_not_keep_a_temporary_island_alive(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, fixed(Trigger::Hover));
    put(&mut bench, vec![mic("node")]);
    let at = middle(&mut bench, "trail node");
    bench.ask(|island, window, cx| island.temporary(true, window, cx));
    bench.move_to(at);
    bench.wait(1_000);
    assert!(!bench.ask(|island, _, _| island.visit_ended()));
    bench.wait(59_000);
    assert!(bench.ask(|island, _, _| island.visit_ended()));
}

#[gpui::test]
fn a_button_cannot_reopen_a_hidden_island_or_override_click_mode(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, fixed(Trigger::Hover));
    put(&mut bench, vec![mic("node")]);
    let at = middle(&mut bench, "trail node");
    bench.move_to(at);
    bench.wait(1_000);
    bench.ask(|island, window, cx| island.show(false, window, cx));
    put(&mut bench, vec![]);
    bench.ask(|island, window, cx| island.show(true, window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    put(&mut bench, vec![mic("node")]);
    bench.move_to(at);
    bench.wait(1_000);
    bench.ask(|island, _, cx| island.set_settings(fixed(Trigger::Click), cx));
    bench.move_to(BAR);
    put(&mut bench, vec![]);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn a_button_on_the_bar_can_be_reached_and_the_rest_of_the_bar_still_opens(cx: &mut TestAppContext) {
    let settings = IslandSettings {
        bar_mode: WidthMode::Fixed,
        ..IslandSettings::default()
    };
    let mut bench = bench_with(cx, settings);
    put(&mut bench, vec![trail("play", None)]);
    let button = middle(&mut bench, "trail play：some words");
    bench.move_to(button);
    bench.wait(2_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.click(button);
    assert_eq!(bench.deeds(), [pressed("play")]);
    bench.move_to(BAR);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(AWAY);
    bench.move_to(BAR);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn the_bell_only_holds_the_island_back_while_the_pointer_is_on_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        let settings = Notices { quiet_button: true, ..Notices::default() };
        island.configure_notices(settings, Default::default(), window, cx);
    });
    bench.wait(1_000);
    let bell = middle(&mut bench, "暂停提醒");
    let (left, ..) = bench.sides("暂停提醒").unwrap();
    let beside = point(px(left as f32 - 8.0), bell.y);
    bench.move_to(beside);
    assert_eq!(bench.face(), Face::Panel);
    bench.move_to(AWAY);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(point(bell.x, px(1.0)));
    bench.wait(2_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(beside);
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn an_item_that_only_leads_to_a_page_does_not_hold_the_island_back(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    put(&mut bench, vec![trail("mail", Some("b"))]);
    let item = middle(&mut bench, "trail mail：some words");
    bench.move_to(item);
    bench.wait(100);
    assert_eq!(bench.face(), Face::Panel);
}

fn crowded(cx: &mut TestAppContext) -> (Bench<'_>, String) {
    let settings = IslandSettings {
        trigger: Trigger::Click,
        ..IslandSettings::default()
    };
    let mut bench = bench_with(cx, settings);
    put(&mut bench, crowded_items());
    bench.wait(1_000);
    let count = bench.ask(|island, _, _| island.hidden_count());
    assert!(count > 0);
    let chip = format!("还有 {count} 项没放下");
    let place = middle(&mut bench, &chip);
    bench.move_to(place);
    bench.press(&chip);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Card);
    (bench, chip)
}

fn crowded_items() -> Vec<TrailEntry> {
    let keys = [
        "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
    ];
    let entries = keys.map(|key| TrailEntry {
        text: format!("a fairly long text {key}").into(),
        name: format!("name {key}").into(),
        ..trail(key, Some("b"))
    });
    entries.to_vec()
}

fn sixty(cx: &mut TestAppContext) -> (Bench<'_>, Vec<TrailEntry>) {
    let entries: Vec<_> = (1..=60)
        .map(|rank| TrailEntry {
            key: format!("button-{rank}").into(),
            plugin: format!("source-{rank}").into(),
            name: format!("name {rank}").into(),
            rank,
            ..trail("seed", Some(if rank == 60 { "c" } else { "b" }))
        })
        .collect();
    let settings = IslandSettings {
        trigger: Trigger::Click,
        bar_items: entries.iter().map(|entry| Placement {
            in_more: true,
            ..Placement::new(&entry.key, Zone::Right)
        }).collect(),
        ..IslandSettings::default()
    };
    let mut bench = bench_with(cx, settings);
    bench.cx.simulate_scale_factor_change(1.25);
    bench.cx.simulate_resize(gpui::size(px(1000.0), px(240.0)));
    put(&mut bench, entries.clone());
    bench.wait(1_000);
    let chip = "还有 60 项没放下";
    let place = middle(&mut bench, chip);
    bench.move_to(place);
    bench.press(chip);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Card);
    bench.deeds();
    (bench, entries)
}

fn last_row(bench: &mut Bench<'_>) {
    let (_, top, _, bottom) = bench.sides("name 60：some words").unwrap();
    assert!(top >= 0.0 && bottom <= 240.0 && bottom - top >= 33.0);
}

fn activations(bench: &Bench<'_>) -> Vec<Deed> {
    bench.deeds().into_iter().filter(|deed| matches!(deed, Deed::TrailPressed { .. })).collect()
}

#[gpui::test]
fn the_last_overflow_item_is_reachable_by_wheel(cx: &mut TestAppContext) {
    let (mut bench, _) = sixty(cx);
    let first = middle(&mut bench, "name 1：some words");
    bench.wheel(first, -4_000.0);
    last_row(&mut bench);
    bench.press("name 60：some words");
    assert_eq!(activations(&bench), [pressed("button-60")]);
    assert_eq!(bench.active().as_deref(), Some("c"));
}

#[gpui::test]
fn overflow_navigation_keeps_the_panel_closed_until_enter(cx: &mut TestAppContext) {
    let (mut bench, _) = sixty(cx);
    bench.keys("down home end up down");
    assert_eq!(bench.face(), Face::Card);
    last_row(&mut bench);
    bench.press_key("enter");
    assert_eq!(activations(&bench), [pressed("button-60")]);
    assert_eq!(bench.active().as_deref(), Some("c"));
}

#[gpui::test]
fn shrinking_overflow_tracks_the_key_but_cancels_a_pending_press(cx: &mut TestAppContext) {
    let (mut bench, entries) = sixty(cx);
    bench.keys("end space");
    put(&mut bench, entries[55..].to_vec());
    bench.wait(1_000);
    let keystroke = gpui::Keystroke::parse("space").unwrap();
    bench.cx.simulate_event(gpui::KeyUpEvent { keystroke });
    assert!(activations(&bench).is_empty());
    last_row(&mut bench);
    bench.press_key("space");
    assert_eq!(activations(&bench), [pressed("button-60")]);
}

#[gpui::test]
fn removing_all_overflow_items_dismisses_the_list(cx: &mut TestAppContext) {
    let (mut bench, _) = sixty(cx);
    bench.keys("end");
    put(&mut bench, Vec::new());
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    assert!(!bench.shows("没放下的项目"));
    assert!(activations(&bench).is_empty());
}

#[gpui::test]
fn stopping_a_source_during_a_click_cannot_open_the_replacement(cx: &mut TestAppContext) {
    let (mut bench, _) = sixty(cx);
    bench.keys("end");
    let at = middle(&mut bench, "name 60：some words");
    bench.move_to(at);
    let plain = gpui::Modifiers::default();
    bench.cx.simulate_mouse_down(at, gpui::MouseButton::Left, plain);
    bench.ask(|island, window, cx| island.plugin_stopped("source-60", window, cx));
    bench.redraw();
    bench.cx.simulate_mouse_up(at, gpui::MouseButton::Left, plain);
    assert!(activations(&bench).is_empty());
    assert_eq!(bench.face(), Face::Card);
    bench.keys("escape");
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    assert!(bench.shows("还有 59 项没放下"));
}

#[gpui::test]
fn escape_restores_the_more_button_in_an_active_window(cx: &mut TestAppContext) {
    let (mut bench, _) = sixty(cx);
    bench.keys("escape");
    bench.wait(1_000);
    bench.cx.update(|window, _| window.activate_window());
    let at = middle(&mut bench, "还有 60 项没放下");
    bench.move_to(at);
    let plain = gpui::Modifiers::default();
    bench.cx.simulate_mouse_down(at, gpui::MouseButton::Left, plain);
    let trigger = bench.cx.update(|window, cx| window.focused(cx).unwrap());
    bench.cx.simulate_mouse_up(at, gpui::MouseButton::Left, plain);
    bench.wait(1_000);
    bench.keys("end");
    assert!(!bench.cx.update(|window, _| trigger.is_focused(window)));
    bench.keys("escape");
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    for _ in 0..2 {
        bench.cx.update(|window, cx| window.simulate_next_frame(cx));
        bench.redraw();
    }
    assert!(bench.cx.update(|window, _| trigger.is_focused(window)));
    assert!(activations(&bench).is_empty());
}

#[gpui::test]
fn leaving_the_more_button_without_leaving_the_bar_resumes_hover(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, fixed(Trigger::Hover));
    put(&mut bench, crowded_items());
    bench.wait(1_000);
    let count = bench.ask(|island, _, _| island.hidden_count());
    assert!(count > 0);
    let chip = format!("还有 {count} 项没放下");
    let place = middle(&mut bench, &chip);
    bench.move_to(place);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(BAR);
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn a_banner_that_ends_unseen_does_not_take_the_place_of_the_list(cx: &mut TestAppContext) {
    let (mut bench, _) = crowded(cx);
    bench.ask(|island, window, cx| island.set_quiet(true, window, cx));
    let mut held = notice("a", "held");
    held.banner.lane = Lane::NeedsYou;
    held.banner.cause = Cause::Timer;
    let reply = bench.ask(|island, window, cx| island.notify_user(held, window, cx));
    assert!(matches!(reply, Reply::Queued { .. }), "{reply:?}");
    assert!(bench.shows("没放下的项目"));
    bench.ask(|island, window, cx| island.withdraw("a", "held", window, cx));
    bench.wait(1_000);
    assert!(bench.shows("没放下的项目") && !bench.shows("go held"));
}

#[gpui::test]
fn what_did_not_fit_is_listed_and_a_line_of_it_opens_its_page(cx: &mut TestAppContext) {
    let (mut bench, chip) = crowded(cx);
    let last = "name 16：a fairly long text 16";
    assert!(bench.shows("没放下的项目") && bench.shows(last));
    bench.move_to(AWAY);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.press(&chip);
    bench.wait(1_000);
    bench.press(last);
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.active().as_deref(), Some("b"));
}

#[gpui::test]
fn a_press_beside_a_card_puts_it_away_without_counting_against_the_plugin(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let shown = bench.ask(|island, window, cx| island.notify_user(notice("a", "1"), window, cx));
    assert_eq!(shown, Reply::Shown);
    bench.deeds();
    bench.ask(|island, window, cx| island.pressed_outside(window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    let closed = Deed::BannerClosed {
        plugin: "a".to_owned(),
        id: "1".to_owned(),
        why: Closed::Expired,
    };
    assert_eq!(bench.deeds(), [closed]);
}

#[gpui::test]
fn what_is_going_on_decides_the_page_when_asked_to(cx: &mut TestAppContext) {
    let settings = IslandSettings {
        start: StartPage::Active,
        ..IslandSettings::default()
    };
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, _, cx| island.set_pages(vec![page("a"), page("b"), page("c")], cx));
    put(&mut bench, vec![trail("x", None), trail("y", Some("c"))]);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    assert_eq!(bench.active().as_deref(), Some("c"));
}

#[gpui::test]
fn the_closed_island_can_be_opened_with_the_keyboard(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    assert!(bench.shows("展开浮屿"));
    bench.keys("down");
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
}
