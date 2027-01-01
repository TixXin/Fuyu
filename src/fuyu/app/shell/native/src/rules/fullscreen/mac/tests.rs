use super::*;

const MAIN: Pixels = Pixels { left: 0, top: 0, right: 1512, bottom: 982 };
const SIDE: Pixels = Pixels { left: 1512, top: 0, right: 4072, bottom: 1440 };

fn shown(process: i64, area: Pixels) -> Shown {
    Shown { process, area, clear: false, listed: false }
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
    assert_eq!(front_window(&[ghost, dot, strip, shown(1, SIDE)], &displays(false, false)), Some(SIDE));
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

fn check_panel<const N: usize>(panel: Pixels, areas: [Pixels; N], expected: usize) {
    use crate::screen::{self, Screen, Spot};

    let displays = areas.map(|area| Display { area, full_space: false });
    let screens = areas.map(|area| Screen { id: String::new(), area, work: area, scale: 1.0, primary: false, notch: None });
    let over = screen::nearest(&screens, Spot::Over(panel));
    let index = over.and_then(|chosen| screens.iter().position(|screen| std::ptr::eq(screen, chosen)));
    assert_eq!(index, Some(expected));
    assert_eq!(nearest(panel, &displays), index, "{panel:?} on {areas:?}");
}

#[test]
fn a_panel_split_across_screens_follows_the_last_largest_overlap() {
    let main = Pixels::new(0, 0, 1920, 1080);
    let left = Pixels::new(-1920, 0, 1920, 1080);
    let above = Pixels::new(0, -1080, 1920, 1080);
    let panel = Pixels::new(-600, 0, 1200, 760);
    check_panel(panel, [main, left], 1);
    check_panel(panel, [left, main], 1);
    check_panel(Pixels::new(-599, 0, 1200, 760), [main, left], 0);
    check_panel(Pixels::new(-601, 0, 1200, 760), [main, left], 1);
    check_panel(Pixels::new(-600, 0, 1201, 760), [main, left], 0);
    check_panel(Pixels::new(0, -380, 1200, 760), [main, above], 1);
    check_panel(panel, [main, main], 1);
    let three = [-600, -200, 200].map(|x| Pixels::new(x, 0, 400, 1080));
    check_panel(panel, three, 2);
    check_panel(Pixels::new(-600, 0, 1000, 760), three, 1);
}

#[test]
fn an_offscreen_panel_prefers_the_first_screen_at_the_shortest_distance() {
    let left = Pixels::new(-1920, 0, 1920, 1080);
    let right = Pixels::new(1, 0, 1920, 1080);
    check_panel(Pixels::new(-600, -760, 1200, 760), [left, right], 0);
    check_panel(Pixels::new(-599, -760, 1200, 760), [left, right], 1);
}

#[test]
fn a_tied_application_still_belongs_to_the_first_display_for_front_and_fullscreen() {
    let displays = displays(true, false);
    let area = Pixels::new(912, 0, 1200, 760);
    let windows = [shown(1, area)];
    assert_eq!(nearest(area, &displays), Some(1));
    assert_eq!(front_of(1, &windows, &displays, &[MAIN, SIDE]), Some((0, false)));
    assert_eq!(covered_all(&windows, &displays), vec![0]);
}

#[test]
fn a_zoomed_window_fills_what_the_menu_bar_and_the_dock_leave() {
    let displays = displays(false, false);
    let works = [Pixels::new(0, 38, 1512, 874), Pixels::new(1576, 24, 2496, 1416)];
    let front = |windows: &[Shown]| front_of(5, windows, &displays, &works);
    let zoomed = shown(5, works[0]);
    let small = shown(5, Pixels::new(240, 140, 800, 560));
    let filled = [
        vec![zoomed, shown(6, Pixels::new(200, 120, 900, 600))],
        vec![shown(6, MAIN), zoomed],
        vec![shown(5, Pixels::new(8, 46, 1496, 858))],
        vec![shown(5, Pixels::new(0, 38, 1512, 36)), zoomed],
        vec![shown(5, Pixels::new(0, 38, 1512, 10)), shown(5, Pixels::new(0, 48, 1512, 864))],
    ];
    for windows in filled {
        assert_eq!(front(&windows), Some((0, true)), "{windows:?}");
    }
    for windows in [vec![shown(5, MAIN)], vec![shown(5, Pixels::new(0, 38, 756, 874))], vec![small, zoomed], vec![shown(5, Pixels::new(420, 260, 440, 110)), zoomed]] {
        assert_eq!(front(&windows), Some((0, false)), "{windows:?}");
    }
    assert_eq!(front(&[shown(5, works[1])]), Some((1, true)));
    assert_eq!(front(&[shown(6, works[1])]), None);
}

#[test]
fn listed_apps_are_ignored_and_secondary_fullscreen_spaces_stay_covered() {
    let never = ["/Applications/Safari.app/".to_owned(), "iTerm2.app".to_owned(), r"C:\Apps\Game.exe".to_owned(), ".app".to_owned()];
    assert!(is_listed(&never, &["/Applications/Safari.app/Contents/MacOS/Safari"]));
    assert!(is_listed(&never, &["/Applications/Safari.app/"]));
    assert!(is_listed(&never, &["iterm2"]));
    assert!(is_listed(&never, &["Game"]));
    assert!(!is_listed(&never, &["Finder", "", "/", ".app"]));

    let listed_main = Shown { listed: true, ..shown(1, Pixels::new(0, 38, 1512, 944)) };
    assert_eq!(covered(&[listed_main], &displays(true, false)), None);
    assert!(covered_all(&[listed_main], &displays(true, false)).is_empty());

    let small_side = shown(2, Pixels::new(1700, 100, 800, 600));
    let full_main = shown(1, Pixels::new(0, 38, 1512, 944));
    assert_eq!(covered_all(&[small_side, full_main], &displays(true, false)), vec![0]);
    assert_eq!(covered_all(&[small_side, listed_main], &displays(true, false)), Vec::<usize>::new());

    let borderless_main = shown(1, MAIN);
    let listed_borderless_main = Shown { listed: true, ..borderless_main };
    let small_main = shown(3, Pixels::new(100, 100, 500, 400));
    assert_eq!(covered_all(&[small_side, borderless_main], &displays(false, false)), vec![0]);
    assert_eq!(covered_all(&[small_side, listed_borderless_main], &displays(false, false)), Vec::<usize>::new());
    assert_eq!(covered_all(&[small_side, small_main, borderless_main], &displays(false, false)), Vec::<usize>::new());
}

#[test]
fn built_in_main_display_identifier_matches_dual_monitor_space_tables() {
    let spaces = [("Main".to_owned(), true), ("EXT-UUID".to_owned(), false)];
    assert!(is_full_space(&spaces, "BUILTIN-UUID", Some("Main"), true));
    assert!(is_full_space(&spaces, "BUILTIN-UUID", None, true));
    assert!(!is_full_space(&spaces, "EXT-UUID", Some("EXT-UUID"), false));
    assert!(!is_full_space(&spaces, "OTHER-UUID", None, false));
}
