mod fixture;

use app_kit::list::ListEvent;
use app_render::Page;
use app_shell_ui::board::Piece;
use fuyu_api::{PluginRuntime::{Node, Rust}, Surface};
use gpui::{Entity, TestAppContext};
use serde_json::json;

use super::*;
use crate::plugins::faces::Place;
use fixture::{ID, Rig, piece};

const SEAL: &str = "草稿:七\r\n二";
const ORIGINAL: &str = " \n{ \"id\": 7, \"text\": \"原值\" }\t";

fn sealed() -> Event {
    let act = UserAct::new(Action::new(ORIGINAL.into())).with_list(Some("files".into()))
        .with_row(Some("b".into())).with_value(Some(json!(false)));
    Event::Press { act, seal: SEAL.into() }
}

fn retry() -> Event {
    Event::Act(UserAct::new(Action::of(&"retry-view")))
}

fn row(page: &Entity<Page>, cx: &mut TestAppContext) {
    let list = cx.read(|cx| page.read(cx).list("files").unwrap());
    cx.update(|cx| list.update(cx, |_, cx| cx.emit(ListEvent::Press { id: "a".into(), at: 0 })));
    cx.run_until_parked();
}

fn home(piece: &Piece) -> At {
    At { plugin: ID.into(), surface: Surface::new(Point::Widget, "card").with_instance(Some(piece.id.to_string())) }
}

#[gpui::test]
fn two_docks_a_normal_window_and_two_cards_keep_distinct_sources(cx: &mut TestAppContext) {
    for runtime in [Rust, Node] {
        let rig = Rig::new(runtime, cx);
        let left = rig.open("dock", Some("left"), cx);
        let right = rig.open("dock", Some("right"), cx);
        let normal = rig.open("normal", None, cx);
        let pieces = [piece("1"), piece("2")];
        rig.cards(&pieces, cx);
        let [one, two] = pieces.each_ref().map(home);
        for (at, other) in [(&left, &right), (&right, &normal), (&normal, &left), (&one, &two), (&two, &one)] {
            let page = rig.page(at);
            rig.bridge.tell_page_action(other, page.entity_id(), sealed());
            assert!(rig.input().is_none());
            let before = Instant::now();
            row(&page, cx);
            let first = rig.input().unwrap();
            let second = rig.click(at, sealed());
            assert!((before..=Instant::now()).contains(&first.pressed));
            assert!(first.pressed <= second.pressed && second.seal == SEAL);
            rig.redraw(other, cx);
            rig.flush(cx);
            rig.redraw(at, cx);
            assert!(rig.bridge.refresh.borrow().loading(at));
            assert!(rig.bridge.refresh.borrow().row_version(at, page.entity_id(), "files").is_none());
            let third = rig.click(at, sealed());
            rig.send(Msg::PageAct(first), cx);
            rig.flush(cx);
            assert_eq!(rig.page(at).entity_id(), page.entity_id());
            rig.send(Msg::PageAct(second), cx);
            rig.send(Msg::PageAct(third), cx);
            let acts = rig.acts();
            assert_eq!(acts.len(), 3);
            assert!(acts.iter().all(|(package, surface, act)| *package == "a" && surface == &at.surface
                && act.list.as_deref() == Some("files")));
            assert_eq!(acts[0].2.action, Action::of(&"detail"));
            assert_eq!(acts[0].2.row.as_deref(), Some("a"));
            for (_, _, act) in &acts[1..] {
                assert_eq!(act.action.0, ORIGINAL);
                assert_eq!(act.row.as_deref(), Some("b"));
                assert_eq!(act.value, Some(json!(false)));
            }
        }
        rig.finish(cx);
    }
}

#[gpui::test]
fn a_new_render_request_cannot_claim_the_old_visible_tree_or_its_inbox(cx: &mut TestAppContext) {
    for (before, after) in [(Rust, Rust), (Node, Node), (Node, Rust), (Rust, Node)] {
        let rig = Rig::new(before, cx);
        let window = rig.open("normal", Some("one"), cx);
        let card = piece("1");
        rig.cards(std::slice::from_ref(&card), cx);
        let widget = home(&card);
        let both = [&window, &widget];
        let pages = both.map(|at| rig.page(at));
        let before_swap = both.map(|at| rig.click(at, sealed()));
        rig.install("b", after);
        for at in both { rig.redraw(at, cx); }
        let mut waiting = Vec::new();
        for at in both {
            assert!(rig.bridge.refresh.borrow().loading(at));
            rig.bridge.tell_page_action(at, rig.page(at).entity_id(), retry());
            if let Some(input) = rig.input() { rig.send(Msg::PageAct(input), cx); }
            rig.bridge.tell_page_action(at, rig.page(at).entity_id(), sealed());
            waiting.extend(rig.input());
        }
        assert!(rig.acts().is_empty());
        rig.flush(cx);
        for input in before_swap.into_iter().chain(waiting) { rig.send(Msg::PageAct(input), cx); }
        assert!(rig.acts().is_empty());
        for (at, page) in both.into_iter().zip(pages) {
            assert_eq!(rig.page(at).entity_id() == page.entity_id(), at == &widget);
            rig.send(Msg::PageAct(rig.click(at, sealed())), cx);
        }
        let received = rig.acts();
        assert_eq!(received.len(), 2);
        for ((name, surface, act), at) in received.into_iter().zip(both) {
            assert_eq!(name, "b");
            assert_eq!(surface, at.surface);
            assert_eq!(act.action.0, ORIGINAL);
        }
        rig.finish(cx);
    }
}

