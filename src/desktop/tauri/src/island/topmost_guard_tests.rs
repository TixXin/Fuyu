use fuyu_kernel::home_dir::zorder_log;

use super::{
    is_shell_class, is_top_bar_rect, is_topmost_lost, overlaps, should_ignore_popup, Bounds, CoverInfo, GuardAction,
    GuardCheckInput, GuardLog, GuardState, GuardStep, Streak, MAX_RESTORE_ATTEMPTS, MAX_STREAK, RESTORE_WINDOW_MS,
    RESTORE_WINDOW_SECS,
};

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Bounds {
    Bounds { left, top, right, bottom }
}

fn active_input(island_is_topmost: bool) -> GuardCheckInput {
    GuardCheckInput {
        fullscreen_covers_island: false,
        allows_raise: true,
        island_visible: true,
        island_has_owner: false,
        island_is_topmost,
        island_ex_style: if island_is_topmost { 0x0008_0088 } else { 0x0008_0080 },
    }
}

fn sample_cover(handle: isize, class_name: &str, ex_style: u32) -> CoverInfo {
    CoverInfo {
        handle,
        class_name: class_name.to_string(),
        ex_style,
    }
}

#[test]
fn only_windows_that_share_some_area_with_the_island_count_as_covering_it() {
    let island = rect(100, 0, 400, 60);
    assert!(overlaps(&rect(0, 0, 200, 200), &island));
    assert!(overlaps(&rect(150, 10, 160, 20), &island));
    assert!(!overlaps(&rect(400, 0, 500, 60), &island));
    assert!(!overlaps(&rect(100, 60, 400, 120), &island));
}

#[test]
fn the_island_stops_rising_over_a_window_that_keeps_coming_back_on_top() {
    let mut streak = Streak::default();
    for _ in 0..MAX_STREAK {
        assert!(streak.allow(7));
    }
    assert!(!streak.allow(7));
    assert!(streak.allow(8));
    streak.clear();
    assert!(streak.allow(7));
}

#[test]
fn system_shell_surfaces_are_never_pushed_under_the_island() {
    assert!(is_shell_class("Shell_TrayWnd"));
    assert!(is_shell_class("Windows.UI.Core.CoreWindow"));
    assert!(is_shell_class("#32768"));
    assert!(!is_shell_class("ImagePreviewWnd"));
}

#[test]
fn top_bar_geometry_matches_full_width_top_inset_bars_and_rejects_menus() {
    let monitor = rect(0, 0, 2880, 1800);
    let work = rect(0, 48, 2880, 1800);
    assert!(is_top_bar_rect(&rect(0, 0, 2880, 48), &monitor, &work));
    assert!(is_top_bar_rect(&rect(200, 0, 2680, 56), &monitor, &work));
    assert!(!is_top_bar_rect(&rect(0, 48, 420, 420), &monitor, &work));
    assert!(!is_top_bar_rect(&rect(0, 0, 420, 48), &monitor, &work));
    assert!(!is_top_bar_rect(&rect(0, 0, 2880, 1800), &monitor, &work));
    assert!(!is_top_bar_rect(&rect(0, 0, 2880, 48), &monitor, &monitor));

    let secondary = rect(-1920, -1080, 0, 0);
    let secondary_work = rect(-1920, -1044, 0, 0);
    assert!(is_top_bar_rect(&rect(-1920, -1080, 0, -1044), &secondary, &secondary_work));
}

#[test]
fn popup_filter_only_allows_opaque_top_bars_when_island_sits_over_top_bar() {
    let area = Some((rect(0, 0, 2880, 1800), rect(0, 48, 2880, 1800)));
    let bar = rect(0, 0, 2880, 48);
    let menu = rect(20, 48, 320, 400);

    assert!(!should_ignore_popup(false, false, false, &menu, area));
    assert!(!should_ignore_popup(true, false, true, &bar, area));
    assert!(should_ignore_popup(true, false, false, &bar, area));
    assert!(should_ignore_popup(true, true, true, &bar, area));
    assert!(should_ignore_popup(true, false, true, &menu, area));
    assert!(should_ignore_popup(true, false, true, &bar, None));
}

#[test]
fn detects_lost_topmost_when_any_window_above_is_not_topmost() {
    assert!(!is_topmost_lost(true, []));
    assert!(!is_topmost_lost(true, [true, true]));
    assert!(is_topmost_lost(false, []));
    assert!(is_topmost_lost(false, [true]));
    assert!(is_topmost_lost(true, [false]));
    assert!(is_topmost_lost(true, [true, false, true]));
}

