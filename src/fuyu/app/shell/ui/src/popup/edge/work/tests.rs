use std::{cell::RefCell, rc::Rc};

use app_kit::{Spec, Theme, install};
use app_shell_core::{
    place::{Edge, Rect},
    popup::{Anchor, EdgeBar, EdgeDrag, EdgeOwner, EdgeRegion, WindowStyle},
};
use app_shell_native::{Moment, Pixels};
use gpui::{AnyElement, AppContext, Empty, IntoElement, TestAppContext, Window, size};

use super::{App, Entity, Popup, Screen};
use super::super::rect;
use crate::{PopupDeed, PopupHost, PopupSpec, Stays, popup::Looked};

#[derive(Default)]
struct Host {
    frames: RefCell<Vec<Rect>>,
    seen: RefCell<Vec<PopupDeed>>,
}

impl PopupHost for Host {
    fn content(&self, _: &mut Window, _: &mut App) -> AnyElement {
        Empty.into_any_element()
    }

    fn told(&self, deed: PopupDeed, _: &mut Window, _: &mut App) {
        self.seen.borrow_mut().push(deed);
    }

    fn changed(&self, frame: Rect, _: bool, _: &mut App) {
        self.frames.borrow_mut().push(frame);
    }
}

fn monitors() -> [Screen; 2] {
    let a = Pixels::new(0, 0, 1440, 900);
    let b = Pixels::new(-1500, -120, 1500, 900);
    [
        Screen { id: "A".into(), area: a, work: a, scale: 1.0, primary: true, notch: None },
        Screen { id: "B".into(), area: b, work: b, scale: 1.5, primary: false, notch: None },
    ]
}

fn bar(cx: &mut TestAppContext, bar: EdgeBar, auto: bool) -> (Entity<Popup>, Rc<Host>) {
    let host = Rc::new(Host::default());
    let popup = cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        let spec = PopupSpec {
            name: "dock".into(), size: size(1.0, 1.0), anchor: Anchor::Center,
            pinned: None, keep: None, stays: Stays::UntilClosed,
        };
        cx.new(|cx| {
            let popup = Popup::seeing(Rc::new(Looked::default), spec, host.clone(), cx)
                .managed(WindowStyle::default(), false)
                .on_edge(bar, true)
                .resizable_edge(|_| EdgeOwner::Active);
            if auto { popup.auto_hide_edge(|_| EdgeOwner::Active) } else { popup }
        })
    });
    cx.update(|cx| popup.update(cx, Popup::open));
    (popup, host)
}

fn notice(
    cx: &mut TestAppContext, popup: &Entity<Popup>, screens: &[Screen], direct: bool, desktop: bool,
) -> usize {
    let mut reads = 0;
    cx.update(|cx| Popup::refresh_edge_work(std::slice::from_ref(popup), direct, || {
        reads += 1;
        screens.to_vec()
    }, |cx| {
        if desktop {
            popup.update(cx, |popup, cx| popup.hear(Moment::ScreensChanged, cx));
        }
    }, cx));
    reads
}

#[gpui::test]
fn a_pending_choice_stays_pending_and_the_first_frame_uses_the_latest_work(cx: &mut TestAppContext) {
    let mut screens = monitors();
    let (popup, host) = bar(cx, EdgeBar { side: Edge::Bottom, thickness: 80, length: None }, false);
    assert_eq!(notice(cx, &popup, &screens, true, true), 0);
    assert!(cx.windows().is_empty() && host.frames.borrow().is_empty());
    cx.update(|cx| popup.update(cx, |popup, cx| {
        assert!(popup.is_open() && popup.edge.as_ref().unwrap().waiting);
        popup.select_edge(None, false, || screens.to_vec(), cx);
        assert!(popup.making && popup.window.is_none());
    }));
    screens[0].work = Pixels::new(0, 0, 1440, 860);
    assert_eq!(notice(cx, &popup, &screens, true, true), 1);
    assert!(host.frames.borrow().is_empty() && host.seen.borrow().is_empty());
    cx.run_until_parked();
    assert_eq!(host.frames.take(), [Rect::new(0, 780, 1440, 80)]);
    assert_eq!(host.seen.take(), [PopupDeed::Seen(true)]);
    assert_eq!(cx.windows().len(), 1);
    cx.update(|cx| popup.update(cx, Popup::close));
    assert_eq!(notice(cx, &popup, &screens, true, true), 0);
    cx.run_until_parked();
    assert_eq!(host.seen.take(), [PopupDeed::Seen(false)]);
}

