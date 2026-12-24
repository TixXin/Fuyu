use super::*;

fn cover(window: isize) -> Option<Cover> {
    Some(Cover { window, class: format!("C{window}") })
}

fn at(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

#[test]
fn a_lost_place_is_taken_back_five_times_a_minute_and_then_left_alone() {
    let mut guard = Guard::default();
    assert_eq!(guard.step(Now::Lost, None, at(0)), Step { raise: true, note: Some(Note::Lost) });
    for second in 1..5 {
        assert_eq!(guard.step(Now::Lost, None, at(second)), Step { raise: true, note: None });
    }
    assert_eq!(guard.step(Now::Lost, None, at(5)), Step { raise: false, note: Some(Note::GaveUp) });
    assert_eq!(guard.step(Now::Lost, None, at(600)), Step::NOTHING);
}

#[test]
fn tries_older_than_a_minute_do_not_count() {
    let mut guard = Guard::default();
    for second in [0, 20, 40, 61, 81, 101, 122, 142] {
        assert!(guard.step(Now::Lost, None, at(second)).raise, "{second}");
    }
}

#[test]
fn getting_the_place_back_from_outside_starts_over() {
    let mut guard = Guard::default();
    for second in 0..6 {
        guard.step(Now::Lost, None, at(second));
    }
    guard.step(Now::Kept, None, at(7));
    assert!(guard.step(Now::Lost, None, at(8)).raise);
}

#[test]
fn a_window_that_keeps_coming_on_top_wins_after_five_raises() {
    let mut guard = Guard::default();
    assert_eq!(guard.step(Now::Kept, cover(1), at(0)).note, Some(Note::Covered { class: "C1".into() }));
    for _ in 0..4 {
        assert_eq!(guard.step(Now::Kept, cover(1), at(0)), Step { raise: true, note: None });
    }
    assert_eq!(guard.step(Now::Kept, cover(1), at(0)), Step { raise: false, note: Some(Note::LeftUnder { class: "C1".into() }) });
    assert_eq!(guard.step(Now::Kept, cover(1), at(0)), Step::NOTHING);
    assert!(guard.step(Now::Kept, cover(2), at(0)).raise);
}

#[test]
fn a_gap_without_a_cover_starts_the_count_again() {
    let mut guard = Guard::default();
    for _ in 0..6 {
        guard.step(Now::Kept, cover(1), at(0));
    }
    guard.step(Now::Kept, None, at(0));
    assert!(guard.step(Now::Kept, cover(1), at(0)).raise);
}

#[test]
fn a_fullscreen_program_or_a_hidden_island_clears_everything() {
    let mut guard = Guard::default();
    for second in 0..6 {
        guard.step(Now::Lost, None, at(second));
    }
    assert_eq!(guard.step(Now::Rest, None, at(6)), Step::NOTHING);
    assert_eq!(guard.step(Now::Lost, None, at(7)).note, Some(Note::Lost));
}

#[test]
fn a_bar_along_the_top_is_told_from_a_floating_ball() {
    let (screen, work) = (Pixels::new(0, 0, 1920, 1080), Pixels::new(0, 40, 1920, 1040));
    assert!(is_top_bar(&Pixels::new(0, 0, 1920, 40), &screen, &work));
    assert!(!is_top_bar(&Pixels::new(900, 0, 60, 40), &screen, &work));
    assert!(!is_top_bar(&Pixels::new(0, 0, 1920, 300), &screen, &work));
    assert!(!is_top_bar(&Pixels::new(0, 0, 1920, 40), &screen, &screen));
}

const ISLAND: Pixels = Pixels { left: 100, top: 0, right: 400, bottom: 60 };

fn above(left: i32, top: i32, right: i32, bottom: i32) -> Above {
    Above { area: Pixels { left, top, right, bottom }, seen: true, own: false, lets_clicks_through: false, popup: false, class: "ImagePreviewWnd".into() }
}

#[test]
fn only_windows_that_share_some_area_with_the_island_count_as_covering_it() {
    assert!(covers(&above(0, 0, 200, 200), &ISLAND, None));
    assert!(covers(&above(150, 10, 160, 20), &ISLAND, None));
    assert!(!covers(&above(400, 0, 500, 60), &ISLAND, None));
    assert!(!covers(&above(100, 60, 400, 120), &ISLAND, None));
}

#[test]
fn system_shell_surfaces_are_never_pushed_under_the_island() {
    for class in ["Shell_TrayWnd", "Windows.UI.Core.CoreWindow", "#32768"] {
        assert!(!covers(&Above { class: class.into(), ..above(0, 0, 500, 500) }, &ISLAND, None), "{class}");
    }
}

#[test]
fn windows_nobody_sees_our_own_and_those_that_let_clicks_through_do_not_count() {
    let other = above(0, 0, 500, 500);
    assert!(covers(&other, &ISLAND, None));
    assert!(!covers(&Above { seen: false, ..other.clone() }, &ISLAND, None));
    assert!(!covers(&Above { own: true, ..other.clone() }, &ISLAND, None));
    assert!(!covers(&Above { lets_clicks_through: true, ..other }, &ISLAND, None));
}

#[test]
fn popup_filter_only_allows_opaque_top_bars_when_island_sits_over_top_bar() {
    let area = |top: i32| Pixels { left: 0, top, right: 2880, bottom: 1800 };
    let over = Some((area(0), area(48)));
    let bar = Above { popup: true, ..above(0, 0, 2880, 48) };
    let menu = Above { popup: true, ..above(20, 40, 320, 400) };
    assert!(covers(&Above { popup: false, ..menu.clone() }, &ISLAND, over));
    assert!(covers(&bar, &ISLAND, over));
    assert!(!covers(&bar, &ISLAND, None));
    assert!(!covers(&Above { lets_clicks_through: true, ..bar }, &ISLAND, over));
    assert!(!covers(&menu, &ISLAND, over));
}

#[test]
fn detects_lost_topmost_when_any_window_above_is_not_topmost() {
    assert!(!is_lost(true, []));
    assert!(!is_lost(true, [true, true]));
    assert!(is_lost(false, []));
    assert!(is_lost(false, [true]));
    assert!(is_lost(true, [false]));
    assert!(is_lost(true, [true, false, true]));
}
