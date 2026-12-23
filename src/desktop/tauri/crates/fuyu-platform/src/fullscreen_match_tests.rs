use super::{
    area_shares_display, covers, display_for_area, display_is_fullscreen_space, display_of_front, fills_work_area,
    front_window_is_maximized, fullscreen_display, fullscreen_on_island_monitor, is_win32_fullscreen_window,
    is_taskbar_covered, is_win32_maximized_window, ns_visible_to_cg_area, pick_front_window, reports_a_fullscreen_app, win32_cover,
    win32_covers_monitor, win32_fill, Area, Cover, DisplayInfo, FrontWindow, FullscreenReport,
    IntRect, OnScreen, StackedWindow, Win32FullscreenCandidate, WindowInfo, WorkDisplay,
};

fn win(pid: i64, x: f64, y: f64, width: f64, height: f64) -> WindowInfo {
    WindowInfo { pid, bounds: Area { x, y, width, height }, alpha: 1.0 }
}

#[test]
fn a_window_covers_a_display_only_when_its_edges_match() {
    let display = Area { x: 0.0, y: 0.0, width: 1710.0, height: 1107.0 };
    assert!(covers(Area { x: 0.0, y: 0.0, width: 1710.0, height: 1107.0 }, display));
    assert!(covers(Area { x: 0.5, y: 0.0, width: 1709.5, height: 1107.0 }, display));
    assert!(!covers(Area { x: 0.0, y: 33.0, width: 1710.0, height: 1074.0 }, display));
    let right = Area { x: 1710.0, y: 0.0, width: 1920.0, height: 1080.0 };
    assert!(!covers(Area { x: 0.0, y: 0.0, width: 1710.0, height: 1107.0 }, right));
    assert!(right.contains(2000.0, 10.0) && !right.contains(100.0, 10.0));
}

#[test]
fn external_native_fullscreen_skips_hidden_and_revealed_titlebar_windows() {
    let external = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let displays = [DisplayInfo { area: external, fullscreen_space: true }];

    let hidden_titlebar = [
        win(500, 0.0, -32.0, 3008.0, 32.0),
        win(500, 0.0, 0.0, 3008.0, 1692.0),
    ];
    assert_eq!(pick_front_window(&hidden_titlebar, &displays), Some(external));
    assert_eq!(display_of_front(&hidden_titlebar, &displays), Some(external));
    assert_eq!(fullscreen_display(&hidden_titlebar, &displays), Some(external));

    let revealed_titlebar = [
        win(500, 0.0, 24.0, 3008.0, 32.0),
        win(500, 0.0, 0.0, 3008.0, 1692.0),
    ];
    assert_eq!(pick_front_window(&revealed_titlebar, &displays), Some(external));
    assert_eq!(fullscreen_display(&revealed_titlebar, &displays), Some(external));
}

#[test]
fn hidden_titlebar_intruding_into_display_above_still_detects_fullscreen_below() {
    let upper = Area { x: 0.0, y: -1440.0, width: 2560.0, height: 1440.0 };
    let lower = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let displays = [
        DisplayInfo { area: upper, fullscreen_space: false },
        DisplayInfo { area: lower, fullscreen_space: true },
    ];
    let windows = [
        win(500, 0.0, -32.0, 3008.0, 32.0),
        win(500, 0.0, 0.0, 3008.0, 1692.0),
    ];
    assert_eq!(pick_front_window(&windows, &displays), Some(lower));
    assert_eq!(fullscreen_display(&windows, &displays), Some(lower));
}

#[test]
fn notched_builtin_display_distinguishes_native_fullscreen_from_zoomed_window() {
    let builtin = Area { x: 0.0, y: 0.0, width: 1512.0, height: 982.0 };
    let below_notch = Area { x: 0.0, y: 38.0, width: 1512.0, height: 944.0 };

    let fullscreen_displays = [DisplayInfo { area: builtin, fullscreen_space: true }];
    let fullscreen_windows = [
        win(600, 0.0, -32.0, 1512.0, 32.0),
        WindowInfo { pid: 600, bounds: below_notch, alpha: 1.0 },
    ];
    assert_eq!(fullscreen_display(&fullscreen_windows, &fullscreen_displays), Some(builtin));

    let desktop_displays = [DisplayInfo { area: builtin, fullscreen_space: false }];
    let zoomed_windows = [WindowInfo { pid: 600, bounds: below_notch, alpha: 1.0 }];
    assert_eq!(fullscreen_display(&zoomed_windows, &desktop_displays), None);
}

#[test]
fn borderless_fullscreen_on_regular_space_is_detected_while_zoomed_external_is_not() {
    let external = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let displays = [DisplayInfo { area: external, fullscreen_space: false }];

    let borderless = [win(700, 0.0, 0.0, 3008.0, 1692.0)];
    assert_eq!(fullscreen_display(&borderless, &displays), Some(external));

    let zoomed = [win(700, 0.0, 30.0, 3008.0, 1662.0)];
    assert_eq!(fullscreen_display(&zoomed, &displays), None);
}