#[test]
fn restores_topmost_when_island_loses_topmost_style_even_without_topmost_cover() {
    let mut state = GuardState::default();

    let first = state.evaluate(active_input(false), None, 0);
    assert_eq!(
        first,
        GuardStep {
            action: GuardAction::RestoreTopmost,
            log: Some(GuardLog::TopmostLost { ex_style: 0x0008_0080 }),
        }
    );

    assert_eq!(
        state.record_topmost_restore(true, 0x0008_0088),
        Some(GuardLog::TopmostRestore {
            ok: true,
            ex_style: 0x0008_0088,
        })
    );

    assert_eq!(
        state.evaluate(active_input(true), None, 800),
        GuardStep {
            action: GuardAction::None,
            log: None,
        }
    );

    let lost_within_window = state.evaluate(active_input(false), None, 1_600);
    assert_eq!(
        lost_within_window,
        GuardStep {
            action: GuardAction::RestoreTopmost,
            log: None,
        }
    );
    assert_eq!(state.record_topmost_restore(true, 0x0008_0088), None);

    let lost_after_window = state.evaluate(active_input(false), None, 1_600 + RESTORE_WINDOW_MS);
    assert_eq!(
        lost_after_window,
        GuardStep {
            action: GuardAction::RestoreTopmost,
            log: Some(GuardLog::TopmostLost { ex_style: 0x0008_0080 }),
        }
    );
    assert_eq!(
        state.record_topmost_restore(true, 0x0008_0088),
        Some(GuardLog::TopmostRestore {
            ok: true,
            ex_style: 0x0008_0088,
        })
    );
}

#[test]
fn caps_repeated_topmost_restores_within_sixty_seconds_without_spamming_logs() {
    let mut state = GuardState::default();

    let first = state.evaluate(active_input(false), None, 0);
    assert_eq!(
        first,
        GuardStep {
            action: GuardAction::RestoreTopmost,
            log: Some(GuardLog::TopmostLost { ex_style: 0x0008_0080 }),
        }
    );
    assert_eq!(
        state.record_topmost_restore(true, 0x0008_0088),
        Some(GuardLog::TopmostRestore {
            ok: true,
            ex_style: 0x0008_0088,
        })
    );

    for attempt in 1..MAX_RESTORE_ATTEMPTS {
        let now_ms = (attempt as u64) * 800;
        let step = state.evaluate(active_input(false), None, now_ms);
        assert_eq!(
            step,
            GuardStep {
                action: GuardAction::RestoreTopmost,
                log: None,
            }
        );
        assert_eq!(state.record_topmost_restore(true, 0x0008_0088), None);
    }

    let gave_up = state.evaluate(active_input(false), None, (MAX_RESTORE_ATTEMPTS as u64) * 800);
    assert_eq!(
        gave_up,
        GuardStep {
            action: GuardAction::None,
            log: Some(GuardLog::TopmostGaveUp {
                attempts: MAX_RESTORE_ATTEMPTS as u32,
                window_secs: RESTORE_WINDOW_SECS,
                ex_style: 0x0008_0080,
            }),
        }
    );
    let formatted = zorder_log::format_line("2026-12-20 10:00:00+08:00", "0.3.17", gave_up.log.unwrap().to_event());
    assert_eq!(
        formatted,
        "2026-12-20 10:00:00+08:00 v0.3.17 event=topmost-gave-up attempts=5 window_secs=60 ex_style=0x00080080\n"
    );

    assert_eq!(
        state.evaluate(active_input(false), None, 5_600),
        GuardStep {
            action: GuardAction::None,
            log: None,
        }
    );
    assert_eq!(
        state.evaluate(active_input(false), None, 120_000),
        GuardStep {
            action: GuardAction::None,
            log: None,
        }
    );

    for reset_input in [
        GuardCheckInput {
            allows_raise: false,
            ..active_input(false)
        },
        GuardCheckInput {
            island_visible: false,
            ..active_input(false)
        },
        GuardCheckInput {
            island_has_owner: true,
            ..active_input(false)
        },
    ] {
        let mut reset_state = GuardState::default();
        for index in 0..=MAX_RESTORE_ATTEMPTS {
            let _ = reset_state.evaluate(active_input(false), None, (index as u64) * 800);
        }
        assert_eq!(reset_state.evaluate(active_input(false), None, 10_000).action, GuardAction::None);

        assert_eq!(
            reset_state.evaluate(reset_input, None, 10_800),
            GuardStep {
                action: GuardAction::None,
                log: None,
            }
        );

        let resumed = reset_state.evaluate(active_input(false), None, 11_600);
        assert_eq!(
            resumed,
            GuardStep {
                action: GuardAction::RestoreTopmost,
                log: Some(GuardLog::TopmostLost { ex_style: 0x0008_0080 }),
            }
        );
    }
}

