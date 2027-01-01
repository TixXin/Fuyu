mod fixture;
mod replacement;

use fuyu_api::PluginRuntime::{Node, Rust};
use fuyu_view::{Action, BYTE_LIMIT};
use serde_json::json;

use super::*;
use crate::plugins::faces::surface_of;
use fixture::piece;

fn unknown() -> Value {
    json!({"future-panel":{"title":"private-content"}})
}

#[gpui::test]
fn a_large_card_retries_without_replacing_its_neighbour_or_the_island(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let rig = Rig::with(cx, kind);
        rig.upgrade("upgrade", kind, vec![unknown(); 4], vec![]);
        rig.feed(cx);
        let bridge = &rig.bridge;
        let main = At::new(ONE, Point::IslandPage, "main");
        let good = piece("good", WidgetSize::L);
        let small = piece("resize", WidgetSize::S);
        let (other, at) = (surface_of(&good), surface_of(&small));
        cx.update(|cx| {
            bridge.measured(&main, (480, 320), cx);
            bridge.surface_seen(&main, true, cx);
            bridge.showing(Place::Home, vec![good.clone(), small], cx);
        });
        rig.frame(cx, &[(&main, ""), (&other, "l"), (&at, "s")]);
        let island = rig.success(&main, cx);
        let neighbour = rig.success(&other, cx);
        rig.success(&at, cx);

        cx.update(|cx| bridge.showing(Place::Home, vec![good, piece("resize", WidgetSize::L)], cx));
        rig.frame(cx, &[(&at, "l")]);
        assert!(bridge.refresh.borrow().loading(&at) && bridge.failed.borrow().is_empty());
        rig.frame(cx, &[(&at, "l")]);
        rig.placeholder(&at, cx);
        assert!(!bridge.face_drawn("resize"));
        assert_eq!(rig.success(&other, cx), neighbour);
        assert_eq!(rig.success(&main, cx), island);

        let again = Action::of(&"retry-view");
        assert!(bridge.retry_failed(&at, &again));
        rig.frame(cx, &[(&at, "l")]);
        assert!(bridge.refresh.borrow().loading(&at));
        rig.frame(cx, &[(&at, "l")]);
        rig.placeholder(&at, cx);
        assert!(bridge.retry_failed(&at, &again));
        rig.frame(cx, &[(&at, "l")]);
        rig.success(&at, cx);
        assert!(bridge.face_drawn("resize") && !bridge.retry_failed(&at, &again));
        assert_eq!(rig.success(&other, cx), neighbour);
        assert_eq!(rig.success(&main, cx), island);
        rig.frame(cx, &[]);
        rig.finish(cx);
    }
}

#[gpui::test]
fn the_named_dock_keeps_its_retry_on_the_same_window(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let rig = Rig::with(cx, kind);
        rig.upgrade("upgrade", kind, vec![], vec![unknown(); 2]);
        rig.feed(cx);
        let at = rig.open_dock(cx);
        let room = rig.bridge.popup_room(&at).unwrap();
        rig.frame(cx, &[(&at, "")]);
        assert!(rig.bridge.refresh.borrow().loading(&at));
        assert!(rig.bridge.element(&at).is_none() && rig.bridge.failed.borrow().is_empty());
        rig.frame(cx, &[(&at, "")]);
        rig.placeholder(&at, cx);
        let source = rig.bridge.element(&at).unwrap().entity_id();
        let retry = fuyu_api::UserAct::new(Action::of(&"retry-view"));
        rig.bridge.tell_page_action(&at, source, app_render::Event::Act(retry));
        rig.frame(cx, &[(&at, "")]);
        rig.success(&at, cx);
        assert_eq!(rig.bridge.popups.borrow().len(), 1);
        assert_eq!(rig.bridge.popup_room(&at), Some(room));
        rig.frame(cx, &[]);
        cx.update(|cx| rig.bridge.close_popup(ONE, &at.surface.id, cx));
        rig.finish(cx);
    }
}

#[gpui::test]
fn a_fixed_retry_and_intentionally_blank_frames_are_installed_once(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let rig = Rig::with(cx, kind);
        let pages = vec![
            unknown(),
            fake::page(),
            json!({"stack":{"children":[fake::page(), unknown(), fake::page()]}}),
            json!({"stack":{"across":true,"children":[]}}),
            json!({"stack":{"children":[]}}),
            json!({"text":{"spans":[{"text":""}]}}),
        ];
        rig.upgrade("upgrade", kind, pages, vec![]);
        rig.feed(cx);
        let card = piece("resize", WidgetSize::L);
        let good = piece("good", WidgetSize::L);
        let (at, other) = (surface_of(&card), surface_of(&good));
        cx.update(|cx| rig.bridge.showing(Place::Home, vec![card, good], cx));
        rig.frame(cx, &[(&at, "l"), (&other, "l")]);
        let neighbour = rig.success(&other, cx);
        assert!(rig.bridge.face(&at).is_none() && rig.bridge.failed.borrow().is_empty());
        assert!(rig.bridge.refresh.borrow().loading(&at));
        rig.frame(cx, &[(&at, "l")]);
        let mut last = rig.success(&at, cx);
        for _ in 0..4 {
            cx.update(|cx| rig.bridge.redraw_widgets(&at, cx));
            rig.frame(cx, &[(&at, "l")]);
            let next = rig.success(&at, cx);
            assert_ne!(next, last);
            last = next;
        }
        assert_eq!(rig.success(&other, cx), neighbour);
        rig.frame(cx, &[]);
        rig.finish(cx);
    }
}

#[gpui::test]
fn empty_objects_and_oversized_text_still_exhaust_one_automatic_retry(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let rig = Rig::with(cx, kind);
        let long = json!({"text":{"spans":[{"text":"x".repeat(BYTE_LIMIT)}]}});
        rig.upgrade("upgrade", kind, vec![json!({}), json!({}), long.clone(), long], vec![]);
        rig.feed(cx);
        let card = piece("resize", WidgetSize::L);
        let at = surface_of(&card);
        cx.update(|cx| rig.bridge.showing(Place::Home, vec![card], cx));
        for attempt in 0..2 {
            if attempt == 1 {
                cx.update(|cx| rig.bridge.redraw_widgets(&at, cx));
            }
            rig.frame(cx, &[(&at, "l")]);
            assert!(rig.bridge.refresh.borrow().loading(&at));
            rig.frame(cx, &[(&at, "l")]);
            rig.placeholder(&at, cx);
        }
        rig.frame(cx, &[]);
        rig.finish(cx);
    }
}
