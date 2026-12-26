use std::time::Duration;

use super::super::*;

const LAPTOP: Screen = Screen::new(
    1,
    Rect::new(0, 0, 1920, 1080),
    Rect::new(0, 0, 1920, 1040),
    1.0,
);
const BESIDE: Screen = Screen::new(
    2,
    Rect::new(1920, 0, 2560, 1440),
    Rect::new(1920, 0, 2560, 1400),
    1.0,
);
const LARGE_TEXT: Screen = Screen::new(
    3,
    Rect::new(0, 0, 2880, 1800),
    Rect::new(0, 0, 2880, 1728),
    1.5,
);

fn plain() -> Stage {
    Stage {
        collapsed_scale: 1.0,
        expanded_scale: 1.0,
        ..Stage::default()
    }
}

fn drop_at(stage: &Stage, screens: &[Screen], window: Rect) -> Stage {
    let start = place(stage, screens, 0).expect("a screen to start on");
    let dragged = begin_drag(&start.stage, start.window).expect("an island that can be dragged");
    drop_island(
        &drag_moved(&dragged, (window.left, window.top)),
        screens,
        0,
        window,
        screens[0].scale,
    )
}

#[test]
fn without_a_screen_there_is_no_placement() {
    assert_eq!(place(&plain(), &[], 0), None);
    assert_eq!(
        place(
            &Stage {
                dragging: true,
                ..plain()
            },
            &[],
            0
        ),
        None
    );
}

#[test]
fn a_new_island_hangs_from_the_middle_of_the_home_screen() {
    let placed = place(&plain(), &[LAPTOP, BESIDE], 0).expect("placed");
    assert_eq!(
        (placed.screen, placed.window),
        (0, Rect::new(550, 0, 820, 460))
    );
    assert_eq!(placed.island, Area::new(240.0, 0.0, 340.0, 38.0));
    assert_eq!(
        placed.island_on_screen(),
        Area::new(790.0, 0.0, 340.0, 38.0)
    );
    assert_eq!(
        (placed.stage.attached_edge, placed.moves, placed.save),
        (Some(Edge::Top), true, None)
    );
    assert_eq!(
        place(&plain(), &[LAPTOP, BESIDE], 1).map(|placed| placed.window.left),
        Some(1920 + (2560 - 820) / 2)
    );

    let scaled = place(&plain(), &[LARGE_TEXT], 0).expect("placed");
    assert_eq!(scaled.window, Rect::new(825, 0, 1230, 690));
    assert_eq!(scaled.island, Area::new(360.0, 0.0, 510.0, 57.0));
    assert_eq!(scaled.size, (820.0, 460.0));
}

#[test]
fn the_followed_screen_is_home_unless_the_island_was_put_somewhere() {
    let screens = [LAPTOP, BESIDE];
    let following = Stage {
        monitor_follow: MonitorFollow::Cursor,
        followed_monitor: Some((2000, 500)),
        ..plain()
    };
    assert_eq!(
        place(&following, &screens, 0).map(|placed| placed.screen),
        Some(1)
    );
    let primary = Stage {
        monitor_follow: MonitorFollow::Primary,
        ..following
    };
    assert_eq!(
        place(&primary, &screens, 0).map(|placed| placed.screen),
        Some(0)
    );
    let put = Stage {
        position: Some(Position::at(300, 400)),
        ..following
    };
    assert_eq!(
        place(&put, &screens, 0).map(|placed| placed.screen),
        Some(0)
    );
    assert_eq!(
        place(&following, &[LAPTOP], 0).map(|placed| placed.screen),
        Some(0)
    );
}

