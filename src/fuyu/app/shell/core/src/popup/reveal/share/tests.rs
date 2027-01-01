use super::*;
use crate::popup::{EdgeBar, EdgeRegion};

fn owners<const N: usize>(bars: [&EdgeShare; N], at: (i32, i32)) -> [bool; N] {
    bars.map(|bar| bar.claim().contains(at))
}

#[test]
fn equal_short_bars_keep_their_original_union_in_mac_points() {
    let group = Rc::new(EdgeReveals::default());
    let a = group.join(Edge::Bottom);
    let b = group.join(Edge::Bottom);
    let screen = Rect::new(-1600, -100, 1600, 900);
    let work = Rect::new(-1600, -76, 1600, 820);
    let bar = EdgeBar { side: Edge::Bottom, thickness: 40, length: Some(300) };
    let region = EdgeRegion::new(bar, screen, work, 1.0).unwrap();
    assert_eq!(region.frame, Rect::new(-950, 704, 300, 40));
    assert_eq!(region.trigger, Rect::new(-950, 738, 300, 6));
    b.place("mac", region.trigger);
    a.place("mac", region.trigger);
    for x in -951..=-650 {
        for y in 737..=744 {
            let inside = (738..744).contains(&y);
            assert_eq!(owners([&a, &b], (x, y)), [
                inside && (-950..-800).contains(&x),
                inside && (-800..-650).contains(&x),
            ]);
        }
    }
}

#[test]
fn nested_and_adjacent_bars_keep_uncontested_pixels_and_only_divide_the_overlap() {
    let group = Rc::new(EdgeReveals::default());
    let long = group.join(Edge::Bottom);
    let short = group.join(Edge::Bottom);
    let adjacent = group.join(Edge::Bottom);
    let full = Rect::new(2, 754, 1196, 6);
    long.place("A", full);
    short.place("A", Rect::new(480, 754, 240, 6));
    for x in 1..=1198 {
        let mine = (600..720).contains(&x);
        assert_eq!(owners([&long, &short], (x, 759)), [(2..1198).contains(&x) && !mine, mine]);
    }
    long.place("A", Rect::new(2, 754, 478, 6));
    adjacent.place("A", Rect::new(720, 754, 478, 6));
    for x in 1..=1198 {
        assert_eq!(owners([&long, &short, &adjacent], (x, 754)), [
            (2..480).contains(&x), (480..720).contains(&x), (720..1198).contains(&x),
        ]);
    }
    long.place("A", full);
    adjacent.place("A", Rect::new(540, 754, 120, 6));
    for x in 2..1198 {
        let hits = owners([&long, &short, &adjacent], (x, 755));
        assert_eq!(hits.iter().filter(|&&hit| hit).count(), 1);
        assert_eq!(hits[2], (620..660).contains(&x));
    }
}

#[test]
fn vertical_bars_split_along_y_on_a_scaled_negative_windows_monitor() {
    let group = Rc::new(EdgeReveals::default());
    let a = group.join(Edge::Right);
    let b = group.join(Edge::Right);
    let screen = Rect::new(-1500, -120, 1500, 900);
    let work = Rect::new(-1500, -120, 1500, 840);
    let bar = EdgeBar { side: Edge::Right, thickness: 40, length: Some(200) };
    let region = EdgeRegion::new(bar, screen, work, 1.5).unwrap();
    assert_eq!(region.frame, Rect::new(-63, 151, 60, 300));
    assert_eq!(region.trigger, Rect::new(-12, 151, 9, 300));
    a.place("left", region.trigger);
    b.place("left", region.trigger);
    assert_eq!(owners([&a, &b], (-12, 300)), [true, false]);
    assert_eq!(owners([&a, &b], (-4, 301)), [false, true]);
    assert_eq!(owners([&a, &b], (-3, 301)), [false, false]);
    assert_eq!(owners([&a, &b], (-8, 451)), [false, false]);
    let before = a.claim();
    b.place("other", region.trigger);
    assert!(!before.current());
    assert_eq!(owners([&a, &b], (-8, 301)), [true, true]);
    let alone = a.claim();
    b.place("left", region.trigger);
    assert!(!alone.current());
    assert_eq!(owners([&a, &b], (-8, 301)), [false, true]);
}

#[test]
fn tiny_intersections_do_not_starve_bars_with_room_elsewhere() {
    let group = Rc::new(EdgeReveals::default());
    let bars: Vec<_> = [24, 24, 22, 22, 20, 18, 16, 14, 12, 10, 8, 6, 4, 2].into_iter().map(|length| {
        let bar = group.join(Edge::Bottom);
        bar.place("main", Rect::new(-length / 2, 40, length, 6));
        bar
    }).collect();
    for x in -12..12 {
        assert_eq!(bars.iter().filter(|bar| bar.claim().contains((x, 40))).count(), 1);
    }
    for bar in bars.iter().take(8) {
        assert!((-12..12).any(|x| bar.claim().contains((x, 40))));
    }
}

#[test]
fn a_single_pixel_has_one_stable_owner_and_is_released_only_by_its_own_window() {
    let group = Rc::new(EdgeReveals::default());
    let other = Rc::new(EdgeReveals::default());
    let a = group.join(Edge::Top);
    let b = group.join(Edge::Top);
    let independent = other.join(Edge::Top);
    let trigger = Rect::new(-1, 2, 1, 1);
    for bar in [&a, &b, &independent] {
        bar.place("main", trigger);
    }
    let first = a.claim();
    for _ in 0..3 {
        b.place("main", trigger);
        a.place("main", trigger);
        assert_eq!(owners([&a, &b, &independent], (-1, 2)), [true, false, true]);
        assert!(first.current());
    }
    a.leave();
    assert!(!first.current());
    assert!(b.claim().contains((-1, 2)));
    let next = group.join(Edge::Top);
    next.place("main", trigger);
    drop(a);
    drop(b);
    assert!(next.claim().contains((-1, 2)));
    let last = next.claim();
    drop(group);
    assert!(!last.current());
}