#[gpui::test]
fn the_other_monitor_and_a_duplicate_desktop_relay_leave_a_pending_resize_alone(cx: &mut TestAppContext) {
    let mut screens = monitors();
    let initial = EdgeBar { side: Edge::Bottom, thickness: 56, length: None };
    let pull = EdgeDrag::new(initial, (400, 844), rect(screens[0].work), 1.0, None).unwrap();
    let chosen = EdgeBar { thickness: pull.thickness((400, 820)), ..initial };
    let (popup, host) = bar(cx, chosen, false);
    cx.update(|cx| popup.update(cx, |popup, cx| popup.select_edge(None, false, || screens.to_vec(), cx)));
    assert_eq!(notice(cx, &popup, &screens, true, false), 1);
    cx.run_until_parked();
    let original = Rect::new(0, 820, 1440, 80);
    assert_eq!(host.frames.take(), [original]);
    let pull = EdgeDrag::new(chosen, (400, 820), rect(screens[0].work), 1.0, None).unwrap();
    let preview = Rect::new(0, 800, 1440, 100);
    cx.update(|cx| popup.update(cx, |popup, _| {
        popup.edge.as_mut().unwrap().bar.thickness = pull.thickness((400, 800));
        popup.aim_edge_on(&screens[0]);
        popup.edge.as_mut().unwrap().bar = chosen;
        assert_eq!(popup.at, Some(preview));
    }));
    screens[1].work = Pixels::new(-1500, -120, 1500, 840);
    cx.update(|cx| popup.update(cx, |popup, cx| popup.select_edge(None, false, || screens.to_vec(), cx)));
    assert_eq!(cx.read(|cx| popup.read(cx).at), Some(preview));
    for (direct, desktop, reads) in [(true, true, 1), (true, false, 1), (false, true, 1), (false, false, 0)] {
        assert_eq!(notice(cx, &popup, &screens, direct, desktop), reads);
        assert_eq!(cx.read(|cx| popup.read(cx).at), Some(preview));
    }
    screens[0].work = Pixels::new(60, 0, 1380, 900);
    assert_eq!(notice(cx, &popup, &screens, true, false), 1);
    assert!(host.frames.borrow().is_empty());
    let frame = Rect::new(60, 820, 1380, 80);
    assert_eq!(cx.read(|cx| popup.read(cx).at), Some(frame));
    for _ in 0..2 {
        cx.update(|cx| popup.update(cx, |popup, cx| popup.confirm_edge_work(Some(preview), cx)));
        assert!(host.frames.borrow().is_empty());
    }
    cx.update(|cx| popup.update(cx, Popup::settle_edge));
    assert_eq!(host.frames.take(), [frame]);
    assert_eq!(host.seen.take(), [PopupDeed::Seen(true)]);
}

#[gpui::test]
fn a_tucked_bar_updates_its_expanded_bounds_without_moving_or_showing(cx: &mut TestAppContext) {
    let mut screens = monitors();
    let initial = EdgeBar { side: Edge::Right, thickness: 80, length: None };
    let pull = EdgeDrag::new(initial, (-123, 240), rect(screens[1].work), 1.5, Some(rect(screens[1].area))).unwrap();
    let chosen = EdgeBar { thickness: pull.thickness((-171, 240)), ..initial };
    let (popup, host) = bar(cx, chosen, true);
    cx.update(|cx| popup.update(cx, |popup, cx| {
        popup.select_edge(Some(rect(screens[1].area)), true, || screens.to_vec(), cx);
    }));
    cx.run_until_parked();
    let window = cx.windows()[0];
    assert_eq!(host.frames.take(), [Rect::new(-171, -117, 112, 596)]);
    screens[1].work = Pixels::new(-1500, -120, 1500, 840);
    cx.update(|cx| popup.update(cx, |popup, cx| {
        let before = popup.edge_bounds();
        popup.aim_edge_among(&screens);
        popup.apply_edge_work(true, before != popup.edge_bounds(), cx);
        assert!(popup.settling.is_none());
        assert_eq!(popup.at, Some(Rect::new(-171, -117, 168, 837)));
        let b = &screens[1];
        let region = EdgeRegion::new(chosen, rect(b.area), rect(b.work), 1.5).unwrap();
        assert_eq!(Some(region.frame), popup.at);
        assert_eq!(region.trigger, Rect::new(-12, -117, 9, 837));
        assert!(!region.wants_change(true, Some((-5, 740))));
        assert!(region.wants_change(true, Some((-5, 719))));
    }));
    assert_eq!(host.frames.take(), [Rect::new(-171, -117, 112, 558)]);
    assert_eq!(notice(cx, &popup, &screens, true, true), 1);
    assert!(host.frames.borrow().is_empty());
    assert_eq!(cx.windows(), [window]);
    assert_eq!(host.seen.take(), [PopupDeed::Seen(true)]);
}