#[test]
fn a_real_notch_is_fitted_and_a_plain_screen_gets_a_simulated_one() {
    let notched = Screen {
        notch: Some(Notch::real(200.0, 32.0)),
        ..LAPTOP
    };
    let fitted = Stage {
        fit_notch: true,
        under_menu_bar: false,
        collapsed_width: 220.0,
        ..plain()
    };
    let real = place(&fitted, &[notched], 0).expect("placed");
    assert_eq!(real.stage.notch, notched.notch);
    assert_eq!((real.island.width, real.island.height), (312.0, 32.0));
    let simulated = place(&fitted, &[LAPTOP], 0).expect("placed");
    assert!(simulated.stage.notch.is_some_and(|notch| notch.simulated));

    let auto = Stage {
        auto_form: true,
        margin_y: 12.0,
        ..plain()
    };
    let on_notch = place(&auto, &[notched], 0).expect("placed");
    assert_eq!(
        (on_notch.auto_form, on_notch.window.top),
        (Some(AutoForm::Notch), 0)
    );
    assert_eq!(
        (on_notch.stage.margin_y, on_notch.stage.fit_notch),
        (12.0, false)
    );
    let elsewhere = place(&auto, &[LAPTOP], 0).expect("placed");
    assert_eq!(
        (elsewhere.auto_form, elsewhere.window.top),
        (Some(AutoForm::Top), 12)
    );
}

#[test]
fn a_wider_stage_keeps_the_island_where_it_was_put() {
    let put = Stage {
        position: Some(Position::at(300, 400)),
        attached_edge: None,
        ..plain()
    };
    let before = place(&put, &[LAPTOP], 0).expect("placed");
    let wide = Stage {
        expanded_width: 1100.0,
        ..before.stage
    };
    let after = place(&wide, &[LAPTOP], 0).expect("placed");
    assert!(after.window.width > before.window.width);
    let center = |placed: &Placement| placed.island_on_screen().center().0;
    assert!((center(&after) - center(&before)).abs() <= 1.0);
    let position = after.stage.position.expect("still placed");
    assert_eq!(
        position_to_save(position, after.stage.window_width(), 1.0).x,
        300
    );
    assert_eq!(
        place(&after.stage, &[LAPTOP], 0).map(|again| again.window),
        Some(after.window)
    );
}

#[test]
fn a_place_on_a_screen_that_is_away_is_kept_until_it_returns() {
    let docked = drop_at(&plain(), &[LAPTOP, BESIDE], Rect::new(3000, 1355, 820, 460));
    let there = place(&docked, &[LAPTOP, BESIDE], 0).expect("placed");
    assert_eq!(
        (there.screen, there.stage.attached_edge),
        (1, Some(Edge::Bottom))
    );
    let away = place(&there.stage, &[LAPTOP], 0).expect("placed");
    assert_eq!(
        (away.screen, away.stage.attached_edge),
        (0, Some(Edge::Top))
    );
    assert_eq!(away.stage.position, there.stage.position);
    let back = place(&away.stage, &[LAPTOP, BESIDE], 0).expect("placed");
    assert_eq!((back.window, back.screen), (there.window, 1));
}

#[test]
fn a_dragged_island_is_resized_but_not_moved() {
    let start = place(&plain(), &[LAPTOP], 0).expect("placed");
    let dragged = begin_drag(&start.stage, start.window).expect("can be dragged");
    assert_eq!(begin_drag(&dragged, start.window), None);
    let moved = drag_moved(&dragged, (320, 210));
    let held = place(&moved, &[LAPTOP], 0).expect("placed");
    assert!(!held.moves);
    assert_eq!((held.window.left, held.window.top), (320, 210));
    assert_eq!(held.stage.position, moved.position);
}

