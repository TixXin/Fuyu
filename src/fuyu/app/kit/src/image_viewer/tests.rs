use std::{cell::RefCell, time::Duration};

use gpui::{InputEvent as _, Modifiers, TestAppContext, TouchPhase, VisualTestContext};

use super::*;
use crate::{image::{Decoded, Frame, serve_pictures}, testing::{Log, Seen as _, show}};

const AREA: f32 = 360.0;

fn viewer(cx: &mut TestAppContext) -> (Entity<ImageViewer>, Log<Wanted>, &mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    cx.update(|cx| {
        serve_pictures(
            Rc::new(move |wanted: Wanted, cx| {
                given.add(wanted.clone());
                cx.background_spawn(async move {
                    if wanted.key == "strip" {
                        let width = wanted.longest.unwrap_or(40_000);
                        let height = (width / 400).max(1);
                        return Ok(Decoded { width: 40_000, height: 100, frames: vec![Frame { width, height, bgra: vec![255; (width * height * 4) as usize], delay: Duration::ZERO }] });
                    }
                    let (width, height) = wanted.longest.map_or((2000, 1000), |longest| (longest, longest / 2));
                    if wanted.key == "gone" { Err(Trouble::Missing) } else { Ok(Decoded { width: 2000, height: 1000, frames: vec![Frame { width, height, bgra: vec![255; (width * height * 4) as usize], delay: Duration::ZERO }] }) }
                })
            }),
            usize::MAX,
            cx,
        );
    });
    let made: Rc<RefCell<Option<Entity<ImageViewer>>>> = Rc::default();
    let kept = Rc::clone(&made);
    let cx = show(cx, move |_, cx| {
        let viewer = kept.borrow_mut().get_or_insert_with(|| cx.new(|cx| ImageViewer::new(ViewerSpec::new(Source::Key("shot".into()), "截图"), cx))).clone();
        div().w(px(AREA)).h(px(AREA)).child(viewer)
    });
    cx.redraw();
    cx.redraw();
    let viewer = made.borrow().clone().expect("it was drawn");
    (viewer, log, cx)
}

fn place(viewer: &Entity<ImageViewer>, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.update(|window, cx| {
        let viewer = viewer.read(cx);
        viewer.look.place(&viewer.room(window).expect("a picture is there"))
    })
}

fn wheel(at: Point<Pixels>, lines: f32, cx: &mut VisualTestContext) {
    let event = ScrollEvent { position: at, delta: ScrollDelta::Lines(point(0.0, lines)), modifiers: Modifiers::default(), touch_phase: TouchPhase::Moved, source: gpui::ScrollSource::Pointer };
    cx.update(|window, cx| window.dispatch_event(event.to_platform_input(), cx));
    cx.run_until_parked();
}

#[gpui::test]
fn the_whole_picture_shows_first_and_the_original_only_when_needed(cx: &mut TestAppContext) {
    let (viewer, log, cx) = viewer(cx);
    let whole = place(&viewer, cx);
    assert_eq!(whole.size.width, px(AREA));
    assert_eq!(log.take().iter().filter(|wanted| wanted.longest.is_none()).count(), 0);
    cx.simulate_mouse_move(point(px(100.0), px(180.0)), None, Modifiers::default());
    wheel(point(px(100.0), px(180.0)), 8.0, cx);
    cx.redraw();
    assert!(log.take().iter().any(|wanted| wanted.longest.is_none()));
}

#[gpui::test]
fn the_spot_under_the_mouse_stays_while_zooming(cx: &mut TestAppContext) {
    let (viewer, _, cx) = viewer(cx);
    let at = point(px(100.0), px(180.0));
    cx.simulate_mouse_move(at, None, Modifiers::default());
    let part = |place: Bounds<Pixels>| (at.x - place.origin.x) / place.size.width;
    let before = part(place(&viewer, cx));
    wheel(at, 3.0, cx);
    let after = place(&viewer, cx);
    assert!((part(after) - before).abs() < 0.002);
    assert!(after.size.width > px(AREA * 1.9));
    wheel(at, -4.0, cx);
    assert_eq!(place(&viewer, cx).size.width, px(AREA));
}