#[gpui::test]
fn fallback_keeps_the_selected_device_and_mac_points_do_not_get_scaled(cx: &mut TestAppContext) {
    let mut screens = monitors();
    let (popup, _) = bar(cx, EdgeBar { side: Edge::Right, thickness: 112, length: None }, false);
    cx.update(|cx| popup.update(cx, |popup, cx| {
        popup.select_edge(Some(rect(screens[1].area)), true, || screens.to_vec(), cx);
        assert_eq!(popup.at, Some(Rect::new(-168, -120, 168, 900)));
    }));
    let frame = |cx: &TestAppContext| cx.read(|cx| popup.read(cx).at);
    assert_eq!(notice(cx, &popup, &screens[..1], true, false), 1);
    assert_eq!(frame(cx), Some(Rect::new(1328, 0, 112, 900)));
    screens[1].area = Pixels::new(-1600, -100, 1600, 900);
    screens[1].work = Pixels::new(-1600, -76, 1600, 820);
    screens[1].scale = 1.0;
    assert_eq!(notice(cx, &popup, &screens, true, true), 1);
    assert_eq!(frame(cx), Some(Rect::new(-112, -76, 112, 820)));
    screens[1].work = Pixels::new(-1600, -76, 1540, 876);
    assert_eq!(notice(cx, &popup, &screens, true, false), 1);
    assert_eq!(frame(cx), Some(Rect::new(-172, -76, 112, 876)));
    cx.update(|cx| popup.update(cx, |popup, cx| popup.select_edge(None, true, || screens.to_vec(), cx)));
    assert_eq!(notice(cx, &popup, &screens, true, false), 1);
    assert_eq!(frame(cx), Some(Rect::new(1328, 0, 112, 900)));
}

#[gpui::test]
fn a_device_missing_at_first_can_be_bound_later_and_keeps_its_unclipped_thickness(cx: &mut TestAppContext) {
    let mut screens = monitors();
    let (popup, host) = bar(cx, EdgeBar { side: Edge::Right, thickness: 112, length: None }, false);
    cx.update(|cx| popup.update(cx, |popup, cx| {
        popup.select_edge(Some(rect(screens[1].area)), true, || screens[..1].to_vec(), cx);
        assert_eq!(popup.at, Some(Rect::new(1328, 0, 112, 900)));
    }));
    assert_eq!(notice(cx, &popup, &screens[..1], true, false), 1);
    screens[1].work = Pixels::new(-60, -120, 60, 900);
    assert_eq!(notice(cx, &popup, &screens, true, false), 1);
    assert_eq!(cx.read(|cx| popup.read(cx).at), Some(Rect::new(-60, -120, 60, 900)));
    screens[1].work = screens[1].area;
    screens[1].scale = 1.0;
    assert_eq!(notice(cx, &popup, &screens, true, false), 1);
    assert_eq!(cx.read(|cx| popup.read(cx).at), Some(Rect::new(-112, -120, 112, 900)));
    screens[1].scale = 1.5;
    assert_eq!(notice(cx, &popup, &screens, true, false), 1);
    assert_eq!(cx.read(|cx| popup.read(cx).at), Some(Rect::new(-168, -120, 168, 900)));
    assert!(host.frames.borrow().is_empty());
    cx.run_until_parked();
    assert_eq!(host.seen.take(), [PopupDeed::Seen(true)]);
}