#[test]
fn normal_window_in_front_does_not_pick_same_app_fullscreen_on_other_display() {
    let main = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let side = Area { x: -2560.0, y: 0.0, width: 2560.0, height: 1440.0 };
    let displays = [
        DisplayInfo { area: main, fullscreen_space: false },
        DisplayInfo { area: side, fullscreen_space: true },
    ];
    let windows = [
        win(800, 200.0, 120.0, 1200.0, 800.0),
        win(800, -2560.0, 0.0, 2560.0, 1440.0),
    ];
    assert_eq!(
        pick_front_window(&windows, &displays),
        Some(Area { x: 200.0, y: 120.0, width: 1200.0, height: 800.0 })
    );
    assert_eq!(fullscreen_display(&windows, &displays), None);
}

#[test]
fn transparent_and_tiny_sentinel_windows_are_skipped() {
    let external = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let displays = [DisplayInfo { area: external, fullscreen_space: false }];
    let windows = [
        WindowInfo { pid: 100, bounds: Area { x: 100.0, y: 100.0, width: 400.0, height: 300.0 }, alpha: 0.0 },
        win(101, 10.0, 10.0, 1.0, 1.0),
        win(500, 0.0, 0.0, 3008.0, 1692.0),
    ];
    assert_eq!(fullscreen_display(&windows, &displays), Some(external));
}

#[test]
fn display_space_lookup_matches_by_id_or_single_shared_space() {
    let multi = vec![("A".to_string(), false), ("B".to_string(), true)];
    assert!(!display_is_fullscreen_space(&multi, Some("A")));
    assert!(display_is_fullscreen_space(&multi, Some("B")));
    assert!(!display_is_fullscreen_space(&multi, Some("C")));
    assert!(!display_is_fullscreen_space(&multi, None));

    let shared = vec![("Main".to_string(), true)];
    assert!(display_is_fullscreen_space(&shared, Some("UUID-1")));
    assert!(display_is_fullscreen_space(&shared, None));
    assert!(!display_is_fullscreen_space(&[], Some("A")));
}

#[test]
fn top_tucked_island_above_screen_top_still_belongs_to_its_display() {
    let main = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let side = Area { x: 3008.0, y: 0.0, width: 2560.0, height: 1440.0 };
    let displays = [main, side];

    let top_tucked_edge = Area { x: 1353.0, y: -27.0, width: 302.0, height: 34.0 };
    assert_eq!(display_for_area(top_tucked_edge, &displays), Some(main));
    assert!(area_shares_display(top_tucked_edge, main, &displays));
    assert!(!area_shares_display(top_tucked_edge, side, &displays));

    let top_tucked_hidden = Area { x: 1353.0, y: -34.0, width: 302.0, height: 33.8 };
    assert_eq!(display_for_area(top_tucked_hidden, &displays), Some(main));
    assert!(area_shares_display(top_tucked_hidden, main, &displays));
    assert!(!area_shares_display(top_tucked_hidden, side, &displays));

    let side_top_tucked = Area { x: 4137.0, y: -27.0, width: 302.0, height: 34.0 };
    assert_eq!(display_for_area(side_top_tucked, &displays), Some(side));
    assert!(area_shares_display(side_top_tucked, side, &displays));
    assert!(!area_shares_display(side_top_tucked, main, &displays));
}

#[test]
fn top_corner_hidden_tuck_stays_on_its_own_display_next_to_taller_neighbor() {
    let main = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let taller_right = Area { x: 3008.0, y: -200.0, width: 2560.0, height: 1440.0 };
    let displays = [main, taller_right];

    let top_right_hidden = Area { x: 2706.0, y: -34.0, width: 302.0, height: 33.8 };
    assert_eq!(display_for_area(top_right_hidden, &displays), Some(main));
    assert!(area_shares_display(top_right_hidden, main, &displays));
    assert!(!area_shares_display(top_right_hidden, taller_right, &displays));
}

#[test]
fn side_and_bottom_tucked_islands_stay_on_their_display_even_off_edge() {
    let left_display = Area { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 };
    let right_display = Area { x: 1920.0, y: 0.0, width: 1920.0, height: 1080.0 };
    let displays = [left_display, right_display];

    let left_tucked_in = Area { x: 0.0, y: 500.0, width: 12.0, height: 72.0 };
    assert!(area_shares_display(left_tucked_in, left_display, &displays));
    assert!(!area_shares_display(left_tucked_in, right_display, &displays));

    let left_tucked_off = Area { x: -16.0, y: 500.0, width: 12.0, height: 72.0 };
    assert!(area_shares_display(left_tucked_off, left_display, &displays));
    assert!(!area_shares_display(left_tucked_off, right_display, &displays));

    let right_tucked_in = Area { x: 3828.0, y: 500.0, width: 12.0, height: 72.0 };
    assert!(area_shares_display(right_tucked_in, right_display, &displays));
    assert!(!area_shares_display(right_tucked_in, left_display, &displays));

    let right_tucked_off = Area { x: 3844.0, y: 500.0, width: 12.0, height: 72.0 };
    assert!(area_shares_display(right_tucked_off, right_display, &displays));
    assert!(!area_shares_display(right_tucked_off, left_display, &displays));

    let bottom_tucked_edge = Area { x: 809.0, y: 1074.0, width: 302.0, height: 34.0 };
    assert!(area_shares_display(bottom_tucked_edge, left_display, &displays));
    assert!(!area_shares_display(bottom_tucked_edge, right_display, &displays));

    let bottom_tucked_hidden = Area { x: 809.0, y: 1081.0, width: 302.0, height: 34.0 };
    assert!(area_shares_display(bottom_tucked_hidden, left_display, &displays));
    assert!(!area_shares_display(bottom_tucked_hidden, right_display, &displays));
}

