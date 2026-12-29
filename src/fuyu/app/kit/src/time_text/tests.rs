use gpui::TestAppContext;
use jiff::tz::TimeZone;

use super::*;
use crate::words::Lang;
use crate::testing::{Seen, show};

#[gpui::test]
fn time_walks_by_itself_and_stops_at_the_end(cx: &mut TestAppContext) {
    let start = cx.update(|cx| now_ms(cx));
    let cx = show(cx, move |_, _| TimeText::new("left", Clock::Countdown(start + 3000)));
    let before = cx.nodes().into_iter().find(|node| node.role() == Role::Time).and_then(|node| node.label().map(str::to_owned));
    assert_eq!(before.as_deref(), Some("00:03"));
    cx.wait(1000);
    cx.need(Role::Time, "00:02");
    cx.wait(2000);
    cx.need(Role::Time, "00:00");
}

#[test]
fn the_wait_for_another_width_ends_where_a_digit_comes_or_goes() {
    let zone = TimeZone::UTC;
    let digits = |text: &str| text.chars().map(|letter| if letter.is_ascii_digit() { '0' } else { letter }).collect::<String>();
    let (hour, day) = (3_600_000_u64, 86_400_000_u64);
    let now = 40 * day;
    let clocks = [0, 1, 999, 1000, hour - 1000, hour - 999, hour, hour + 1, 10 * hour - 1000, 10 * hour, 10 * hour + 7, day - 1000, day - 999, day, day + 1, 3 * day + 5]
        .into_iter()
        .flat_map(|span| [Clock::Countdown(now + span), Clock::Elapsed(now - span), Clock::Elapsed(now + span)]);
    for clock in clocks {
        let shape = |at: u64| digits(&clock.read(at, Lang::En, &zone, false).text);
        let wait = clock.resized_in(now, Lang::En, &zone, false).map(|wait| u64::try_from(wait.as_millis()).unwrap_or_default());
        let until = wait.unwrap_or(2 * day);
        assert_eq!(shape(now), shape(now + until - 1), "{clock:?} too late");
        assert!((0..until).step_by(977_000).all(|at| shape(now + at) == shape(now)), "{clock:?} missed one");
        if wait.is_some() && until < hour && now.abs_diff(match clock { Clock::Countdown(at) | Clock::Elapsed(at) => at, _ => now }) < day {
            assert_ne!(shape(now), shape(now + until), "{clock:?} too early");
        }
    }
}

#[gpui::test]
fn old_history_does_not_keep_waking_a_window(cx: &mut TestAppContext) {
    use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};
    let old = cx.update(|cx| now_ms(cx)).saturating_sub(14 * 86_400_000);
    let drawn = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&drawn);
    let cx = show(cx, move |_, _| {
        count.fetch_add(1, Ordering::SeqCst);
        TimeText::new("history", Clock::Ago(old))
    });
    let before = drawn.load(Ordering::SeqCst);
    cx.wait(60_000);
    assert_eq!(drawn.load(Ordering::SeqCst), before);
}
