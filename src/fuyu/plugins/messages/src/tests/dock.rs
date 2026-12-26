use crate::dock::{Dock, unread_of};
use crate::flash::Flashes;
use crate::source::Flash;

const MINUTE: i64 = 60_000;

#[test]
fn the_first_count_is_only_where_to_start() {
    let mut dock = Dock::default();
    assert!(!dock.grew_to(5, 0));
    assert!(!dock.grew_to(5, 3_000));
    assert!(dock.grew_to(6, 6_000));
    assert!(!dock.grew_to(2, 9_000));
    assert!(dock.grew_to(3, 12_000));
    dock.cleared(15_000);
    assert!(dock.grew_to(1, 18_000));
}

#[test]
fn a_count_that_comes_back_with_the_program_is_old() {
    let mut dock = Dock::default();
    dock.grew_to(5, 0);
    dock.out_of_sight();
    assert!(!dock.grew_to(5, MINUTE));
    dock.out_of_sight();
    dock.cleared(2 * MINUTE);
    assert!(
        !dock.grew_to(5, 3 * MINUTE),
        "it opened and then loaded its old count"
    );
    dock.out_of_sight();
    dock.cleared(4 * MINUTE);
    assert!(dock.grew_to(7, 5 * MINUTE), "two came while it was closed");
}

#[test]
fn after_three_quiet_minutes_the_first_one_is_news() {
    let started = |after: i64| {
        let mut dock = Dock::default();
        dock.out_of_sight();
        dock.cleared(1_000);
        dock.grew_to(1, 1_000 + after)
    };
    assert!(!started(2 * MINUTE));
    assert!(started(3 * MINUTE));
}

#[test]
fn reads_the_text_of_a_badge() {
    assert_eq!(unread_of(""), None);
    assert_eq!(unread_of(" 12 "), Some(12));
    assert_eq!(unread_of("99+"), Some(99));
    assert_eq!(unread_of("•"), Some(1));
    assert_eq!(unread_of("0"), Some(1));
}

#[test]
fn a_steady_flash_is_told_once_until_it_was_quiet() {
    let mut flashes = Flashes::default();
    let mut flash = |at: i64| flashes.is_news("wechat", Flash::AfterQuiet, true, at);
    assert!(flash(0));
    assert!((1..60).all(|second| !flash(second * 1_000)));
    assert!(!flash(68_999));
    assert!(flash(78_999));
}

#[test]
fn other_programs_flash_once_while_the_reminder_is_there() {
    let mut flashes = Flashes::default();
    assert!(flashes.is_news("line", Flash::Once, false, 0));
    assert!(!flashes.is_news("line", Flash::Once, true, 60_000));
    assert!(flashes.is_news("line", Flash::Once, false, 61_000));
    flashes.words_came("line", 70_000);
    assert!(
        !flashes.is_news("line", Flash::Once, false, 71_999),
        "it belongs to the words"
    );
    assert!(flashes.is_news("line", Flash::Once, false, 72_000));
}
