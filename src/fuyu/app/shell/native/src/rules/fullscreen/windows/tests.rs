use std::slice::from_ref;

use super::*;

const HERE: Pixels = Pixels { left: 0, top: 0, right: 3840, bottom: 2160 };
const THERE: Pixels = Pixels { left: 3840, top: 0, right: 5760, bottom: 1080 };
const GAME: u32 = 41;
const BROWSER: u32 = 42;
const TOOL: u32 = 43;
const REPORTS: [Report; 3] = [Report::Busy, Report::Exclusive, Report::Presenting];

fn full(process: u32) -> Look {
    Look { window: process as isize, process, class: "UnrealWindow".to_owned(), area: HERE, screen: HERE, ..Look::default() }
}

fn small(process: u32) -> Look {
    Look { area: Pixels::new(320, 180, 1600, 900), titled: true, sizable: true, ..full(process) }
}

fn grown(by: i32) -> Pixels {
    Pixels { left: -by, top: -by, right: HERE.right + by, bottom: HERE.bottom + by }
}

fn titled(process: u32) -> Look {
    Look { area: grown(9), maximized: true, ..small(process) }
}

fn bare(process: u32) -> Look {
    Look { titled: false, class: "HwndWrapper[App;;]".to_owned(), ..titled(process) }
}

fn store(process: u32) -> Look {
    Look { class: STORE_APP.to_owned(), maximized: true, sizable: true, ..full(process) }
}

fn magnifier() -> Look {
    Look { class: format!("{MAGNIFIER}967EB565"), overlay: true, topmost: true, ..full(TOOL) }
}

fn own() -> Look {
    Look { own: true, ..small(7) }
}

fn away(look: Look) -> Look {
    let area = if look.fills() { THERE } else { Pixels::new(4000, 100, 800, 600) };
    Look { area, screen: THERE, ..look }
}

fn see(report: Report, all: &[Look]) -> Fullscreen {
    judge(report, HERE, all.first(), || all.to_vec())
}

const HIDES: Fullscreen = Fullscreen { somewhere: true, here: true };
const ONLY_QUIET: Fullscreen = Fullscreen { somewhere: true, here: false };
const NOTHING: Fullscreen = Fullscreen { somewhere: false, here: false };

#[test]
fn a_full_screen_window_is_told_from_the_ones_that_only_look_like_it() {
    for window in [
        full(GAME),
        Look { maximized: true, class: "Chrome_WidgetWin_1".to_owned(), ..full(BROWSER) },
        Look { titled: true, area: Pixels { left: -8, top: -31, right: 3848, bottom: 2168 }, ..full(GAME) },
        Look { class: STORE_APP.to_owned(), ..full(GAME) },
    ] {
        assert_eq!(see(Report::Nothing, from_ref(&window)), HIDES, "{window:?}");
    }
    let shell = |class: &str| Look { class: class.to_owned(), ..full(TOOL) };
    for window in [
        small(BROWSER),
        titled(BROWSER),
        bare(BROWSER),
        store(BROWSER),
        Look { sizable: true, ..full(BROWSER) },
        Look { titled: true, area: Pixels { left: -7, top: 0, right: 3847, bottom: 2167 }, ..full(BROWSER) },
        Look { area: Pixels { bottom: 2112, ..HERE }, ..full(BROWSER) },
        Look { overlay: true, ..full(TOOL) },
        Look { own: true, ..full(TOOL) },
        Look { listed: true, ..full(BROWSER) },
        Look { screen: Pixels::default(), ..full(BROWSER) },
        shell("Progman"),
        shell("WorkerW"),
        shell("Shell_TrayWnd"),
        shell("Windows.UI.Core.CoreWindow"),
    ] {
        assert_eq!(see(Report::Nothing, from_ref(&window)), NOTHING, "{window:?}");
    }
    assert_eq!(judge(Report::Nothing, HERE, Some(&small(BROWSER)), || panic!("nothing to look for")), NOTHING);
    assert_eq!(see(Report::Nothing, &[]), NOTHING);
}

#[test]
fn a_locked_screen_or_a_screen_saver_keeps_what_was_known() {
    for before in [HIDES, ONLY_QUIET, NOTHING] {
        assert_eq!(unless_away(Report::Away, before, || panic!("nothing can be seen now")), before);
    }
    assert_eq!(unless_away(Report::Nothing, HIDES, || see(Report::Nothing, &[small(BROWSER)])), NOTHING);
    assert_eq!(unless_away(Report::Busy, NOTHING, || see(Report::Busy, &[full(GAME)])), HIDES);
    assert_eq!(see(Report::Away, &[]), NOTHING);
}

#[test]
fn full_screen_on_another_screen_only_keeps_things_quiet() {
    for report in REPORTS {
        assert_eq!(see(report, &[full(GAME)]), HIDES);
        assert_eq!(see(report, &[away(full(TOOL)), small(BROWSER)]), ONLY_QUIET);
        assert_eq!(see(report, &[own(), away(full(TOOL)), small(BROWSER)]), ONLY_QUIET);
        assert_eq!(see(report, &[own(), away(full(TOOL))]), ONLY_QUIET);
        assert_eq!(see(report, &[own(), away(full(TOOL)), full(GAME)]), HIDES);
        assert_eq!(see(report, &[small(BROWSER), away(full(TOOL))]), ONLY_QUIET);
        assert_eq!(see(report, &[small(BROWSER), away(Look { sizable: true, ..full(GAME) })]), ONLY_QUIET);
    }
    assert_eq!(see(Report::Busy, &[small(BROWSER), full(GAME)]), ONLY_QUIET);
}

