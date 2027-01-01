use app_shell_ui::board::Piece;
use gpui::EntityId;

use super::*;
use crate::plugins::faces::{Place, on_desktop};

#[derive(Clone, Copy)]
enum Gesture {
    Move,
    Resize,
}

use Gesture::{Move, Resize};

impl Gesture {
    fn id(self) -> &'static str {
        match self {
            Move => "1",
            Resize => "2",
        }
    }

    fn other(self) -> Self {
        match self {
            Move => Resize,
            Resize => Move,
        }
    }

    fn press(self, rig: &Rig, cx: &mut TestAppContext) -> VisualTestContext {
        match self {
            Move => rig.press_first(cx),
            Resize => rig.press_resize(cx),
        }
    }

    fn carry(self, rig: &Rig, pane: &mut VisualTestContext) {
        match self {
            Move => rig.carry_to_side(pane),
            Resize => rig.stretch(pane),
        }
    }

    fn drag(self, rig: &Rig, cx: &mut TestAppContext) -> VisualTestContext {
        let mut pane = self.press(rig, cx);
        self.carry(rig, &mut pane);
        pane
    }

    fn apply(self, expected: &mut Saved) {
        match self {
            Move => moved_first(expected),
            Resize => expected.cards.items[1].frame.height = 272.0,
        }
    }

    fn expect(self, rig: &Rig, expected: &Saved, dropped: bool, changed: bool, cx: &mut TestAppContext) {
        rig.expect(expected, usize::from(changed), cx);
        rig.calls.as_ref().unwrap().expect(self.id(), dropped, changed.then_some(&expected.cards));
    }
}

impl Rig {
    fn watched(kind: Option<PluginRuntime>, cx: &mut TestAppContext) -> Self {
        Self::setup(kind, Some(Rc::default()), cx)
    }

    fn piece(&self, gesture: Gesture) -> Piece {
        let id = on_desktop(gesture.id());
        self.bridge.faces.borrow().showing().find(|piece| piece.id == id).unwrap().clone()
    }

    fn paint(&self, piece: Piece, owner: Option<PluginState>, cx: &mut TestAppContext) -> EntityId {
        let route = cx.add_window(|_, _| app_render::Page::new(|_| {}));
        let at = piece.id.clone();
        route.update(cx, |_, window, cx| {
            let tree = fuyu_view::text("时间").into();
            self.bridge.drew_widget(&piece, tree, owner.map(Arc::new), window, cx);
            window.remove_window();
        }).unwrap();
        cx.run_until_parked();
        self.bridge.face_of(&at).unwrap().entity_id()
    }

    fn draw(&self, gesture: Gesture, cx: &mut TestAppContext) -> EntityId {
        self.paint(self.piece(gesture), Some(self.owner()), cx)
    }

    fn draw_home(&self, gesture: Gesture, cx: &mut TestAppContext) -> EntityId {
        let piece = Piece { id: gesture.id().into(), ..self.piece(gesture) };
        cx.update(|cx| self.bridge.showing(Place::Home, vec![piece.clone()], cx));
        self.paint(piece, Some(self.owner()), cx)
    }

    fn replace(&self, kind: PluginRuntime, cx: &mut TestAppContext) {
        let first = self.owner();
        self.install(kind, "replacement", "clock");
        self.refresh(cx);
        let second = self.owner();
        assert_eq!(first.version, second.version);
        assert_eq!(first.since, second.since);
        assert_eq!(first.runtime, second.runtime);
        assert_eq!(first.same_package(&second), Some(false));
        let desktop = self.bridge.desktop().unwrap();
        cx.read(|cx| assert_eq!(desktop.read(cx).kinds()[0].standing, Standing::Ready));
    }
}

fn swapped(kind: PluginRuntime, cx: &mut TestAppContext) {
    for gesture in [Move, Resize] {
        for repaint in [false, true] {
            let rig = Rig::watched(Some(kind), cx);
            let old = rig.draw(gesture, cx);
            let other = rig.draw(gesture.other(), cx);
            rig.replace(kind, cx);
            assert_ne!(rig.draw(gesture.other(), cx), other);
            assert_ne!(rig.draw_home(gesture, cx), old);
            assert_eq!(rig.bridge.face_of(&on_desktop(gesture.id())).unwrap().entity_id(), old);
            let mut pane = gesture.press(&rig, cx);
            if repaint {
                assert_ne!(rig.draw(gesture, cx), old);
            }
            gesture.carry(&rig, &mut pane);
            release(pane);
            gesture.expect(&rig, &pair(), true, false, cx);

            let fresh = if repaint {
                rig.draw(gesture, cx);
                gesture
            } else {
                gesture.other()
            };
            release(fresh.drag(&rig, cx));
            let mut expected = pair();
            fresh.apply(&mut expected);
            fresh.expect(&rig, &expected, true, true, cx);
            rig.close();
        }
    }
}

#[gpui::test]
fn rust_old_tree_cannot_start_a_move_or_resize_for_the_replacement(cx: &mut TestAppContext) {
    swapped(Rust, cx);
}