#[test]
fn stacked_displays_assign_clipped_and_overlapping_islands_to_the_owning_display() {
    let upper = Area { x: 0.0, y: -1440.0, width: 2560.0, height: 1440.0 };
    let lower = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let displays = [upper, lower];

    let lower_top_clipped = Area { x: 1353.0, y: 0.0, width: 302.0, height: 34.0 };
    assert!(area_shares_display(lower_top_clipped, lower, &displays));
    assert!(!area_shares_display(lower_top_clipped, upper, &displays));

    let upper_bottom_clipped = Area { x: 1129.0, y: -34.0, width: 302.0, height: 34.0 };
    assert!(area_shares_display(upper_bottom_clipped, upper, &displays));
    assert!(!area_shares_display(upper_bottom_clipped, lower, &displays));

    let upper_top_tucked = Area { x: 1129.0, y: -1467.0, width: 302.0, height: 34.0 };
    assert!(area_shares_display(upper_top_tucked, upper, &displays));
    assert!(!area_shares_display(upper_top_tucked, lower, &displays));
}

#[test]
fn win32_fullscreen_candidate_matches_borderless_and_f11_while_rejecting_ordinary_maximized_and_shell() {
    let monitor = IntRect { left: 0, top: 0, right: 1920, bottom: 1080 };
    let base = Win32FullscreenCandidate {
        pid: 4200,
        own_pid: 1000,
        visible: true,
        minimized: false,
        maximized: false,
        cloaked: false,
        has_caption: false,
        has_thick_frame: false,
        tool_or_overlay_ex_style: false,
        is_never_fullscreen: false,
        class_name: "RiotWindowClass",
        window_rect: Some(monitor),
        monitor_rect: Some(monitor),
    };
    assert!(is_win32_fullscreen_window(base));

    let borderless_popup_game = Win32FullscreenCandidate {
        has_caption: false,
        has_thick_frame: false,
        maximized: false,
        class_name: "UnrealWindow",
        ..base
    };
    assert!(is_win32_fullscreen_window(borderless_popup_game));

    let browser_f11_from_maximized = Win32FullscreenCandidate {
        maximized: true,
        has_caption: false,
        has_thick_frame: false,
        class_name: "Chrome_WidgetWin_1",
        ..base
    };
    assert!(is_win32_fullscreen_window(browser_f11_from_maximized));

    let custom_titlebar_pseudo_maximized = Win32FullscreenCandidate {
        maximized: false,
        has_caption: false,
        has_thick_frame: true,
        class_name: "Qt51514QWindowIcon",
        window_rect: Some(IntRect { left: 0, top: 0, right: 1920, bottom: 1080 }),
        ..base
    };
    assert!(!is_win32_fullscreen_window(custom_titlebar_pseudo_maximized));

    let custom_titlebar_maximized_autohide_taskbar = Win32FullscreenCandidate {
        maximized: true,
        has_caption: false,
        has_thick_frame: true,
        class_name: "Qt51514QWindowIcon",
        window_rect: Some(IntRect { left: 0, top: 0, right: 1920, bottom: 1080 }),
        ..base
    };
    assert!(!is_win32_fullscreen_window(custom_titlebar_maximized_autohide_taskbar));

    let offscreen_caption_fullscreen = Win32FullscreenCandidate {
        has_caption: true,
        maximized: false,
        window_rect: Some(IntRect { left: -8, top: -31, right: 1928, bottom: 1088 }),
        ..base
    };
    assert!(is_win32_fullscreen_window(offscreen_caption_fullscreen));

    let ordinary_maximized_autohide_taskbar = Win32FullscreenCandidate {
        has_caption: true,
        maximized: true,
        class_name: "Chrome_WidgetWin_1",
        window_rect: Some(IntRect { left: -8, top: -8, right: 1928, bottom: 1088 }),
        ..base
    };
    assert!(!is_win32_fullscreen_window(ordinary_maximized_autohide_taskbar));

    let snapped_captioned_window = Win32FullscreenCandidate {
        has_caption: true,
        maximized: false,
        class_name: "Chrome_WidgetWin_1",
        window_rect: Some(IntRect { left: -7, top: 0, right: 1927, bottom: 1087 }),
        ..base
    };
    assert!(!is_win32_fullscreen_window(snapped_captioned_window));

    let partial_borderless = Win32FullscreenCandidate {
        window_rect: Some(IntRect { left: 0, top: 0, right: 1920, bottom: 1032 }),
        ..base
    };
    assert!(!is_win32_fullscreen_window(partial_borderless));

    assert!(!is_win32_fullscreen_window(Win32FullscreenCandidate { pid: 1000, ..base }));
    assert!(!is_win32_fullscreen_window(Win32FullscreenCandidate { pid: 0, ..base }));
    assert!(!is_win32_fullscreen_window(Win32FullscreenCandidate { visible: false, ..base }));
    assert!(!is_win32_fullscreen_window(Win32FullscreenCandidate { minimized: true, ..base }));
    assert!(!is_win32_fullscreen_window(Win32FullscreenCandidate { cloaked: true, ..base }));
    assert!(!is_win32_fullscreen_window(Win32FullscreenCandidate { tool_or_overlay_ex_style: true, ..base }));
    for shell_class in ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "MultitaskingViewFrame", "TaskSwitcherWnd"] {
        assert!(!is_win32_fullscreen_window(Win32FullscreenCandidate { class_name: shell_class, ..base }), "{shell_class}");
    }
}

