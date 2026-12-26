use super::super::*;

#[test]
fn tuck_and_reveal_move_monotonically_between_physical_positions() {
    for (start, target) in [((665, 0), (665, -32)), ((-900, -32), (-900, 270))] {
        assert_eq!(slide_position(start, target, 0.0), start);
        assert_eq!(slide_position(start, target, 1.0), target);
        let middle = slide_position(start, target, 0.3);
        assert_ne!(middle, start);
        assert_ne!(middle, target);
        let mut last = start;
        for frame in 1..=40 {
            let current = slide_position(start, target, frame as f64 / 40.0);
            assert_eq!(current.0, start.0);
            if target.1 < start.1 {
                assert!(current.1 <= last.1 && current.1 >= target.1);
            } else {
                assert!(current.1 >= last.1 && current.1 <= target.1);
            }
            last = current;
        }
    }
}

#[test]
fn an_update_heading_where_the_slide_ends_lets_it_finish() {
    let running = Some(Slide {
        generation: 7,
        target: (900, 12),
    });
    assert!(continues_slide(running, 7, (900, 12), false));
    assert!(!continues_slide(running, 7, (900, -24), false));
    assert!(!continues_slide(running, 7, (900, 12), true));
    assert!(!continues_slide(running, 8, (900, 12), false));
    assert!(!continues_slide(None, 7, (900, 12), false));
}

#[test]
fn a_slide_ends_when_its_time_is_over_and_no_time_ends_it_at_once() {
    use std::time::Duration;
    let whole = Duration::from_millis(400);
    assert_eq!(slide_progress(Duration::ZERO, whole), 0.0);
    assert_eq!(slide_progress(whole / 4, whole), 0.25);
    assert_eq!(slide_progress(whole * 2, whole), 1.0);
    assert_eq!(slide_progress(Duration::ZERO, Duration::ZERO), 1.0);
}