#[test]
fn deduplicates_repeated_topmost_restore_failures_until_recovery() {
    let mut state = GuardState::default();

    assert_eq!(
        state.evaluate(active_input(false), None, 0).log,
        Some(GuardLog::TopmostLost { ex_style: 0x0008_0080 })
    );
    assert_eq!(
        state.record_topmost_restore(false, 0x0008_0080),
        Some(GuardLog::TopmostRestore {
            ok: false,
            ex_style: 0x0008_0080,
        })
    );

    assert_eq!(
        state.evaluate(active_input(false), None, 800),
        GuardStep {
            action: GuardAction::RestoreTopmost,
            log: None,
        }
    );
    assert_eq!(state.record_topmost_restore(false, 0x0008_0080), None);

    assert_eq!(
        state.record_topmost_restore(true, 0x0008_0088),
        Some(GuardLog::TopmostRestore {
            ok: true,
            ex_style: 0x0008_0088,
        })
    );
}

#[test]
fn never_restores_or_raises_when_behind_fullscreen_hidden_or_taskbar_owned() {
    let blocked_cases = [
        GuardCheckInput {
            allows_raise: false,
            ..active_input(false)
        },
        GuardCheckInput {
            fullscreen_covers_island: true,
            ..active_input(false)
        },
        GuardCheckInput {
            island_visible: false,
            ..active_input(false)
        },
        GuardCheckInput {
            island_has_owner: true,
            ..active_input(false)
        },
    ];

    for case in blocked_cases {
        let mut state = GuardState::default();
        assert_eq!(
            state.evaluate(case, Some(sample_cover(9, "Notepad", 0x0000_0008)), 0),
            GuardStep {
                action: GuardAction::None,
                log: None,
            }
        );
    }

    let mut state = GuardState::default();
    assert!(state.evaluate(active_input(false), None, 0).log.is_some());
    assert_eq!(
        state.evaluate(
            GuardCheckInput {
                allows_raise: false,
                ..active_input(false)
            },
            None,
            800
        ),
        GuardStep {
            action: GuardAction::None,
            log: None,
        }
    );
    assert_eq!(
        state.evaluate(active_input(false), None, 1_600).log,
        Some(GuardLog::TopmostLost { ex_style: 0x0008_0080 })
    );
}

#[test]
fn logs_cover_raise_on_state_changes_and_logs_give_up_once_after_five_attempts() {
    let mut state = GuardState::default();
    let cover = sample_cover(42, "WeChatMainWndForPC", 0x0008_0008);

    for attempt in 1..=MAX_STREAK {
        let step = state.evaluate(active_input(true), Some(cover.clone()), u64::from(attempt) * 800);
        assert_eq!(
            step,
            GuardStep {
                action: GuardAction::RaiseOverCover { cover: cover.clone() },
                log: None,
            }
        );
        let ok = attempt != MAX_STREAK;
        let logged = state.record_cover_raise(cover.handle, cover.class_name.clone(), cover.ex_style, ok);
        if attempt == 1 {
            assert_eq!(
                logged,
                Some(GuardLog::CoverRaise {
                    ok: true,
                    class_name: "WeChatMainWndForPC".to_string(),
                    ex_style: 0x0008_0008,
                })
            );
        } else if attempt == MAX_STREAK {
            assert_eq!(
                logged,
                Some(GuardLog::CoverRaise {
                    ok: false,
                    class_name: "WeChatMainWndForPC".to_string(),
                    ex_style: 0x0008_0008,
                })
            );
        } else {
            assert_eq!(logged, None);
        }
    }

    let gave_up = state.evaluate(active_input(true), Some(cover.clone()), 4_800);
    assert_eq!(
        gave_up,
        GuardStep {
            action: GuardAction::None,
            log: Some(GuardLog::CoverGaveUp {
                attempts: MAX_STREAK,
                class_name: "WeChatMainWndForPC".to_string(),
                ex_style: 0x0008_0008,
            }),
        }
    );
    let formatted = zorder_log::format_line("2026-12-20 10:00:00+08:00", "0.3.17", gave_up.log.unwrap().to_event());
    assert_eq!(
        formatted,
        "2026-12-20 10:00:00+08:00 v0.3.17 event=cover-gave-up attempts=5 class=WeChatMainWndForPC ex_style=0x00080008\n"
    );

    assert_eq!(
        state.evaluate(active_input(true), Some(cover), 5_600),
        GuardStep {
            action: GuardAction::None,
            log: None,
        }
    );

    let other = sample_cover(99, "CabinetWClass", 0x0000_0008);
    assert_eq!(
        state.evaluate(active_input(true), Some(other.clone()), 6_400),
        GuardStep {
            action: GuardAction::RaiseOverCover { cover: other },
            log: None,
        }
    );
}