const GAME: u32 = 41;
const BROWSER: u32 = 42;
const TOOL: u32 = 43;
const REPORTS: [FullscreenReport; 3] = [FullscreenReport::Busy, FullscreenReport::Exclusive, FullscreenReport::Presenting];

fn front(program: u32) -> FrontWindow {
    FrontWindow { program: Some(program), on_island_monitor: true, fullscreen: false, is_maximized: false }
}

const ISLAND_IN_FRONT: FrontWindow = FrontWindow { program: None, on_island_monitor: true, fullscreen: false, is_maximized: false };

fn here(process: u32, cover: Cover) -> StackedWindow {
    StackedWindow { process, on_island_monitor: true, is_ordinary: cover != Cover::Layer, is_floating: false, cover }
}

fn elsewhere(process: u32, cover: Cover) -> StackedWindow {
    StackedWindow { on_island_monitor: false, ..here(process, cover) }
}

#[test]
fn fullscreen_on_another_monitor_does_not_count_for_the_island_while_other_windows_are_in_front() {
    let video_elsewhere = elsewhere(TOOL, Cover::Fullscreen);
    let game_here = here(GAME, Cover::Fullscreen);
    let browser_here = here(BROWSER, Cover::Nothing);
    let game_in_front = FrontWindow { fullscreen: true, ..front(GAME) };
    let video_in_front = FrontWindow { on_island_monitor: false, fullscreen: true, ..front(TOOL) };

    for report in REPORTS {
        assert!(fullscreen_on_island_monitor(game_in_front, report, &[]));
        assert!(!fullscreen_on_island_monitor(video_in_front, report, &[browser_here]));

        assert!(!fullscreen_on_island_monitor(ISLAND_IN_FRONT, report, &[video_elsewhere, browser_here]));
        assert!(!fullscreen_on_island_monitor(ISLAND_IN_FRONT, report, &[video_elsewhere]));
        assert!(fullscreen_on_island_monitor(ISLAND_IN_FRONT, report, &[video_elsewhere, game_here]));

        assert!(!fullscreen_on_island_monitor(front(BROWSER), report, &[browser_here, video_elsewhere]));
    }
    assert!(!fullscreen_on_island_monitor(front(BROWSER), FullscreenReport::Busy, &[browser_here, game_here]));
}

#[test]
fn an_exclusive_game_whose_window_is_smaller_than_the_monitor_covers_the_island() {
    let game_here = here(GAME, Cover::Nothing);
    assert!(fullscreen_on_island_monitor(front(GAME), FullscreenReport::Exclusive, &[game_here]));
    let browser_behind = here(BROWSER, Cover::Fullscreen);
    assert!(fullscreen_on_island_monitor(front(GAME), FullscreenReport::Exclusive, &[game_here, browser_behind]));

    for report in [FullscreenReport::Busy, FullscreenReport::Presenting] {
        assert!(!fullscreen_on_island_monitor(front(GAME), report, &[game_here]));
    }
    let game_elsewhere = FrontWindow { on_island_monitor: false, ..front(GAME) };
    assert!(!fullscreen_on_island_monitor(game_elsewhere, FullscreenReport::Exclusive, &[elsewhere(GAME, Cover::Nothing)]));
    assert!(!fullscreen_on_island_monitor(ISLAND_IN_FRONT, FullscreenReport::Exclusive, &[here(BROWSER, Cover::Nothing)]));
}

#[test]
fn an_exclusive_game_on_another_monitor_leaves_the_island_alone_while_an_ordinary_window_is_in_front() {
    for cover in [Cover::Fullscreen, Cover::Filled] {
        let windows = [here(BROWSER, Cover::Nothing), elsewhere(GAME, cover)];
        assert!(!fullscreen_on_island_monitor(front(BROWSER), FullscreenReport::Exclusive, &windows));
    }
}

#[test]
fn a_game_with_black_bars_from_a_second_window_covers_the_island() {
    let picture = here(GAME, Cover::Nothing);
    let bars = here(GAME, Cover::Fullscreen);
    assert!(fullscreen_on_island_monitor(front(GAME), FullscreenReport::Busy, &[picture, bars]));
    assert!(fullscreen_on_island_monitor(ISLAND_IN_FRONT, FullscreenReport::Busy, &[picture, bars]));

    let video_elsewhere = elsewhere(BROWSER, Cover::Fullscreen);
    assert!(!fullscreen_on_island_monitor(front(BROWSER), FullscreenReport::Busy, &[here(BROWSER, Cover::Nothing), video_elsewhere]));
}

