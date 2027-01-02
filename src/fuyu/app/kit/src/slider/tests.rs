use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext, point, px};

use super::*;
use crate::testing::{Log, Seen, show};

#[derive(Debug, PartialEq)]
enum Told {
    Move(f64),
    Change(f64),
}

fn slider(cx: &mut TestAppContext, value: f64) -> (Log<Told>, &mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let (moved, changed) = (given.clone(), given.clone());
        Slider::new("volume", "音量", 0.0, 100.0, value).step(5.0).unit("%").reading(true).on_move(move |value, _, _| moved.add(Told::Move(value))).on_change(move |value, _, _| changed.add(Told::Change(value)))
    });
    (log, cx)
}

#[test]
fn values_land_on_steps_inside_the_range() {
    let range = Range { min: 1.0, max: 10.0, step: 2.0 };
    assert_eq!(range.snap(4.2), 5.0);
    assert_eq!(range.snap(99.0), 10.0);
    assert_eq!(range.snap(f64::NAN), 1.0);
    assert_eq!(Range { min: 0.0, max: 1.0, step: 0.1 }.snap(0.3), 0.3);
    assert_eq!(Range { min: 5.0, max: 5.0, step: 1.0 }.share(5.0), 0.0);
}

#[gpui::test]
fn dragging_tells_every_move_but_one_change(cx: &mut TestAppContext) {
    let (log, cx) = slider(cx, 0.0);
    let bounds = cx.need(Role::Slider, "音量").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let place = |share: f64| point(px(((bounds.x0 + (bounds.x1 - bounds.x0) * share) / scale) as f32), px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32));
    cx.simulate_mouse_down(place(0.3), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(place(0.5), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(place(2.0), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(place(2.0), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let told = log.take();
    assert_eq!(told.last(), Some(&Told::Change(100.0)));
    assert_eq!(told.iter().filter(|told| matches!(told, Told::Change(_))).count(), 1);
    assert!(told.len() > 3, "{told:?}");
}

#[gpui::test]
fn keys_move_it_and_tell_once_they_rest(cx: &mut TestAppContext) {
    let (log, cx) = slider(cx, 50.0);
    cx.keys("tab right right");
    assert_eq!(log.take(), [Told::Move(55.0), Told::Move(60.0)]);
    assert_eq!(cx.need(Role::Slider, "音量").value(), Some("60%"));
    cx.wait(250);
    assert_eq!(log.take(), [Told::Change(60.0)]);
    cx.wait(2100);
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(50.0));
    cx.keys("end");
    cx.wait(250);
    assert_eq!(log.take(), [Told::Move(100.0), Told::Change(100.0)]);
}

#[gpui::test]
fn a_bound_slider_follows_the_number(cx: &mut TestAppContext) {
    let live = cx.new(|_| Live::number(20.0));
    let given = live.clone();
    let cx = show(cx, move |_, _| Slider::new("volume", "音量", 0.0, 100.0, 0.0).bound(given.clone()));
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(20.0));
    live.update(cx, |live, cx| {
        live.value = Some(70.0);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(70.0));
}

#[gpui::test]
fn the_arrows_work_after_a_click(cx: &mut TestAppContext) {
    let (log, cx) = slider(cx, 50.0);
    cx.press(Role::Slider, "音量");
    cx.wait(300);
    log.take();
    cx.keys("right");
    cx.wait(300);
    assert!(matches!(log.take()[..], [Told::Move(_), Told::Change(_)]));
}

fn place(cx: &mut VisualTestContext, name: &str, share: f64) -> gpui::Point<Pixels> {
    let bounds = cx.need(Role::Slider, name).bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    point(px(((bounds.x0 + (bounds.x1 - bounds.x0) * share) / scale) as f32), px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32))
}

fn song(cx: &mut TestAppContext, until: f64) -> (Log<f64>, &mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let from = cx.update(|cx| now_ms(cx));
    let cx = show(cx, move |_, _| {
        let told = given.clone();
        Slider::new("place", "进度", 0.0, until, 60_000.0).step(1000.0).wheel_step(-5000.0).runs(from, 1.0).clock(true).reading(true).on_change(move |value, _, _| told.add(value))
    });
    (log, cx)
}

#[gpui::test]
fn a_running_slider_walks_by_itself_and_stops_at_the_end(cx: &mut TestAppContext) {
    let (log, cx) = song(cx, 65_000.0);
    assert_eq!(cx.need(Role::Slider, "进度").value(), Some("01:00"));
    for seconds in 1..=3 {
        cx.wait(1000);
        assert_eq!(cx.need(Role::Slider, "进度").numeric_value(), Some(60_000.0 + f64::from(seconds) * 1000.0));
    }
    assert_eq!(cx.need(Role::Slider, "进度").value(), Some("01:03"));
    cx.wait(1000);
    cx.wait(1000);
    cx.wait(5000);
    assert_eq!(cx.need(Role::Slider, "进度").value(), Some("01:05"));
    assert!(log.take().is_empty());
}

#[gpui::test]
fn a_running_slider_stays_under_the_hand_and_tells_once(cx: &mut TestAppContext) {
    let (log, cx) = song(cx, 200_000.0);
    let at = place(cx, "进度", 0.05);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let held = cx.need(Role::Slider, "进度").numeric_value();
    cx.wait(3000);
    assert_eq!(cx.need(Role::Slider, "进度").numeric_value(), held);
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(log.take(), [held.expect("a number")]);
    cx.wait(1000);
    assert_eq!(cx.need(Role::Slider, "进度").numeric_value(), held, "it waits for the answer");
}

#[gpui::test]
fn a_notch_of_the_wheel_can_be_its_own_size_and_turned_round(cx: &mut TestAppContext) {
    let (log, cx) = song(cx, 200_000.0);
    let position = place(cx, "进度", 0.5);
    cx.simulate_event(gpui::ScrollEvent { position, delta: ScrollDelta::Lines(point(0.0, 1.0)), ..Default::default() });
    cx.wait(250);
    assert_eq!(log.take(), [55_000.0]);
}

#[gpui::test]
fn a_blocked_one_says_so(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| Slider::new("volume", "音量", 0.0, 100.0, 40.0).disabled(true));
    assert!(cx.need(Role::Slider, "音量").is_disabled());
}

