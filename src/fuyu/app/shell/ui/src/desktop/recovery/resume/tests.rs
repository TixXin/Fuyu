use std::{cell::RefCell, rc::Rc, sync::Arc};

use app_kit::{Spec, Theme, icon::IconSource};
use app_shell_core::desktop::{cards::Cards, frame::Frame, settings::DesktopSettings};
use app_shell_native::{Desk, Pixels, Screen};
use gpui::{AnyElement, AppContext, EntityId, IntoElement, TestAppContext, Window, div};

use super::*;
use crate::{
    board::WidgetKind,
    desktop::{DesktopDeed, DesktopHost, Eyes, MenuGuard},
};

const PLUGIN: &str = "@a/time";

#[derive(Default)]
struct Host(RefCell<Vec<Vec<String>>>);

impl DesktopHost for Host {
    fn widget(&self, _: &Piece, _: &mut Window, _: &mut App) -> AnyElement {
        div().into_any_element()
    }

    fn menu_guard(&self, _: EntityId, _: &str, _: &str, _: bool) -> Option<MenuGuard> {
        None
    }

    fn told(&self, deed: DesktopDeed, _: &mut App) {
        let DesktopDeed::Showing(pieces) = deed else { panic!("不应改动桌面布局") };
        self.0.borrow_mut().push(pieces.iter().map(|piece| piece.id.to_string()).collect());
    }
}

fn desktop(cx: &mut TestAppContext) -> (Entity<Desktop>, Rc<Host>) {
    let host = Rc::new(Host::default());
    let area = Pixels::new(0, 0, 1920, 1080);
    let screen = Screen { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
    let eyes = Eyes {
        desks: Arc::new(move || vec![Desk { screen: screen.clone(), seen: Seen::Open }]),
        cursor: Rc::new(|| None), menu: Rc::new(|_, _, _| {}), points: false,
    };
    let kind = WidgetKind {
        plugin: PLUGIN.into(), widget: "clock".into(), title: "钟".into(), maker: PLUGIN.into(),
        icon: IconSource::Name("clock".into()), sizes: Vec::new(), standing: Standing::Ready, settings: false,
    };
    let mut cards = Cards::default();
    for top in [16.0, 400.0] {
        cards.add(PLUGIN, "clock", Default::default(), Frame::new(16.0, top, 320.0, 176.0)).unwrap();
    }
    let desktop = cx.update(|cx| {
        app_kit::install(Theme::new(&Spec::default()), cx);
        let desktop = cx.new(|cx| Desktop::new(host.clone(), eyes, cx));
        desktop.update(cx, |desk, cx| {
            desk.set_kinds(vec![kind], cx);
            desk.set(DesktopSettings { on: true, locked: false }, cards, cx);
        });
        assert!(Desktop::confirm_shown(&desktop, "1", cx, |_, _| unreachable!()).is_none());
        desktop
    });
    cx.run_until_parked();
    assert_eq!(host.0.take().pop().unwrap(), ["1", "2"]);
    (desktop, host)
}

fn watch(
    desktop: &Entity<Desktop>,
    id: &str,
    found: &Rc<RefCell<Vec<String>>>,
    cx: &mut App,
) -> Option<Subscription> {
    let found = found.clone();
    Desktop::confirm_shown(desktop, id, cx, move |piece, _| {
        if let Some(piece) = piece {
            found.borrow_mut().push(piece.id.to_string());
        }
    })
}

#[gpui::test]
fn a_move_waits_for_its_receipt_even_if_the_last_report_still_lists_both(cx: &mut TestAppContext) {
    let (desktop, host) = desktop(cx);
    let found = Rc::default();
    let _waiting = cx.update(|cx| {
        desktop.update(cx, |desk, _| desk.seats.get_mut("1").unwrap().placing = Some(Rc::new(())));
        let waiting = watch(&desktop, "1", &found, cx).unwrap();
        assert!(watch(&desktop, "2", &found, cx).is_none());
        waiting
    });
    cx.update(|cx| desktop.update(cx, Desktop::report));
    assert_eq!(*found.borrow(), ["2"]);
    cx.update(|cx| desktop.update(cx, |desk, cx| {
        desk.seats.get_mut("1").unwrap().placing = None;
        desk.report(cx);
    }));
    cx.update(|cx| desktop.update(cx, Desktop::report));
    assert_eq!(found.take(), ["2", "1"]);
    assert!(host.0.take().is_empty());
}

#[gpui::test]
fn a_failed_move_cannot_claim_the_reopened_window(cx: &mut TestAppContext) {
    let (desktop, host) = desktop(cx);
    let found = Rc::default();
    let old = cx.read(|cx| desktop.read(cx).window_of("1").unwrap());
    let _waiting = cx.update(|cx| {
        desktop.update(cx, |desk, _| desk.seats.get_mut("1").unwrap().placing = Some(Rc::new(())));
        watch(&desktop, "1", &found, cx).unwrap()
    });
    cx.update(|cx| desktop.update(cx, |desk, cx| desk.placed("1", false, cx)));
    cx.run_until_parked();
    assert_eq!(host.0.take(), [vec!["2"]]);
    cx.update(|cx| desktop.update(cx, Desktop::look));
    cx.run_until_parked();
    assert_eq!(host.0.take(), [vec!["1", "2"]]);
    assert_ne!(cx.read(|cx| desktop.read(cx).window_of("1").unwrap()), old);
    assert!(found.take().is_empty());
}

#[gpui::test]
fn a_pending_report_has_priority_and_an_unconfirmed_or_lost_window_is_not_visible(cx: &mut TestAppContext) {
    let (desktop, host) = desktop(cx);
    let found = Rc::default();
    let _waiting = cx.update(|cx| {
        desktop.update(cx, Desktop::report);
        let waiting = watch(&desktop, "1", &found, cx).unwrap();
        assert!(found.borrow().is_empty());
        waiting
    });
    assert_eq!(found.take(), ["1"]);
    assert!(host.0.take().is_empty());
    cx.update(|cx| desktop.update(cx, |desk, cx| {
        desk.needs_panel = true;
        assert!(desk.confirmed_piece("1", cx).is_none());
        desk.needs_panel = false;
        desk.seats.get_mut("1").unwrap().confirmed = false;
        assert!(desk.confirmed_piece("1", cx).is_none());
        desk.seats.get_mut("1").unwrap().confirmed = true;
        for seen in [Seen::Covered, Seen::Fullscreen] {
            desk.desks[0].seen = seen;
            assert!(desk.confirmed_piece("1", cx).is_none());
        }
        desk.desks[0].seen = Seen::Open;
        desk.awaiting_desks = true;
        assert!(desk.confirmed_piece("1", cx).is_none());
        desk.awaiting_desks = false;
        let drawn = desk.seats.get_mut("1").unwrap().drawn.as_mut().unwrap();
        drawn.hiding = Hiding::Refused;
        assert!(desk.confirmed_piece("1", cx).is_none());
        assert!(desk.confirmed_piece("2", cx).is_some());
    }));
    let lost = cx.read(|cx| desktop.read(cx).window_of("2").unwrap());
    lost.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
    cx.update(|cx| assert!(watch(&desktop, "2", &found, cx).is_none()));
    assert!(found.take().is_empty());
}