#[gpui::test]
fn reopening_an_instance_drops_both_the_old_callback_and_the_queued_click(cx: &mut TestAppContext) {
    for runtime in [Rust, Node] {
        let rig = Rig::new(runtime, cx);
        let first = rig.open("normal", Some("one"), cx);
        let other = rig.open("normal", Some("two"), cx);
        let cards = [piece("1"), piece("2")];
        rig.cards(&cards, cx);
        let [one, two] = cards.each_ref().map(home);
        for (at, kept) in [(&first, &other), (&one, &two)] {
            let old = rig.page(at);
            let input = rig.click(at, sealed());
            let valid = rig.click(kept, retry());
            if at.surface.point == Point::Window {
                cx.update(|cx| rig.bridge.close_popup(ID, &at.surface.id, cx));
                assert_eq!(rig.open("normal", Some("one"), cx), *at);
            } else {
                rig.cards(&cards[1..], cx);
                rig.cards(&cards, cx);
            }
            assert_ne!(old.entity_id(), rig.page(at).entity_id());
            row(&old, cx);
            assert!(rig.input().is_none());
            rig.send(Msg::PageAct(input), cx);
            rig.send(Msg::PageAct(valid), cx);
            let received = rig.acts();
            assert_eq!(received.len(), 1);
            assert_eq!(received[0].1, kept.surface);
            assert_eq!(received[0].2.action, Action::of(&"retry-view"));
        }
        rig.finish(cx);
    }
}

#[gpui::test]
fn removing_a_page_after_post_does_not_affect_other_instances(cx: &mut TestAppContext) {
    for runtime in [Rust, Node] {
        let rig = Rig::new(runtime, cx);
        let [left, right] = rig.desktop(cx);
        let card = piece("1");
        rig.cards(std::slice::from_ref(&card), cx);
        let home = home(&card);
        let window = rig.open("normal", None, cx);
        let original = rig.page(&home);
        for at in [&home, &window, &left, &right] {
            rig.send(Msg::PageAct(rig.click(at, sealed())), cx);
        }
        cx.update(|cx| {
            rig.bridge.showing(Place::Home, Vec::new(), cx);
            rig.bridge.close_popup(ID, &window.surface.id, cx);
        });
        assert!(rig.bridge.face(&home).is_none() && rig.bridge.face(&window).is_none());
        let received = rig.acts();
        assert_eq!(received.len(), 2);
        for ((package, surface, act), at) in received.into_iter().zip([left, right]) {
            assert_eq!(package, "a");
            assert_eq!(surface, at.surface);
            assert_eq!(act.value, Some(json!(false)));
        }
        rig.cards(&[card], cx);
        assert_ne!(original.entity_id(), rig.page(&home).entity_id());
        assert!(rig.acts().is_empty());
        rig.finish(cx);
    }
}

#[gpui::test]
fn retry_view_is_an_ordinary_action_only_on_the_original_successful_page(cx: &mut TestAppContext) {
    for runtime in [Rust, Node] {
        let rig = Rig::new(runtime, cx);
        let window = rig.open("normal", None, cx);
        let card = piece("1");
        rig.cards(std::slice::from_ref(&card), cx);
        let widget = home(&card);
        for at in [&window, &widget] {
            let original = rig.page(at).entity_id();
            let ordinary = rig.click(at, retry());
            rig.fail(at, cx);
            assert_eq!(rig.page(at).entity_id(), original);
            rig.send(Msg::PageAct(ordinary), cx);
            rig.send(Msg::PageAct(rig.click(at, sealed())), cx);
            rig.send(Msg::RetryView(at.clone()), cx);
            assert!(!rig.bridge.refresh.borrow().loading(at));
            let stale = rig.click(at, retry());
            rig.send(Msg::PageAct(rig.click(at, retry())), cx);
            assert!(rig.bridge.refresh.borrow().loading(at));
            rig.flush(cx);
            assert!(!rig.bridge.failed.borrow().contains(at));
            assert_eq!(rig.page(at).entity_id(), original);
            rig.send(Msg::PageAct(stale), cx);
            rig.send(Msg::Told { at: at.clone(), source: original, version: 0, event: retry() }, cx);
            assert!(rig.acts().is_empty() && !rig.bridge.refresh.borrow().loading(at));
            rig.send(Msg::PageAct(rig.click(at, retry())), cx);
            let received = rig.acts();
            assert_eq!(received.len(), 1);
            assert_eq!(received[0].1, at.surface);
            assert_eq!(received[0].2.action, Action::of(&"retry-view"));
        }
        rig.fail(&window, cx);
        rig.fail(&widget, cx);
        let old = [&window, &widget].map(|at| rig.click(at, retry()));
        rig.install("b", runtime);
        for input in old { rig.send(Msg::PageAct(input), cx); }
        assert!([&window, &widget].iter().all(|at| !rig.bridge.refresh.borrow().loading(at)));
        assert!(rig.acts().is_empty());
        rig.finish(cx);
    }
}