#[test]
fn a_game_enlarged_by_a_magnifier_covers_the_island() {
    let layer = here(TOOL, Cover::Layer);
    let game_here = here(GAME, Cover::Nothing);
    assert!(fullscreen_on_island_monitor(front(GAME), FullscreenReport::Busy, &[layer, game_here]));

    assert!(!fullscreen_on_island_monitor(front(GAME), FullscreenReport::Presenting, &[layer, game_here]));
    assert!(!fullscreen_on_island_monitor(ISLAND_IN_FRONT, FullscreenReport::Busy, &[layer, game_here]));
    assert!(!fullscreen_on_island_monitor(front(GAME), FullscreenReport::Busy, &[elsewhere(TOOL, Cover::Layer), game_here]));
    for other in [elsewhere(BROWSER, Cover::Fullscreen), elsewhere(BROWSER, Cover::Filled), here(BROWSER, Cover::Fullscreen)] {
        assert!(!fullscreen_on_island_monitor(front(GAME), FullscreenReport::Busy, &[layer, game_here, other]), "{other:?}");
    }
}

const MAGNIFIER_CLASS: &str = "Window_Magpie_967EB565-6F73-4E94-AE53-00CC42592A22";
const SCREEN: IntRect = IntRect { left: 0, top: 0, right: 3840, bottom: 2160 };

fn maximized(class_name: &str, has_caption: bool, has_thick_frame: bool, outset: i32) -> Win32FullscreenCandidate<'_> {
    Win32FullscreenCandidate {
        pid: BROWSER,
        own_pid: 1000,
        visible: true,
        minimized: false,
        maximized: true,
        cloaked: false,
        has_caption,
        has_thick_frame,
        tool_or_overlay_ex_style: false,
        is_never_fullscreen: false,
        class_name,
        window_rect: Some(IntRect { left: -outset, top: -outset, right: SCREEN.right + outset, bottom: SCREEN.bottom + outset }),
        monitor_rect: Some(SCREEN),
    }
}

#[test]
fn a_video_full_screen_from_a_maximized_browser_on_another_monitor_leaves_the_island_alone() {
    let video = win32_cover(maximized("Chrome_WidgetWin_1", false, false, 0));
    let watermark = win32_cover(Win32FullscreenCandidate { maximized: false, tool_or_overlay_ex_style: true, ..maximized("Watermark", false, false, 0) });
    let windows = [here(TOOL, watermark), here(GAME, Cover::Nothing), elsewhere(BROWSER, video)];
    assert!(!fullscreen_on_island_monitor(front(GAME), FullscreenReport::Busy, &windows));
    assert!(!fullscreen_on_island_monitor(front(GAME), FullscreenReport::Busy, &windows[..2]));
    let magnifier = win32_cover(maximized(MAGNIFIER_CLASS, false, false, 0));
    assert!(!fullscreen_on_island_monitor(front(GAME), FullscreenReport::Busy, &[here(TOOL, magnifier), here(GAME, Cover::Nothing), elsewhere(BROWSER, video)]));

    assert!(fullscreen_on_island_monitor(ISLAND_IN_FRONT, FullscreenReport::Busy, &[here(BROWSER, video)]));
}

#[test]
fn a_small_window_kept_on_top_of_a_fullscreen_one_does_not_hide_it_from_the_island() {
    let small = here(TOOL, Cover::Nothing);
    let floating = StackedWindow { is_floating: true, ..small };
    let game_here = here(GAME, Cover::Fullscreen);
    assert!(fullscreen_on_island_monitor(ISLAND_IN_FRONT, FullscreenReport::Busy, &[floating, game_here]));

    let game_on_top = StackedWindow { is_floating: true, ..game_here };
    assert!(fullscreen_on_island_monitor(ISLAND_IN_FRONT, FullscreenReport::Busy, &[game_on_top, here(BROWSER, Cover::Nothing)]));

    assert!(!fullscreen_on_island_monitor(ISLAND_IN_FRONT, FullscreenReport::Busy, &[small, game_here]));
    assert!(!fullscreen_on_island_monitor(front(TOOL), FullscreenReport::Busy, &[small, game_here]));
    let video_elsewhere = elsewhere(GAME, Cover::Fullscreen);
    for windows in [&[floating, video_elsewhere][..], &[floating, here(BROWSER, Cover::Nothing), video_elsewhere], &[floating, here(BROWSER, Cover::Nothing), game_here]] {
        assert!(!fullscreen_on_island_monitor(ISLAND_IN_FRONT, FullscreenReport::Busy, windows));
    }
}

#[test]
fn what_a_window_covers_tells_fullscreen_from_maximized_ones_and_magnifiers() {
    let monitor = IntRect { left: 0, top: 0, right: 2560, bottom: 1440 };
    let game = Win32FullscreenCandidate {
        pid: 4200,
        own_pid: 1000,
        visible: true,
        minimized: false,
        maximized: false,
        cloaked: false,
        has_caption: false,
        has_thick_frame: false,
        tool_or_overlay_ex_style: false,
        is_never_fullscreen: false,
        class_name: "UnrealWindow",
        window_rect: Some(monitor),
        monitor_rect: Some(monitor),
    };
    let layer = Win32FullscreenCandidate { tool_or_overlay_ex_style: true, class_name: MAGNIFIER_CLASS, ..game };
    let small = Some(IntRect { left: 320, top: 180, right: 1920, bottom: 1260 });
    assert_eq!(win32_cover(game), Cover::Fullscreen);
    assert_eq!(win32_cover(Win32FullscreenCandidate { has_thick_frame: true, ..game }), Cover::Filled);
    for tool_or_overlay_ex_style in [true, false] {
        assert_eq!(win32_cover(Win32FullscreenCandidate { tool_or_overlay_ex_style, ..layer }), Cover::Layer);
    }

    assert_eq!(win32_cover(Win32FullscreenCandidate { class_name: "Watermark", ..layer }), Cover::Nothing);
    assert_eq!(win32_cover(Win32FullscreenCandidate { maximized: true, has_thick_frame: true, ..game }), Cover::Nothing);
    for hidden in [
        Win32FullscreenCandidate { pid: 1000, ..layer },
        Win32FullscreenCandidate { visible: false, ..layer },
        Win32FullscreenCandidate { minimized: true, ..layer },
        Win32FullscreenCandidate { cloaked: true, ..layer },
        Win32FullscreenCandidate { class_name: "WorkerW", ..layer },
        Win32FullscreenCandidate { window_rect: small, ..layer },
    ] {
        assert_eq!(win32_cover(hidden), Cover::Nothing, "{hidden:?}");
    }
}