#[gpui::test]
fn escape_cancels_an_active_drag_once_and_lets_later_escape_and_drags_through(cx: &mut TestAppContext) {
    let (log, escapes) = (Log::default(), Log::default());
    let (given, outer) = (log.clone(), escapes.clone());
    let saved = std::rc::Rc::new(std::cell::Cell::new(20.0));
    let shown = std::rc::Rc::clone(&saved);
    let cx = show(cx, move |_, _| {
        let (moved, changed, outer, kept) = (given.clone(), given.clone(), outer.clone(), std::rc::Rc::clone(&shown));
        let slider = Slider::new("volume", "音量", 0.0, 100.0, kept.get())
            .step(5.0)
            .unit("%")
            .reading(true)
            .on_move(move |value, _, _| moved.add(Told::Move(value)))
            .on_change(move |value, _, _| {
                kept.set(value);
                changed.add(Told::Change(value));
            });
        div()
            .size_full()
            .on_key_down(move |event: &KeyDownEvent, _, _| {
                if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
                    outer.add(event.is_held);
                }
            })
            .child(slider)
    });

    let (p40, p70, p85, p50, p80) = (place(cx, "音量", 0.4), place(cx, "音量", 0.7), place(cx, "音量", 0.85), place(cx, "音量", 0.5), place(cx, "音量", 0.8));
    cx.simulate_mouse_down(p40, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(p70, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let dragged = cx.need(Role::Slider, "音量").numeric_value().expect("dragged");
    assert!(dragged > 20.0 && dragged < 100.0);
    let moved = log.take();
    assert_eq!(moved.last(), Some(&Told::Move(dragged)));
    assert!(!moved.iter().any(|told| matches!(told, Told::Change(_))));

    let escape = gpui::Keystroke::parse("escape").expect("escape");
    cx.simulate_event(KeyDownEvent { keystroke: escape.clone(), is_held: false, prefer_character_input: false });
    for _ in 0..2 {
        cx.simulate_event(KeyDownEvent { keystroke: escape.clone(), is_held: true, prefer_character_input: false });
    }
    cx.simulate_event(gpui::KeyUpEvent { keystroke: escape });
    cx.run_until_parked();
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(20.0));
    assert!(escapes.take().is_empty());
    assert!(log.take().is_empty());

    cx.simulate_mouse_move(p85, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(p85, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(20.0));
    assert!(log.take().is_empty());

    cx.keys("escape");
    assert_eq!(escapes.take(), [false]);

    cx.simulate_mouse_down(p50, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(p80, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(p80, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let told = log.take();
    let committed = cx.need(Role::Slider, "音量").numeric_value().expect("committed");
    assert!(committed > 20.0 && committed < 100.0);
    assert_eq!(told.last(), Some(&Told::Change(committed)));
    assert_eq!(saved.get(), committed);
}

#[gpui::test]
fn pre_redraw_cancel_and_pre_redraw_release_stay_consistent(cx: &mut TestAppContext) {
    let (log, escapes) = (Log::default(), Log::default());
    let (given, outer) = (log.clone(), escapes.clone());
    let saved = std::rc::Rc::new(std::cell::Cell::new(30.0));
    let shown = std::rc::Rc::clone(&saved);
    let cx = show(cx, move |_, _| {
        let (moved, changed, outer, kept) = (given.clone(), given.clone(), outer.clone(), std::rc::Rc::clone(&shown));
        div()
            .size_full()
            .on_key_down(move |event: &KeyDownEvent, _, _| {
                if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() && !event.is_held {
                    outer.add(());
                }
            })
            .child(
                Slider::new("volume", "音量", 0.0, 100.0, kept.get())
                    .step(5.0)
                    .reading(true)
                    .on_move(move |value, _, _| moved.add(Told::Move(value)))
                    .on_change(move |value, _, _| {
                        kept.set(value);
                        changed.add(Told::Change(value));
                    }),
            )
    });

    let (p50, p60, p80, p65) = (place(cx, "音量", 0.5), place(cx, "音量", 0.6), place(cx, "音量", 0.8), place(cx, "音量", 0.65));
    let escape = gpui::Keystroke::parse("escape").expect("escape");
    cx.simulate_mouse_down(p50, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(p60, MouseButton::Left, Modifiers::default());
    cx.simulate_event(KeyDownEvent {
        keystroke: escape.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke: escape });
    cx.simulate_mouse_move(p80, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(p80, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(30.0));
    let moved = log.take();
    assert_eq!(moved.len(), 2);
    assert!(moved.iter().all(|told| matches!(told, Told::Move(_))));
    assert!(escapes.take().is_empty());

    cx.simulate_mouse_down(p50, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(p65, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(p65, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let told = log.take();
    let committed = cx.need(Role::Slider, "音量").numeric_value().expect("committed");
    assert!(committed > 30.0 && committed < 100.0);
    assert_eq!(told.last(), Some(&Told::Change(committed)));
    assert_eq!(saved.get(), committed);
    cx.keys("escape");
    assert_eq!(escapes.take().len(), 1);
}

#[gpui::test]
fn cancelling_after_an_external_change_shows_the_new_value_without_writing_back(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let external = std::rc::Rc::new(std::cell::Cell::new(40.0));
    let shown = std::rc::Rc::clone(&external);
    let (view, cx) = crate::testing::show_as(cx, &crate::Spec::default(), move |_, _| {
        let (moved, changed) = (given.clone(), given.clone());
        Slider::new("volume", "音量", 0.0, 100.0, shown.get())
            .step(5.0)
            .reading(true)
            .on_move(move |value, _, _| moved.add(Told::Move(value)))
            .on_change(move |value, _, _| changed.add(Told::Change(value)))
    });

    let at = place(cx, "音量", 0.7);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    log.take();
    let dragged = cx.need(Role::Slider, "音量").numeric_value().expect("dragged");
    assert!(dragged > 55.0);

    external.set(55.0);
    cx.update(|_, cx| view.update(cx, |_, cx| cx.notify()));
    cx.redraw();
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(dragged));

    cx.keys("escape");
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(55.0));
    assert!(log.take().is_empty());
}

#[gpui::test]
fn cancelling_a_live_bound_slider_neither_fakes_an_undo_nor_sends_a_final_change(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let live = cx.new(|_| Live::number(30.0));
    let bound = live.clone();
    let cx = show(cx, move |_, _| {
        let (moved, changed) = (given.clone(), given.clone());
        Slider::new("volume", "音量", 0.0, 100.0, 0.0)
            .step(5.0)
            .bound(bound.clone())
            .reading(true)
            .on_move(move |value, _, _| moved.add(Told::Move(value)))
            .on_change(move |value, _, _| changed.add(Told::Change(value)))
    });

    let at = place(cx, "音量", 0.7);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let dragged = cx.need(Role::Slider, "音量").numeric_value().expect("dragged");
    assert!(dragged > 45.0);
    assert_eq!(log.take(), [Told::Move(dragged)]);
    live.update(cx, |live, cx| {
        live.value = Some(45.0);
        cx.notify();
    });
    cx.redraw();
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(dragged));

    cx.keys("escape");
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert!(log.take().is_empty());
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(45.0));
}

#[gpui::test]
fn modified_keys_tab_and_context_menus_are_not_blocked_while_dragging(cx: &mut TestAppContext) {
    use crate::{button::Button, context_menu::{ContextMenu, MenuGroup, MenuItem, MenuSpec}};

    let outer = Log::default();
    let heard = outer.clone();
    let cx = show(cx, move |_, _| {
        let heard = heard.clone();
        let menu = |_: &mut Window, _: &mut App| MenuSpec::new("更多", vec![MenuGroup::new(vec![MenuItem::new("reset", "重置")])]);
        div()
            .size_full()
            .on_key_down(move |event: &KeyDownEvent, _, _| {
                heard.add((event.keystroke.key.clone(), event.keystroke.modifiers));
            })
            .child(ContextMenu::new("menu", menu, Slider::new("volume", "音量", 0.0, 100.0, 40.0).step(5.0)))
            .child(Button::new("next", "下一项"))
    });

    let at = place(cx, "音量", 0.7);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let dragged = cx.need(Role::Slider, "音量").numeric_value().expect("dragged");
    assert!(dragged > 40.0);

    cx.keys("shift-escape alt-left cmd-[");
    let keys = outer.take();
    assert!(keys.iter().any(|(key, held)| key == "escape" && held.shift));
    assert!(keys.iter().any(|(key, held)| key == "left" && held.alt));
    assert!(keys.iter().any(|(key, held)| key == "[" && held.platform));
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(dragged));

    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    assert!(cx.node(Role::Menu, "更多").is_some());
    cx.keys("escape");
    assert!(cx.node(Role::Menu, "更多").is_none());
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(dragged));

    cx.keys("tab");
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn the_wheel_only_moves_a_slider_that_asked_for_it(cx: &mut TestAppContext) {
    let slider = || Slider::new("volume", "音量", 0.0, 100.0, 50.0);
    cx.update(|_| {
        assert!(!slider().wheel);
        assert!(slider().wheel(true).wheel);
        assert!(slider().wheel_step(5.0).wheel);
        assert!(!slider().wheel_step(0.0).wheel);
    });
}

#[gpui::test]
fn clicking_the_thumb_without_moving_keeps_an_off_step_value(cx: &mut TestAppContext) {
    let (log, phases) = (Log::default(), Log::default());
    let (given, heard) = (log.clone(), phases.clone());
    let cx = show(cx, move |_, _| {
        let (moved, changed, slid) = (given.clone(), given.clone(), heard.clone());
        Slider::new("volume", "音量", 0.0, 100.0, 33.0)
            .step(10.0)
            .on_slide(move |event, _, _| slid.add((event.phase, event.value)))
            .on_move(move |value, _, _| moved.add(Told::Move(value)))
            .on_change(move |value, _, _| changed.add(Told::Change(value)))
    });

    let bounds = cx.need(Role::Slider, "音量").bounds().unwrap();
    let (scale, inset) = cx.update(|window, cx| {
        let rem = window.rem_size();
        let inset = f32::from(ring_width(&Theme::of(cx)).to_pixels(rem) + unit(3.0 + THUMB / 2.0).to_pixels(rem));
        (f64::from(window.scale_factor()), f64::from(inset))
    });
    let left = bounds.x0 / scale + inset;
    let width = (bounds.x1 - bounds.x0) / scale - inset * 2.0;
    let y = px(((bounds.y0 + bounds.y1) / (2.0 * scale)) as f32);
    let thumb = point(px((left + width * 0.33) as f32), y);

    cx.simulate_mouse_down(thumb, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(thumb, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(thumb, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(33.0));
    assert!(log.take().is_empty());
    assert_eq!(phases.take(), [(SlidePhase::Start, 33.0), (SlidePhase::Unchanged, 33.0)]);

    let dragged = point(px((left + width * 0.7) as f32), y);
    cx.simulate_mouse_down(thumb, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(dragged, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(dragged, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(log.take(), [Told::Move(70.0), Told::Change(70.0)]);
    assert_eq!(phases.take(), [(SlidePhase::Start, 33.0), (SlidePhase::Move, 70.0), (SlidePhase::Commit, 70.0)]);
}