#[test]
fn a_drop_snaps_to_the_nearest_outer_edge() {
    let left = drop_at(&plain(), &[LAPTOP], Rect::new(-230, 300, 820, 460));
    assert_eq!(
        (left.attached_edge, left.dragging, left.drag_shift),
        (Some(Edge::Left), false, (0, 0))
    );
    assert_eq!(
        left.position.and_then(Position::side).map(|(edge, _)| edge),
        Some(Edge::Left)
    );
    let bottom = drop_at(&plain(), &[LAPTOP], Rect::new(200, 995, 820, 460));
    assert_eq!(
        bottom
            .position
            .map(|position| (position.x, position.y, position.edge)),
        Some((200, 580, Some(Edge::Bottom)))
    );
    let top = drop_at(&plain(), &[LAPTOP], Rect::new(200, 14, 820, 460));
    assert_eq!(
        (top.attached_edge, top.position.map(|position| position.y)),
        (Some(Edge::Top), Some(0))
    );
    let free = drop_at(&plain(), &[LAPTOP], Rect::new(200, 300, 820, 460));
    assert_eq!(
        (
            free.attached_edge,
            free.position.map(|position| (position.x, position.y))
        ),
        (None, Some((200, 300)))
    );
    let shared = drop_at(&plain(), &[LAPTOP, BESIDE], Rect::new(1330, 300, 820, 460));
    assert_eq!(shared.attached_edge, None);
}

#[test]
fn a_drop_near_the_top_centre_goes_home_only_where_that_is_wanted() {
    let near = Rect::new(550 + 30, 5, 820, 460);
    let stays = drop_at(&plain(), &[LAPTOP], near);
    assert_eq!(
        stays.position.map(|position| (position.x, position.y)),
        Some((580, 0))
    );
    let home = drop_at(
        &Stage {
            snaps_home: true,
            ..plain()
        },
        &[LAPTOP],
        near,
    );
    assert_eq!(
        (home.position, home.attached_edge, home.dragging),
        (None, Some(Edge::Top), false)
    );
    let far = drop_at(
        &Stage {
            snaps_home: true,
            ..plain()
        },
        &[LAPTOP],
        Rect::new(550 + 41, 5, 820, 460),
    );
    assert_eq!(far.position.map(|position| position.x), Some(591));
}

#[test]
fn an_island_leaving_an_edge_stays_under_the_pointer() {
    for edge in [Edge::Left, Edge::Bottom] {
        let target = if edge == Edge::Left {
            DockTarget::Left
        } else {
            DockTarget::Bottom
        };
        let position = dock_position(&plain(), &[LAPTOP], 0, target).expect("an outer edge");
        let docked = place(&plain().docked_at(position), &[LAPTOP], 0).expect("placed");
        assert_eq!(docked.stage.attached_edge, Some(edge));
        let window = Rect {
            left: 700,
            top: 100,
            ..docked.window
        };
        let before = island_area(
            window.into(),
            &Stage {
                align: StageAlign::default(),
                ..docked.stage
            },
        );
        let dropped = drop_at(&docked.stage, &[LAPTOP], window);
        let after = place(&dropped, &[LAPTOP], 0)
            .expect("placed")
            .island_on_screen();
        assert_eq!(dropped.attached_edge, None);
        assert_eq!(
            (after.center().0, after.top),
            (before.center().0, before.top)
        );
    }
}

#[test]
fn an_island_on_the_taskbar_sits_in_its_slot_and_opens_above_it() {
    let slot = Rect::new(1400, 1040, 340, 40);
    let dock = Dock {
        status: DockStatus::Shown,
        slot: Some(slot),
        edge: Some(Edge::Bottom),
        bar: Some(Rect::new(0, 1040, 1920, 40)),
    };
    let position = dock_position(&plain(), &[LAPTOP], 0, DockTarget::Taskbar).expect("a taskbar");
    let mut stage = plain().docked_at(position);
    stage.taskbar.dock = Some(dock);
    let placed = place(&stage, &[LAPTOP], 0).expect("placed");
    assert!(placed.on_taskbar);
    assert_eq!(
        placed.island_on_screen(),
        Area::new(1400.0, 1041.0, 340.0, 38.0)
    );
    let open = place(
        &Stage {
            mode: Mode::Expanded,
            ..placed.stage
        },
        &[LAPTOP],
        0,
    )
    .expect("placed");
    assert_eq!(open.window, placed.window);
    assert_eq!(open.island_on_screen().bottom(), 1032.0);

    stage.taskbar.dock = Some(Dock {
        status: DockStatus::BarHidden,
        ..dock
    });
    let fallback = place(&stage, &[LAPTOP], 0).expect("placed");
    assert!(!fallback.on_taskbar && fallback.stage.taskbar.panel.is_none());
    assert_eq!(fallback.island_on_screen().bottom(), 1040.0);
    stage.taskbar.supported = false;
    assert_eq!(
        dock_position(&stage, &[LAPTOP], 0, DockTarget::Taskbar),
        None
    );
}