#[test]
fn start_menu_and_search_filling_a_monitor_without_a_taskbar_are_not_fullscreen_apps() {
    let monitor = IntRect { left: 0, top: 0, right: 2560, bottom: 1440 };
    let start_menu = Win32FullscreenCandidate {
        pid: 4200,
        own_pid: 1000,
        visible: true,
        minimized: false,
        maximized: false,
        cloaked: false,
        has_caption: false,
        has_thick_frame: false,
        tool_or_overlay_ex_style: false,
        is_never_fullscreen: false,
        class_name: "Windows.UI.Core.CoreWindow",
        window_rect: Some(monitor),
        monitor_rect: Some(monitor),
    };
    assert!(!is_win32_fullscreen_window(start_menu));
    assert!(is_win32_fullscreen_window(Win32FullscreenCandidate { class_name: "ApplicationFrameWindow", ..start_menu }));
}

fn front_of(window: Win32FullscreenCandidate<'_>) -> FrontWindow {
    FrontWindow { fullscreen: win32_covers_monitor(window), is_maximized: is_win32_maximized_window(window), ..front(window.pid) }
}

fn is_active(report: FullscreenReport, window: Win32FullscreenCandidate<'_>, is_covered_elsewhere: bool) -> bool {
    reports_a_fullscreen_app(report, window, || is_covered_elsewhere, Vec::new) || is_win32_fullscreen_window(window)
}

#[test]
fn a_maximized_window_without_a_title_bar_is_maximized_and_not_full_screen() {
    let busy = FullscreenReport::Busy;
    for (name, class_name) in [("WPF None, also with transparency", "HwndWrapper[App;;]"), ("Qt frameless with a sizing border", "Qt6QWindowIcon")] {
        let window = maximized(class_name, false, true, 8);
        assert!(!is_active(busy, window, false), "{name}");
        assert!(!fullscreen_on_island_monitor(front_of(window), busy, &[here(BROWSER, win32_cover(window))]), "{name}");
        assert!(!fullscreen_on_island_monitor(front_of(window), busy, &[here(TOOL, Cover::Layer), here(BROWSER, Cover::Nothing)]), "{name}");
        assert!(is_active(FullscreenReport::Presenting, window, false), "{name}");
        assert!(is_active(FullscreenReport::Exclusive, window, false), "{name}");
        assert!(fullscreen_on_island_monitor(front_of(window), FullscreenReport::Exclusive, &[]), "{name}");
    }
}

#[test]
fn a_full_screen_page_and_the_frameless_windows_that_look_the_same_still_hide_the_island() {
    let busy = FullscreenReport::Busy;
    for name in ["browser F11 or video from maximized", "WPF None with NoResize", "Electron without a thick frame", "Qt frameless"] {
        let window = maximized("Chrome_WidgetWin_1", false, false, 0);
        assert!(is_active(busy, window, false), "{name}");
        assert!(fullscreen_on_island_monitor(front_of(window), busy, &[]), "{name}");
    }
    let store_app = maximized("ApplicationFrameWindow", false, true, 0);
    let game_with_a_border = Win32FullscreenCandidate { maximized: false, ..maximized("UnrealWindow", false, true, 0) };
    for window in [store_app, game_with_a_border] {
        assert!(is_active(busy, window, false), "{window:?}");
        assert!(fullscreen_on_island_monitor(front_of(window), busy, &[]), "{window:?}");
    }
}

#[test]
fn a_program_the_user_listed_counts_as_maximized_when_it_fills_the_screen() {
    let busy = FullscreenReport::Busy;
    for (maximized_state, has_caption) in [(true, false), (false, false), (true, true)] {
        let looks_fullscreen = Win32FullscreenCandidate { maximized: maximized_state, ..maximized("Chrome_WidgetWin_1", has_caption, false, 0) };
        let listed = Win32FullscreenCandidate { is_never_fullscreen: true, ..looks_fullscreen };
        assert!(!is_active(busy, listed, false), "{listed:?}");
        assert!(!is_active(FullscreenReport::Nothing, listed, false), "{listed:?}");
        assert_eq!(win32_cover(listed), Cover::Nothing, "{listed:?}");
        assert!(!fullscreen_on_island_monitor(front_of(listed), busy, &[here(BROWSER, win32_cover(listed))]), "{listed:?}");
        assert!(!fullscreen_on_island_monitor(ISLAND_IN_FRONT, busy, &[here(BROWSER, win32_cover(listed))]), "{listed:?}");
    }
}

