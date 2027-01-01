use crate::arbiter::tide::{RISES_MS, is_urgent, level, next_change};

const END: f64 = 1_000_000.0;

#[test]
fn the_water_rises_only_in_the_last_two_minutes_and_is_full_at_the_end() {
    assert_eq!(level(END, END - RISES_MS - 1.0), None);
    assert_eq!(level(END, END - RISES_MS), Some(0.05));
    assert_eq!(level(END, END - RISES_MS / 2.0), Some(0.55));
    assert_eq!((level(END, END), level(END, END + 5_000.0)), (Some(1.0), Some(1.0)));
    assert_eq!(level(f64::NAN, END), None);
    assert!(!is_urgent(0.7) && is_urgent(0.75));
}

#[test]
fn it_wakes_once_for_each_step_and_then_never_again() {
    let mut now = END - RISES_MS - 30_000.0;
    let mut seen = Vec::new();
    while let Some(due) = next_change(END, now) {
        assert!(due > now, "{due} after {now}");
        now = due;
        seen.extend(level(END, now));
    }
    assert_eq!(seen.len(), 20);
    assert!(seen.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(seen.last(), Some(&1.0));
}