#[test]
fn the_follower_moves_a_closed_island_after_two_looks() {
    let screens = [LAPTOP, BESIDE];
    let now = std::time::Instant::now();
    let mut follower = MonitorFollower::default();
    let mut look = |stage: &Stage| follower.poll(stage, &screens, Some((2000, 500)), Some(0), now);
    assert_eq!(look(&plain()), None);
    assert_eq!(
        look(&Stage {
            mode: Mode::Expanded,
            ..plain()
        }),
        None
    );
    let point = look(&plain()).expect("settled on the other screen");
    assert_eq!(point, (1920 + 1280, 720));

    let docked = dock_position(&plain(), &screens, 0, DockTarget::Bottom).expect("a bottom edge");
    let placed = place(&plain().docked_at(docked), &screens, 0).expect("placed");
    let moved = follow_to(&placed.stage, &screens, point);
    assert_eq!(
        place(&moved, &screens, 0).map(|placed| placed.screen),
        Some(1)
    );
    let home = follow_to(
        &Stage {
            monitor_follow: MonitorFollow::Cursor,
            ..plain()
        },
        &screens,
        point,
    );
    assert_eq!(
        (
            home.position,
            place(&home, &screens, 0).map(|placed| placed.screen)
        ),
        (None, Some(1))
    );
}

#[test]
fn a_shrinking_stage_waits_for_the_closing_animation() {
    let delay = Duration::from_millis(600);
    let step = |target, below| resize_step((900.0, 500.0), target, below, delay);
    assert_eq!(
        step((820.0, 600.0), false),
        ResizeStep {
            now: (900.0, 600.0),
            later: Some(delay)
        }
    );
    assert_eq!(
        step((900.0, 600.0), false),
        ResizeStep {
            now: (900.0, 600.0),
            later: None
        }
    );
    assert_eq!(
        step((820.0, 460.0), true),
        ResizeStep {
            now: (820.0, 460.0),
            later: None
        }
    );
}

#[test]
fn only_tucking_and_coming_out_slide() {
    let shown = plain();
    let tucked = Stage {
        tucked: true,
        ..shown
    };
    assert!(should_slide(&shown, &tucked) && should_slide(&tucked, &shown));
    assert!(should_slide(
        &shown,
        &Stage {
            out_at_top: true,
            ..shown
        }
    ));
    assert!(should_slide(
        &tucked,
        &Stage {
            tuck_style: TuckStyle::Line,
            ..tucked
        }
    ));
    assert!(!should_slide(
        &shown,
        &Stage {
            tuck_style: TuckStyle::Line,
            ..shown
        }
    ));
    assert!(!should_slide(
        &shown,
        &Stage {
            mode: Mode::Expanded,
            margin_y: 8.0,
            ..shown
        }
    ));
}

#[test]
fn a_bar_that_appears_over_the_top_cannot_push_the_island_down() {
    let topped = Screen {
        work: Rect::new(0, 48, 1920, 1032),
        ..LAPTOP
    };
    let flush = Stage {
        under_menu_bar: false,
        ..plain()
    };
    assert!(blocks_push(&flush, &topped, 0, Some((550, 0)), (550, 48)));
    let below = Stage {
        attached_edge: Some(Edge::Bottom),
        ..flush
    };
    assert!(!blocks_push(&below, &topped, 0, Some((550, 0)), (550, 48)));
    assert!(!blocks_push(
        &plain(),
        &topped,
        0,
        Some((550, 0)),
        (550, 48)
    ));
}