#[gpui::test]
fn node_old_tree_cannot_start_a_move_or_resize_for_the_replacement(cx: &mut TestAppContext) {
    swapped(Node, cx);
}

#[gpui::test]
fn two_old_trees_leave_no_candidate_for_the_press(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let rig = Rig::watched(Some(kind), cx);
        rig.draw(Move, cx);
        rig.draw(Resize, cx);
        rig.replace(kind, cx);
        for gesture in [Move, Resize] {
            release(gesture.drag(&rig, cx));
            gesture.expect(&rig, &pair(), false, false, cx);
        }
        rig.close();
    }
}

#[gpui::test]
fn replacement_between_a_valid_press_and_release_cannot_take_over_the_same_card(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for gesture in [Move, Resize] {
            let rig = Rig::watched(Some(kind), cx);
            let original = rig.draw(gesture, cx);
            let mut pane = gesture.press(&rig, cx);
            rig.replace(kind, cx);
            assert_ne!(rig.draw(gesture, cx), original);
            gesture.carry(&rig, &mut pane);
            rig.release_during_refresh(pane, |_| {});
            gesture.expect(&rig, &pair(), true, false, cx);
            rig.close();
        }
    }
}

#[gpui::test]
fn same_install_redraws_and_a_delayed_screen_read_keep_one_put_and_save(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for gesture in [Move, Resize] {
            let rig = Rig::watched(Some(kind), cx);
            let page = rig.draw(gesture, cx);
            let mut pane = gesture.press(&rig, cx);
            assert_eq!(rig.draw(gesture, cx), page);
            gesture.carry(&rig, &mut pane);
            let mut expected = pair();
            rig.release_during_refresh(pane, |cx| {
                set_city(&mut expected, 0, "Lima");
                set_city(&mut expected, 1, "Tokyo");
                rig.bridge.set_desktop(expected.clone(), cx);
            });
            gesture.apply(&mut expected);
            gesture.expect(&rig, &expected, true, true, cx);
            rig.close();
        }
    }
}

#[gpui::test]
fn a_new_tree_after_mouse_down_cannot_restore_an_unknown_or_cancelled_source(cx: &mut TestAppContext) {
    enum Lost { Unknown, Cancelled, Invalidated, Failed }
    use Lost::*;

    for kind in [Rust, Node] {
        for gesture in [Move, Resize] {
            let rig = Rig::watched(Some(kind), cx);
            rig.draw(gesture.other(), cx);
            for lost in [Unknown, Cancelled, Invalidated, Failed] {
                let owner = (!matches!(lost, Unknown)).then(|| rig.owner());
                let page = rig.paint(rig.piece(gesture), owner, cx);
                let at = rig.bridge.face_at(&on_desktop(gesture.id())).unwrap();
                match lost {
                    Unknown => {}
                    Cancelled => rig.bridge.refresh.borrow_mut().cancel(&at),
                    Invalidated => rig.bridge.refresh.borrow_mut().change(&at, None),
                    Failed => { rig.bridge.failed.borrow_mut().insert(at.clone()); }
                }
                let mut pane = gesture.press(&rig, cx);
                rig.bridge.failed.borrow_mut().remove(&at);
                assert_eq!(rig.draw(gesture, cx), page);
                gesture.carry(&rig, &mut pane);
                release(pane);
                gesture.expect(&rig, &pair(), true, false, cx);
            }
            rig.close();
        }
    }
}

#[gpui::test]
fn a_busy_lookup_fails_closed_and_put_can_read_the_desktop(cx: &mut TestAppContext) {
    let rig = Rig::watched(Some(Rust), cx);
    rig.draw(Move, cx);
    rig.draw(Resize, cx);
    let desktop = rig.bridge.desktop().unwrap().entity_id();
    let press = || super::super::guard(
        &Rc::downgrade(&rig.bridge), desktop, PLUGIN, "clock", Some(Standing::Ready),
    );
    {
        let _busy = rig.bridge.faces.borrow_mut();
        assert!(press().is_none());
    }
    {
        let _busy = rig.bridge.refresh.borrow_mut();
        assert!(press().is_none());
    }
    let mut target = pair();
    moved_first(&mut target);
    let original = pair();
    let (from, to) = (&original.cards.items[0], &target.cards.items[0]);
    let mut calls = 0;
    press().unwrap()("1", (from.home.clone(), from.frame), (to.home.clone(), to.frame), &mut || {
        assert_eq!(rig.bridge.desktop().unwrap().entity_id(), desktop);
        calls += 1;
        false
    });
    assert_eq!(calls, 1);
    rig.expect(&original, 0, cx);
    rig.close();
}