#[test]
fn a_listed_program_does_not_hide_another_full_screen_app_or_exclusive_full_screen() {
    let busy = FullscreenReport::Busy;
    let listed = Win32FullscreenCandidate { is_never_fullscreen: true, ..maximized("Chrome_WidgetWin_1", false, false, 0) };
    assert!(is_active(busy, listed, true));
    assert!(is_active(FullscreenReport::Exclusive, listed, false));
    assert!(fullscreen_on_island_monitor(front_of(listed), FullscreenReport::Exclusive, &[]));

    let elsewhere_in_front = FrontWindow { on_island_monitor: false, ..front_of(listed) };
    assert!(fullscreen_on_island_monitor(elsewhere_in_front, busy, &[elsewhere(BROWSER, win32_cover(listed)), here(GAME, Cover::Fullscreen)]));

    let small = Some(IntRect { left: 320, top: 180, right: 1920, bottom: 1260 });
    let dialog = Win32FullscreenCandidate { maximized: false, window_rect: small, ..listed };
    assert!(is_active(busy, dialog, false));
    assert!(!is_win32_maximized_window(dialog));
}

#[test]
fn a_maximized_window_behind_the_one_in_front_does_not_turn_on_do_not_disturb() {
    let busy = FullscreenReport::Busy;
    let bare = maximized("HwndWrapper[App;;]", false, true, 8);
    let page = maximized("Chrome_WidgetWin_1", false, false, 0);
    let listed = Win32FullscreenCandidate { is_never_fullscreen: true, ..page };
    let titled = maximized("Chrome_WidgetWin_1", true, true, 9);
    let small = Win32FullscreenCandidate { maximized: false, window_rect: Some(IntRect { left: 320, top: 180, right: 1920, bottom: 1260 }), ..titled };
    let desktop = Win32FullscreenCandidate { maximized: false, class_name: "Progman", ..page };
    let own = Win32FullscreenCandidate { pid: 1000, ..small };
    let store_page = maximized("ApplicationFrameWindow", false, true, 0);
    let game_with_a_border = Win32FullscreenCandidate { maximized: false, ..maximized("UnrealWindow", false, true, 0) };
    let tool_game = Win32FullscreenCandidate { tool_or_overlay_ex_style: true, ..page };
    let layer = Win32FullscreenCandidate { maximized: false, tool_or_overlay_ex_style: true, class_name: MAGNIFIER_CLASS, ..page };
    let is_on = |report, front, behind: &[Win32FullscreenCandidate<'_>]| {
        let windows = || behind.iter().map(|window| OnScreen { monitor: SCREEN, fill: win32_fill(*window) }).collect();
        reports_a_fullscreen_app(report, front, || panic!("the window in front explains nothing"), windows)
    };
    for front in [small, titled, desktop, own] {
        for behind in [bare, listed] {
            assert!(!is_on(busy, front, &[front, behind]), "{front:?} {behind:?}");
            for full in [page, store_page, game_with_a_border, layer] {
                assert!(is_on(busy, front, &[front, behind, full]), "{front:?} {full:?}");
            }
            for report in [FullscreenReport::Exclusive, FullscreenReport::Presenting] {
                assert!(is_on(report, front, &[front, behind]), "{front:?}");
            }
        }
        assert!(is_on(busy, front, &[front, titled]), "nothing explains the report, {front:?}");
    }
    for front in [page, store_page, game_with_a_border, tool_game] {
        let read_none = || -> Vec<OnScreen> { panic!("the window in front is full screen") };
        assert!(reports_a_fullscreen_app(busy, front, || false, read_none), "{front:?}");
    }
}

#[test]
fn do_not_disturb_stays_on_while_another_app_is_full_screen_next_to_a_maximized_window() {
    let busy = FullscreenReport::Busy;
    let bare = maximized("HwndWrapper[App;;]", false, true, 8);
    let titled = maximized("Chrome_WidgetWin_1", true, true, 9);
    assert!(is_active(busy, bare, true));
    assert!(is_active(busy, titled, false));
    assert!(!is_active(FullscreenReport::Nothing, titled, false));
    for window in [titled, bare] {
        assert!(!fullscreen_on_island_monitor(front_of(window), busy, &[here(BROWSER, Cover::Nothing), elsewhere(GAME, Cover::Fullscreen)]));
    }
}

#[test]
fn a_maximized_window_in_front_on_another_monitor_leaves_a_video_on_the_islands_monitor_full_screen() {
    let video_here = here(GAME, Cover::Fullscreen);
    for window in [maximized("Chrome_WidgetWin_1", true, true, 9), maximized("HwndWrapper[App;;]", false, true, 8)] {
        let front = FrontWindow { on_island_monitor: false, ..front_of(window) };
        let in_front = elsewhere(BROWSER, Cover::Nothing);
        assert!(fullscreen_on_island_monitor(front, FullscreenReport::Busy, &[in_front, video_here]));
        assert!(!fullscreen_on_island_monitor(front, FullscreenReport::Busy, &[in_front, here(GAME, Cover::Nothing)]));
    }
}