#[test]
fn a_game_smaller_than_the_screen_still_hides_the_island() {
    assert_eq!(see(Report::Exclusive, &[small(GAME)]), HIDES);
    assert_eq!(see(Report::Exclusive, &[small(GAME), full(BROWSER)]), HIDES);
    assert_eq!(see(Report::Presenting, &[small(GAME)]), ONLY_QUIET);
    assert_eq!(see(Report::Exclusive, &[away(small(GAME))]), ONLY_QUIET);
    assert_eq!(see(Report::Exclusive, &[own(), small(BROWSER)]), ONLY_QUIET);

    let bars = Look { window: 99, ..full(GAME) };
    assert_eq!(see(Report::Busy, &[small(GAME), bars.clone()]), HIDES);
    assert_eq!(see(Report::Busy, &[own(), small(GAME), bars]), HIDES);
}

#[test]
fn a_game_enlarged_by_a_magnifier_hides_the_island() {
    let see = |report, rest: &[Look]| judge(report, HERE, Some(&small(GAME)), || [&[magnifier(), small(GAME)], rest].concat());
    assert_eq!(see(Report::Busy, &[]), HIDES);
    assert_eq!(see(Report::Presenting, &[]), ONLY_QUIET);
    for other in [away(full(BROWSER)), away(Look { sizable: true, ..full(BROWSER) }), full(BROWSER)] {
        assert_eq!(see(Report::Busy, from_ref(&other)), ONLY_QUIET, "{other:?}");
    }
    let layer_away = judge(Report::Busy, HERE, Some(&small(GAME)), || vec![away(magnifier()), small(GAME)]);
    assert_eq!(layer_away, ONLY_QUIET);
}

#[test]
fn a_maximized_window_without_a_title_bar_is_not_full_screen() {
    for window in [bare(BROWSER), Look { class: "Qt6QWindowIcon".to_owned(), ..bare(BROWSER) }] {
        assert_eq!(see(Report::Busy, from_ref(&window)), NOTHING);
        assert!(!judge(Report::Busy, HERE, Some(&window), || vec![magnifier(), window.clone()]).here);
        assert_eq!(see(Report::Presenting, from_ref(&window)), ONLY_QUIET);
        assert_eq!(see(Report::Exclusive, &[window]), HIDES);
    }
    for window in [store(BROWSER), Look { sizable: true, ..full(GAME) }] {
        assert_eq!(see(Report::Busy, from_ref(&window)), HIDES, "{window:?}");
    }
}

#[test]
fn a_program_on_the_list_counts_as_maximized() {
    for maximized in [true, false] {
        let listed = Look { listed: true, maximized, ..full(BROWSER) };
        assert_eq!(see(Report::Busy, from_ref(&listed)), NOTHING);
        assert_eq!(see(Report::Busy, &[own(), listed.clone()]), NOTHING);
        assert_eq!(see(Report::Exclusive, from_ref(&listed)), HIDES);
        assert_eq!(see(Report::Busy, &[listed.clone(), away(full(GAME))]), ONLY_QUIET);
        assert_eq!(see(Report::Busy, &[away(listed), full(GAME)]), HIDES);
    }
    let names = ["Player.exe".to_owned(), " mpv ".to_owned(), String::new()];
    assert!(is_listed(&names, "C:\\Apps\\PLAYER.EXE") && is_listed(&names, "D:/tools/mpv.exe"));
    assert!(!is_listed(&names, "C:\\Player\\other.exe") && !is_listed(&names, "") && !is_listed(&[], "player.exe"));
}

#[test]
fn a_maximized_window_behind_the_front_one_does_not_keep_things_quiet() {
    let listed = Look { listed: true, ..full(BROWSER) };
    let desktop = Look { class: "Progman".to_owned(), ..full(TOOL) };
    for front in [small(TOOL), titled(TOOL), desktop, own()] {
        for behind in [bare(BROWSER), listed.clone()] {
            assert!(!see(Report::Busy, &[front.clone(), behind.clone()]).somewhere, "{front:?} {behind:?}");
            assert!(see(Report::Presenting, &[front.clone(), behind.clone()]).somewhere);
            for real in [full(GAME), store(GAME), magnifier()] {
                if !front.own {
                    assert!(see(Report::Busy, &[front.clone(), behind.clone(), real.clone()]).somewhere, "{front:?} {real:?}");
                }
            }
        }
        assert!(see(Report::Busy, &[front.clone(), titled(BROWSER)]).somewhere, "nothing explains the report, {front:?}");
    }
    assert!(see(Report::Busy, &[bare(BROWSER), away(full(GAME))]).somewhere);
}

#[test]
fn a_small_window_kept_on_top_does_not_hide_the_full_screen_one() {
    let floating = Look { topmost: true, ..small(TOOL) };
    assert_eq!(see(Report::Busy, &[own(), floating.clone(), full(GAME)]), HIDES);
    assert_eq!(see(Report::Busy, &[own(), Look { topmost: true, ..full(GAME) }, small(BROWSER)]), HIDES);
    assert_eq!(see(Report::Busy, &[own(), small(TOOL), full(GAME)]), ONLY_QUIET);
    assert_eq!(see(Report::Busy, &[floating.clone(), full(GAME)]), ONLY_QUIET);
    assert_eq!(see(Report::Busy, &[own(), floating, small(BROWSER), away(full(GAME))]), ONLY_QUIET);
}

#[test]
fn a_video_on_the_islands_screen_counts_while_the_front_window_is_maximized_elsewhere() {
    for front in [away(titled(BROWSER)), away(bare(BROWSER))] {
        assert_eq!(see(Report::Busy, &[front.clone(), full(GAME)]), HIDES);
        assert!(!see(Report::Busy, &[front, small(GAME)]).here);
    }
}
