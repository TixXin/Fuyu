use super::*;

const MAIN: Pixels = Pixels { left: 0, top: 0, right: 1512, bottom: 982 };
const SIDE: Pixels = Pixels { left: 1512, top: 0, right: 4072, bottom: 1440 };

fn shown(process: i64, area: Pixels) -> Shown {
    Shown { process, area, clear: false }
}

fn displays(main: bool, side: bool) -> [Display; 2] {
    [Display { area: MAIN, full_space: main }, Display { area: SIDE, full_space: side }]
}

#[test]
fn a_window_over_the_whole_screen_or_in_its_own_space_is_full_screen() {
    let zoomed = Pixels::new(1512, 25, 2560, 1415);
    assert_eq!(covered(&[shown(1, SIDE)], &displays(false, false)), Some(1));
    assert_eq!(covered(&[shown(1, zoomed)], &displays(false, false)), None);
    assert_eq!(covered(&[shown(1, zoomed)], &displays(false, true)), Some(1));
    assert_eq!(covered(&[shown(1, Pixels::new(0, 32, 1512, 950))], &displays(true, false)), Some(0));
    assert_eq!(covered(&[shown(2, Pixels::new(100, 100, 800, 600)), shown(1, SIDE)], &displays(false, false)), None);
    assert_eq!(covered(&[], &displays(true, true)), None);
    assert_eq!(covered(&[shown(1, MAIN)], &[]), None);
}

#[test]
fn hidden_windows_and_the_title_strip_of_the_full_screen_one_are_looked_past() {
    let strip = shown(1, Pixels::new(1512, 0, 2560, 52));
    let ghost = Shown { clear: true, ..shown(2, MAIN) };
    let dot = shown(2, Pixels::new(5, 5, 1, 1));
    assert_eq!(covered(&[ghost, dot, strip, shown(1, SIDE)], &displays(false, false)), Some(1));
    assert_eq!(covered(&[strip, shown(3, SIDE)], &displays(false, false)), None);
}

#[test]
fn a_title_strip_reaching_into_the_screen_above_belongs_to_the_one_below() {
    let stacked = [Display { area: MAIN, full_space: false }, Display { area: Pixels::new(0, 982, 1512, 982), full_space: false }];
    let strip = shown(1, Pixels::new(0, 930, 1512, 52));
    assert_eq!(covered(&[strip, shown(1, stacked[1].area)], &stacked), Some(1));
}

#[test]
fn an_island_tucked_past_the_edge_stays_on_its_own_screen() {
    let displays = displays(false, false);
    assert_eq!(nearest(Pixels::new(600, -300, 300, 300), &displays), Some(0));
    assert_eq!(nearest(Pixels::new(2600, -300, 300, 300), &displays), Some(1));
    assert_eq!(nearest(Pixels::new(1400, 0, 300, 100), &displays), Some(1));
    assert_eq!(nearest(MAIN, &[]), None);
}
