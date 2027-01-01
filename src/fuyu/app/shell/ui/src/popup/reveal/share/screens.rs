use app_shell_core::popup::{Anchor, Hold};
use app_shell_native::{Pixels, Screen};
use gpui::{AppContext, Entity, TestAppContext, size};

use super::*;
use crate::{PopupSpec, Stays, popup::{Looked, look::rect}};

fn opened(
    group: &Rc<EdgeReveals>, target: Option<Rect>, cx: &mut TestAppContext,
) -> Entity<Popup> {
    cx.update(|cx| cx.new(|cx| {
        let spec = PopupSpec {
            name: "dock".into(), size: size(1.0, 1.0), anchor: Anchor::Center,
            pinned: None, keep: None, stays: Stays::UntilClosed,
        };
        let bar = EdgeBar { side: Edge::Bottom, thickness: 40, length: None };
        let host = Rc::new(tests::Host::default());
        let mut popup = Popup::seeing(Rc::new(Looked::default), spec, host, cx)
            .on_edge(bar, true)
            .auto_hide_edge(|_| EdgeOwner::Active)
            .share_edge_reveal(group);
        popup.retarget_edge(target, cx);
        popup.hold = Some(Hold::Without { window: None });
        popup
    }))
}

fn refresh(windows: &[Entity<Popup>], screens: &[Screen], cx: &mut TestAppContext) {
    cx.update(|cx| Popup::refresh_edge_work(windows, true, || screens.to_vec(), |_| {}, cx));
}

fn queued(
    popup: &Entity<Popup>, point: (i32, i32), cx: &mut TestAppContext,
) -> Option<Change> {
    cx.update(|cx| popup.update(cx, |popup, _| {
        let auto = popup.auto_mut().unwrap();
        auto.tucked.set(true);
        auto.after_wait(Some(point), Instant::now(), Duration::ZERO)
    }))
}

#[gpui::test]
fn a_fallback_joins_the_primary_until_its_own_screen_returns(cx: &mut TestAppContext) {
    let group = Rc::new(EdgeReveals::default());
    let main = Screen {
        id: "A".into(), area: Pixels::new(0, 0, 1200, 800), work: Pixels::new(0, 0, 1200, 760),
        scale: 1.0, primary: true, notch: None,
    };
    let other = Screen {
        id: "B".into(), area: Pixels::new(-1500, -120, 1500, 900), work: Pixels::new(-1500, -120, 1500, 840),
        scale: 1.5, primary: false, notch: None,
    };
    let windows = [opened(&group, None, cx), opened(&group, Some(rect(other.area)), cx)];
    let [a, b] = &windows;
    let mut monitors = [main, other];
    refresh(&windows, &monitors, cx);
    let old = queued(a, (600, 759), cx).unwrap();
    let external = queued(b, (-740, 719), cx).unwrap();
    assert_eq!(external.region.frame, Rect::new(-1497, 660, 1494, 60));
    refresh(&windows, &monitors[..1], cx);
    old.apply(RIGHT, false, |_, _| panic!("another window fell back here"));
    external.apply(Some((-740, 719)), false, |_, _| panic!("disconnected"));
    assert!(queued(a, (600, 759), cx).is_none());
    assert!(queued(b, (599, 759), cx).is_none());
    let a_waiting = queued(a, (599, 759), cx).unwrap();
    let b_waiting = queued(b, (600, 759), cx).unwrap();
    monitors[1].area = Pixels::new(-1600, -100, 1600, 900);
    monitors[1].work = Pixels::new(-1600, -76, 1600, 820);
    monitors[1].scale = 1.0;
    refresh(&windows, &monitors, cx);
    a_waiting.apply(LEFT, false, |_, _| panic!("previous split"));
    b_waiting.apply(RIGHT, false, |_, _| panic!("previous fallback"));
    let home = queued(b, (-800, 743), cx).unwrap();
    assert_eq!(home.region.frame, Rect::new(-1598, 704, 1596, 40));
    let pending = queued(a, (600, 759), cx).unwrap();
    refresh(&windows, &monitors, cx);
    pending.apply(RIGHT, false, |show, _| show);
    assert!(!cx.read(|cx| a.read(cx).edge_tucked()));
    cx.update(|cx| b.update(cx, Popup::close));
    home.apply(Some((-800, 743)), false, |_, _| panic!("explicitly hidden"));
    cx.update(|cx| b.update(cx, |popup, _| popup.aim_edge_on(&monitors[1])));
    let probe = group.join(Edge::Bottom);
    probe.place("B", Rect::new(-1598, 738, 1596, 6));
    assert!(probe.claim().contains((-1598, 743)));
    let invalid = queued(a, (600, 759), cx).unwrap();
    refresh(&windows, &[], cx);
    invalid.apply(RIGHT, false, |_, _| panic!("no usable screen"));
    assert!(queued(a, (600, 759), cx).is_none());
    assert!(cx.windows().is_empty());
}
