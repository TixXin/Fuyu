use crate::bar::fit::{
    FIRST_PAINT_GRACE_MS, FirstPaint, HeldWidths, declared_floor, hold_width, width_until_painted,
};

#[test]
fn a_reading_that_changes_every_second_settles_on_one_width() {
    let mut held = None;
    let mut seen = Vec::new();
    for measured in [
        118.0, 121.0, 116.0, 124.0, 119.0, 122.0, 117.0, 125.0, 120.0, 104.0, 126.0, 105.0, 120.0,
    ] {
        let next = hold_width(held, measured, 0.0);
        held = Some(next);
        if !seen.contains(&next) {
            seen.push(next);
        }
    }
    assert_eq!(seen, [120.0, 128.0]);
}

#[test]
fn an_item_grows_at_once_and_only_shrinks_once_it_is_clearly_narrower() {
    assert_eq!(hold_width(Some(120.0), 150.0, 0.0), 152.0);
    assert_eq!(hold_width(Some(152.0), 140.0, 0.0), 152.0);
    assert_eq!(hold_width(Some(152.0), 128.0, 0.0), 152.0);
    assert_eq!(hold_width(Some(152.0), 120.0, 0.0), 120.0);
    assert_eq!(hold_width(None, 0.0, 0.0), 0.0);
}

#[test]
fn a_declared_width_is_the_floor() {
    assert_eq!(hold_width(None, 30.0, 66.0), 66.0);
    assert_eq!(hold_width(Some(66.0), 90.0, 66.0), 96.0);
    assert_eq!(hold_width(Some(96.0), 20.0, 66.0), 96.0);
    assert_eq!(hold_width(Some(104.0), 20.0, 66.0), 66.0);
}

#[test]
fn a_declared_width_that_is_not_a_finite_positive_number_counts_as_no_floor() {
    assert_eq!(declared_floor(Some(120.0)), 120.0);
    for bad in [Some(-5.0), Some(f64::NAN), Some(f64::INFINITY), None] {
        assert_eq!(declared_floor(bad), 0.0);
    }
}

#[test]
fn held_widths_sum_with_one_gap_each_and_report_only_real_changes() {
    let mut fit = HeldWidths::default();
    assert!(fit.report("monitor", 121.0, 0.0));
    assert!(fit.report("clock", 40.0, 66.0));
    assert_eq!(fit.total(), 128.0 + 8.0 + 66.0 + 8.0);
    assert!(!fit.report("monitor", 124.0, 0.0));
    assert!(fit.forget("clock"));
    assert_eq!(fit.total(), 136.0);
    assert!(!fit.forget("clock"));
}

#[test]
fn an_overflow_hold_adds_width_until_dropped() {
    let mut fit = HeldWidths::default();
    assert!(!fit.overflowing());
    fit.report("plugin", 80.0, 0.0);
    assert!(!fit.overflowing());
    assert!(fit.hold_overflow(Some(400.0)));
    assert!(fit.overflowing() && fit.total() >= 400.0);
    assert!(fit.hold_overflow(None));
    assert!(!fit.overflowing());
}

#[test]
fn a_remounted_item_keeps_its_previous_width_until_it_has_painted() {
    let shown = |width| FirstPaint {
        width,
        retry_in: None,
    };
    assert_eq!(
        width_until_painted(0.0, 48.0, false, 1000, 1020),
        FirstPaint {
            width: 48.0,
            retry_in: Some(FIRST_PAINT_GRACE_MS - 20)
        }
    );
    assert_eq!(
        width_until_painted(52.0, 48.0, false, 1000, 1030),
        shown(52.0)
    );
    assert_eq!(width_until_painted(0.0, 52.0, true, 1000, 1040), shown(0.0));
    let late = 1000 + FIRST_PAINT_GRACE_MS;
    assert_eq!(
        width_until_painted(0.0, 48.0, false, 1000, late),
        shown(0.0)
    );
    assert_eq!(width_until_painted(0.0, 0.0, false, 1000, 1010), shown(0.0));
}