#[test]
fn macos_work_area_conversion_and_maximized_matching_handle_menubar_dock_margins_and_other_pids() {
    let primary_work = ns_visible_to_cg_area(0.0, 70.0, 1512.0, 874.0, 982.0);
    assert_eq!(primary_work, Area { x: 0.0, y: 38.0, width: 1512.0, height: 874.0 });

    let upper_work = ns_visible_to_cg_area(0.0, 982.0, 2560.0, 1416.0, 982.0);
    assert_eq!(upper_work, Area { x: 0.0, y: -1416.0, width: 2560.0, height: 1416.0 });

    let lower_work = ns_visible_to_cg_area(0.0, -1020.0, 1920.0, 996.0, 982.0);
    assert_eq!(lower_work, Area { x: 0.0, y: 1006.0, width: 1920.0, height: 996.0 });

    let screen = WorkDisplay {
        display: Area { x: 0.0, y: 0.0, width: 1512.0, height: 982.0 },
        work: primary_work,
    };
    assert!(fills_work_area(Area { x: 0.0, y: 38.0, width: 1512.0, height: 874.0 }, screen));
    assert!(fills_work_area(Area { x: 8.0, y: 46.0, width: 1496.0, height: 858.0 }, screen));
    assert!(!fills_work_area(Area { x: 0.0, y: 0.0, width: 1512.0, height: 982.0 }, screen));
    assert!(!fills_work_area(Area { x: 0.0, y: 38.0, width: 756.0, height: 874.0 }, screen));
    assert!(!fills_work_area(Area { x: 120.0, y: 80.0, width: 1200.0, height: 760.0 }, screen));

    let left_dock = WorkDisplay {
        display: Area { x: 1512.0, y: 0.0, width: 1920.0, height: 1080.0 },
        work: Area { x: 1576.0, y: 24.0, width: 1856.0, height: 1056.0 },
    };
    let screens = [screen, left_dock];

    let windows = [
        win(500, 0.0, 38.0, 1512.0, 874.0),
        win(600, 200.0, 120.0, 900.0, 600.0),
    ];
    assert!(front_window_is_maximized(&windows, 500, &screens));
    assert!(!front_window_is_maximized(&windows, 600, &screens));
    assert!(!front_window_is_maximized(&windows, 999, &screens));

    let small_in_front_of_maximized = [
        win(500, 240.0, 140.0, 800.0, 560.0),
        win(500, 0.0, 38.0, 1512.0, 874.0),
    ];
    assert!(!front_window_is_maximized(&small_in_front_of_maximized, 500, &screens));

    let short_dialog_in_front_of_maximized = [
        win(500, 420.0, 260.0, 440.0, 110.0),
        win(500, 0.0, 38.0, 1512.0, 874.0),
    ];
    assert!(!front_window_is_maximized(&short_dialog_in_front_of_maximized, 500, &screens));

    let chrome_strip_above_maximized = [
        win(700, 1576.0, 24.0, 1856.0, 36.0),
        win(700, 1576.0, 24.0, 1856.0, 1056.0),
    ];
    assert!(front_window_is_maximized(&chrome_strip_above_maximized, 700, &screens));

    let detached_strip_immediately_above_content = [
        win(700, 1576.0, 24.0, 1856.0, 10.0),
        win(700, 1576.0, 34.0, 1856.0, 1046.0),
    ];
    assert!(front_window_is_maximized(&detached_strip_immediately_above_content, 700, &screens));
}

#[test]
fn a_taskbar_is_covered_by_the_first_window_that_fills_its_screen() {
    let other = IntRect { left: SCREEN.right, right: SCREEN.right * 2, ..SCREEN };
    let bare = maximized("HwndWrapper[App;;]", false, true, 8);
    let titled = maximized("Chrome_WidgetWin_1", true, true, 9);
    let page = maximized("Chrome_WidgetWin_1", false, false, 0);
    let listed = Win32FullscreenCandidate { is_never_fullscreen: true, ..page };
    let store_page = maximized("ApplicationFrameWindow", false, true, 0);
    let beside_the_taskbar = Win32FullscreenCandidate { window_rect: Some(IntRect { bottom: SCREEN.bottom - 60, ..SCREEN }), ..bare };
    let small = Win32FullscreenCandidate { maximized: false, window_rect: Some(IntRect { left: 320, top: 180, right: 1920, bottom: 1260 }), ..titled };
    let watermark = Win32FullscreenCandidate { maximized: false, tool_or_overlay_ex_style: true, class_name: "Watermark", ..page };
    let covered = |windows: &[Win32FullscreenCandidate<'_>]| {
        let windows: Vec<OnScreen> = windows.iter().map(|window| OnScreen { monitor: SCREEN, fill: win32_fill(*window) }).collect();
        assert!(!is_taskbar_covered(other, &windows));
        is_taskbar_covered(SCREEN, &windows)
    };
    for window in [bare, listed, page, store_page] {
        assert!(covered(&[window]), "{window:?}");
        assert!(covered(&[small, watermark, window, titled]), "{window:?}");
        assert!(!covered(&[titled, window]), "the taskbar shows below an ordinary maximized window, {window:?}");
        assert!(!covered(&[Win32FullscreenCandidate { minimized: true, ..window }]), "{window:?}");
    }
    assert!(!covered(&[beside_the_taskbar]));
    assert!(!covered(&[]));
}