#[gpui::test]
fn removing_and_recreating_a_card_while_waiting_invalidates_the_press(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for gesture in [Move, Resize] {
            let rig = Rig::watched(Some(kind), cx);
            rig.draw(gesture, cx);
            let pane = gesture.drag(&rig, cx);
            let mut gone = pair();
            gone.cards.remove(gesture.id()).unwrap();
            rig.release_during_refresh(pane, |cx| rig.bridge.set_desktop(gone.clone(), cx));
            gesture.expect(&rig, &gone, false, false, cx);
            cx.update(|cx| rig.bridge.set_desktop(pair(), cx));
            cx.run_until_parked();
            rig.draw(gesture, cx);
            release(gesture.drag(&rig, cx));
            let mut expected = pair();
            gesture.apply(&mut expected);
            gesture.expect(&rig, &expected, true, true, cx);
            rig.close();
        }
    }
}

#[gpui::test]
fn a_reused_number_cannot_borrow_the_retired_instance_or_its_tree(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for gesture in [Move, Resize] {
            let rig = Rig::watched(Some(kind), cx);
            let old = rig.draw(gesture, cx);
            rig.draw(gesture.other(), cx);
            let desktop = rig.bridge.desktop().unwrap().entity_id();
            let pressed = super::super::guard(
                &Rc::downgrade(&rig.bridge), desktop, PLUGIN, "clock", Some(Standing::Ready),
            ).unwrap();
            let original = pair();
            let mut gone = original.clone();
            gone.cards.remove(gesture.id()).unwrap();
            {
                let mut desks = rig.bridge.desktop.borrow_mut();
                let state = &mut desks.as_mut().unwrap().state;
                assert!(state.receive(&gone));
                assert!(state.receive(&original));
            }
            let mut pane = gesture.press(&rig, cx);
            assert_eq!(rig.draw(gesture, cx), old);
            let mut target = original.clone();
            gesture.apply(&mut target);
            let from = original.cards.get(gesture.id()).unwrap();
            let to = target.cards.get(gesture.id()).unwrap();
            pressed(gesture.id(), (from.home.clone(), from.frame), (to.home.clone(), to.frame),
                &mut || panic!("旧手势不能写到重建的卡"));
            gesture.carry(&rig, &mut pane);
            release(pane);
            gesture.expect(&rig, &original, true, false, cx);

            rig.draw(gesture, cx);
            release(gesture.drag(&rig, cx));
            gesture.expect(&rig, &target, true, true, cx);
            rig.close();
        }
    }
}

#[gpui::test]
fn a_still_live_page_on_the_previous_desktop_cannot_authorize_the_new_window(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for gesture in [Move, Resize] {
            let rig = Rig::watched(Some(kind), cx);
            let prior = rig.bridge.desktop().unwrap();
            let page = rig.draw(gesture, cx);
            rig.attach(cx);
            assert_ne!(prior.entity_id(), rig.bridge.desktop().unwrap().entity_id());
            assert!(rig.bridge.face_of(&on_desktop(gesture.id())).is_none_or(|face| face.entity_id() == page));
            let mut pane = gesture.press(&rig, cx);
            assert_ne!(rig.draw(gesture, cx), page);
            gesture.carry(&rig, &mut pane);
            release(pane);
            gesture.expect(&rig, &pair(), true, false, cx);
            cx.read(|cx| assert_eq!(prior.read(cx).cards(), &pair().cards));
            rig.close();
        }
    }
}

#[gpui::test]
fn a_withdrawn_desktop_page_is_not_an_empty_card_even_if_it_returns_before_release(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for gesture in [Move, Resize] {
            let rig = Rig::watched(Some(kind), cx);
            let old = rig.draw(gesture, cx);
            rig.draw(gesture.other(), cx);
            let (original, other) = (rig.piece(gesture), rig.piece(gesture.other()));
            cx.update(|cx| rig.bridge.showing(Place::Desktop, vec![other.clone()], cx));
            assert!(rig.bridge.face_of(&original.id).is_none());
            let mut pane = gesture.press(&rig, cx);
            cx.update(|cx| rig.bridge.showing(Place::Desktop, vec![original, other], cx));
            assert_ne!(rig.draw(gesture, cx), old);
            gesture.carry(&rig, &mut pane);
            release(pane);
            gesture.expect(&rig, &pair(), true, false, cx);
            rig.close();
        }
    }
}

#[gpui::test]
fn confirmed_empty_cards_and_placeholders_can_still_be_arranged(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for placeholder in 0..4 {
            let rig = Rig::watched(Some(kind), cx);
            match placeholder {
                0 => {}
                1 => rig.runtime.block_on(rig.world.kernel.turn_off(PLUGIN, Why::User)).unwrap(),
                2 => rig.runtime.block_on(rig.world.kernel.uninstall(PLUGIN, false)).unwrap(),
                _ => rig.install(kind, "withdrawn", "timer"),
            }
            rig.refresh(cx);
            let mut expected = pair();
            for gesture in [Move, Resize] {
                assert!(rig.bridge.face_of(&on_desktop(gesture.id())).is_none());
                release(gesture.drag(&rig, cx));
                gesture.apply(&mut expected);
                gesture.expect(&rig, &expected, true, true, cx);
            }
            rig.close();
        }
    }
}
