use app_shell_core::{place::Edge, popup::{EdgeBar, EdgeDrag}};

use super::*;

mod screens;

const SCREEN: Rect = Rect::new(0, 0, 1200, 800);
const WORK: Rect = Rect::new(0, 0, 1200, 760);
const WAIT: Duration = Duration::from_secs(1);
const LEFT: Option<(i32, i32)> = Some((599, 759));
const RIGHT: Option<(i32, i32)> = Some((600, 759));
const OUT: Option<(i32, i32)> = Some((300, 300));

fn dock(group: &Rc<EdgeReveals>, side: Edge, thickness: u32) -> AutoHide {
    let bar = EdgeBar { side, thickness, length: None };
    let region = EdgeRegion::new(bar, SCREEN, WORK, 1.0).unwrap();
    let mut auto = AutoHide::new(|_| EdgeOwner::Active);
    auto.share = Some(group.join(side));
    auto.layout(Some(("A", region, 1.0)));
    auto.change(false).unwrap().apply(OUT, false, |show, _| show);
    assert!(auto.tucked.get());
    auto
}

#[test]
fn resting_on_the_cut_reveals_once_then_crossing_reveals_the_other_full_window() {
    let group = Rc::new(EdgeReveals::default());
    let mut bars = [
        dock(&group, Edge::Bottom, 64),
        dock(&group, Edge::Bottom, 40),
        dock(&group, Edge::Right, 48),
    ];
    let mut now = Instant::now();
    let mut sample = |point| {
        let mut frames = Vec::new();
        for auto in &mut bars {
            if let Some(change) = auto.after_wait(point, now, WAIT) {
                change.apply(point, false, |show, frame| {
                    if show {
                        frames.push(frame);
                    }
                    show
                });
            }
        }
        now += WAIT;
        frames
    };
    assert!(sample(RIGHT).is_empty());
    assert_eq!(sample(RIGHT), [Rect::new(2, 720, 1196, 40)]);
    assert!(sample(RIGHT).is_empty());
    assert!(sample(RIGHT).is_empty());
    assert!(sample(LEFT).is_empty());
    assert_eq!(sample(LEFT), [Rect::new(2, 696, 1196, 64)]);
    assert!(sample(LEFT).is_empty());
    let side = Some((1197, 380));
    assert!(sample(side).is_empty());
    assert_eq!(sample(side), [Rect::new(1150, 2, 48, 758)]);
    assert!(sample(side).is_empty());
    assert!(bars[0].tucked.get() && bars[1].tucked.get() && !bars[2].tucked.get());
}

#[test]
fn crossing_cancels_the_delay_and_a_queued_reveal_rechecks_the_segment() {
    let group = Rc::new(EdgeReveals::default());
    let mut a = dock(&group, Edge::Bottom, 64);
    let mut b = dock(&group, Edge::Bottom, 40);
    let now = Instant::now();
    assert!(a.after_wait(LEFT, now, WAIT).is_none());
    assert!(a.after_wait(RIGHT, now + WAIT, WAIT).is_none());
    assert!(b.after_wait(RIGHT, now + WAIT, WAIT).is_none());
    let queued = b.after_wait(RIGHT, now + WAIT * 2, WAIT).unwrap();
    queued.apply(LEFT, false, |_, _| panic!("crossed before delivery"));
    assert!(a.after_wait(LEFT, now + WAIT * 2, WAIT).is_none());
    let queued = a.after_wait(LEFT, now + WAIT * 3, WAIT).unwrap();
    assert!(a.after_wait(RIGHT, now + WAIT * 4, WAIT).is_none());
    queued.apply(LEFT, false, |_, _| panic!("left the segment and returned"));
    a.cancel();
    let manual = a.change(true).unwrap();
    assert!(a.after_wait(RIGHT, now + WAIT * 5, WAIT).is_none());
    manual.apply(RIGHT, true, |show, frame| {
        assert_eq!(frame, Rect::new(2, 696, 1196, 64));
        show
    });
    assert!(!a.tucked.get() && b.tucked.get());
}

#[test]
fn closing_during_dwell_and_rejoining_before_delivery_require_a_new_wait() {
    let group = Rc::new(EdgeReveals::default());
    let mut a = dock(&group, Edge::Bottom, 64);
    let b = dock(&group, Edge::Bottom, 40);
    let now = Instant::now();
    assert!(a.after_wait(LEFT, now, WAIT).is_none());
    drop(b);
    assert!(a.after_wait(LEFT, now + WAIT, WAIT).is_none());
    let queued = a.after_wait(LEFT, now + WAIT * 2, WAIT).unwrap();
    let b = dock(&group, Edge::Bottom, 40);
    queued.apply(LEFT, false, |_, _| panic!("old assignment even though the point still fits"));
    let pending = a.after_wait(LEFT, now + WAIT * 3, Duration::ZERO).unwrap();
    let (region, scale) = a.layout.unwrap();
    a.layout(Some(("B", region, scale)));
    a.layout(Some(("A", region, scale)));
    pending.apply(LEFT, false, |_, _| panic!("same coordinates on another display"));
    let pending = a.after_wait(LEFT, now + WAIT * 4, Duration::ZERO).unwrap();
    drop(a);
    let mut replacement = dock(&group, Edge::Bottom, 64);
    pending.apply(LEFT, false, |_, _| panic!("destroyed window"));
    assert!(replacement.after_wait(LEFT, now + WAIT * 5, WAIT).is_none());
    assert!(replacement.after_wait(RIGHT, now + WAIT * 5, WAIT).is_none());
    let fresh = replacement.after_wait(RIGHT, now + WAIT * 6, WAIT).unwrap();
    fresh.apply(RIGHT, false, |show, _| show);
    assert!(b.tucked.get() && !replacement.tucked.get());
}

#[test]
fn dragging_to_two_pixels_leaves_the_deeper_part_to_the_other_dock() {
    let group = Rc::new(EdgeReveals::default());
    let mut a = dock(&group, Edge::Bottom, 64);
    let mut b = dock(&group, Edge::Bottom, 40);
    let now = Instant::now();
    let queued = b.after_wait(RIGHT, now, Duration::ZERO).unwrap();
    let initial = EdgeBar { side: Edge::Bottom, thickness: 64, length: None };
    let drag = EdgeDrag::new(initial, (200, 696), WORK, 1.0, Some(SCREEN)).unwrap();
    let bar = EdgeBar { thickness: drag.thickness((200, 758)), ..initial };
    let region = EdgeRegion::new(bar, SCREEN, WORK, 1.0).unwrap();
    assert_eq!(region.frame, Rect::new(2, 758, 1196, 2));
    a.layout(Some(("A", region, 1.0)));
    queued.apply(RIGHT, false, |_, _| panic!("assignment before resize"));
    let deep = Some((599, 757));
    assert!(a.after_wait(deep, now, Duration::ZERO).is_none());
    let reveal = b.after_wait(deep, now, Duration::ZERO).unwrap();
    reveal.apply(deep, false, |show, frame| {
        assert_eq!(frame, Rect::new(2, 720, 1196, 40));
        show
    });
    assert!(a.after_wait(RIGHT, now, Duration::ZERO).is_none());
    let thin = a.after_wait(LEFT, now, Duration::ZERO).unwrap();
    thin.apply(LEFT, false, |show, frame| {
        assert_eq!(frame, region.frame);
        show
    });
    assert!(!a.tucked.get() && !b.tucked.get());
}