#[gpui::test]
fn dragging_moves_it_but_not_past_its_edge(cx: &mut TestAppContext) {
    let (viewer, _, cx) = viewer(cx);
    cx.update(|window, cx| viewer.update(cx, |viewer, cx| viewer.zoom(Some(1.0), window, cx)));
    cx.redraw();
    let (from, to) = (point(px(200.0), px(100.0)), point(px(150.0), px(120.0)));
    let before = place(&viewer, cx).origin;
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.redraw();
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    assert_eq!(place(&viewer, cx).origin - before, to - from);
    cx.simulate_mouse_move(point(px(5000.0), px(5000.0)), MouseButton::Left, Modifiers::default());
    assert_eq!(place(&viewer, cx).origin, Point::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
}

#[gpui::test]
fn keys_and_buttons_do_the_same(cx: &mut TestAppContext) {
    let (viewer, _, cx) = viewer(cx);
    cx.press(Role::Button, "放大");
    let by_button = place(&viewer, cx);
    cx.update(|window, cx| {
        viewer.update(cx, |viewer, cx| viewer.zoom(None, window, cx));
        window.focus(&viewer.focus_handle(cx), cx);
    });
    cx.keys("+");
    assert_eq!(place(&viewer, cx), by_button);
    cx.keys("0 r");
    cx.redraw();
    assert_eq!(cx.update(|_, cx| viewer.read(cx).quarter()), 1);
    let turned = place(&viewer, cx).size;
    assert_eq!((turned.width, turned.height), (px(AREA / 2.0), px(AREA)));
}

#[gpui::test]
fn another_picture_starts_afresh_and_trouble_is_said(cx: &mut TestAppContext) {
    let (viewer, _, cx) = viewer(cx);
    cx.update(|window, cx| viewer.update(cx, |viewer, cx| viewer.zoom(Some(2.0), window, cx)));
    cx.update(|_, cx| viewer.update(cx, |viewer, cx| viewer.respec(ViewerSpec::new(Source::Key("gone".into()), "没了"), cx)));
    cx.redraw();
    assert_eq!(cx.need(Role::Image, "没了").description(), Some("图片不在了"));
    assert_eq!(cx.update(|_, cx| viewer.read(cx).look), Look::default());
}

#[test]
fn a_turn_moves_pixels_and_boxes_alike() {
    let pixel = |value: u8| [value; 4];
    let from = [pixel(1), pixel(2), pixel(3), pixel(4), pixel(5), pixel(6)].concat();
    let firsts = |quarter| turned_pixels(&from, 3, 2, quarter).chunks(4).map(|pixel| pixel[0]).collect::<Vec<_>>();
    assert_eq!(firsts(1), [4, 1, 5, 2, 6, 3]);
    assert_eq!(firsts(2), [6, 5, 4, 3, 2, 1]);
    assert_eq!(firsts(3), [3, 6, 2, 5, 1, 4]);
    assert_eq!(turned_box([0.0, 0.0, 1.0, 1.0], (3.0, 2.0), 1), [1.0, 0.0, 1.0, 1.0]);
    assert_eq!(turned_box([0.0, 0.0, 1.0, 1.0], (3.0, 2.0), 3), [0.0, 2.0, 1.0, 1.0]);
}

#[gpui::test]
fn a_picture_too_long_for_the_screen_card_is_never_asked_for_whole(cx: &mut TestAppContext) {
    let (viewer, log, cx) = viewer(cx);
    cx.update(|_, cx| viewer.update(cx, |viewer, cx| viewer.respec(ViewerSpec::new(Source::Key("strip".into()), "长图"), cx)));
    cx.redraw();
    let middle = point(px(180.0), px(180.0));
    cx.simulate_mouse_move(middle, None, Modifiers::default());
    for _ in 0..6 {
        wheel(middle, 4.0, cx);
        cx.redraw();
    }
    let asked: Vec<_> = log.take().into_iter().filter(|wanted| wanted.key == "strip").map(|wanted| wanted.longest).collect();
    assert!(asked.contains(&Some(16_384)) && !asked.contains(&None), "{asked:?}");
}

#[test]
fn overlaid_text_is_legible_on_its_own_background() {
    for look in [crate::Look::Dark, crate::Look::Light] {
        for contrast in [true, false] {
            let theme = Theme::new(&crate::Spec { look, contrast, ..crate::Spec::default() });
            for color in [0, 0xffffff, 0x777777] {
                let laid = Laid { front: Some(color), back: Some(color), ..Laid::default() };
                let (ink, back) = laid.colors(&theme);
                assert!(crate::contrast(ink, back) >= 4.5);
                assert_eq!(back, crate::hex(color));
            }
        }
    }
}

#[gpui::test]
fn changing_type_and_theme_remeasures_the_same_overlay(cx: &mut TestAppContext) {
    let (viewer, _, cx) = viewer(cx);
    cx.update(|_, cx| viewer.update(cx, |viewer, cx| {
        let mut spec = viewer.spec.clone();
        spec.words.push(Laid { text: "abc".into(), width: 90.0, height: 30.0, ..Laid::default() });
        viewer.respec(spec, cx);
    }));
    cx.redraw();
    let next = Theme::new(&crate::Spec { look: crate::Look::Light, font_scale: 1.2, ..crate::Spec::default() });
    cx.update(|_, cx| next.clone().install(cx));
    cx.redraw();
    cx.update(|_, cx| {
        let (key, measured) = viewer.read(cx).letters.as_ref().unwrap();
        assert_eq!(key.theme.as_ref(), &next);
        assert_eq!(measured.len(), 1);
    });
}

#[gpui::test]
fn zooming_out_releases_the_full_size_picture_from_cache(cx: &mut TestAppContext) {
    let (viewer, log, cx) = viewer(cx);
    let small_bytes = cx.update(|_, cx| crate::image::held_bytes(cx));
    assert!(small_bytes > 0);
    cx.update(|window, cx| viewer.update(cx, |viewer, cx| viewer.zoom(Some(2.0), window, cx)));
    cx.redraw();
    cx.redraw();
    let full_bytes = cx.update(|_, cx| crate::image::held_bytes(cx));
    assert!(full_bytes > small_bytes);
    cx.wait(21_000);
    log.take();
    cx.redraw();
    assert!(log.take().is_empty());
    cx.update(|window, cx| viewer.update(cx, |viewer, cx| viewer.zoom(None, window, cx)));
    cx.redraw();
    cx.redraw();
    cx.wait(21_000);
    assert_eq!(cx.update(|_, cx| crate::image::held_bytes(cx)), small_bytes);
}
