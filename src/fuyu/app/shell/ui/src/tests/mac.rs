use std::{cell::RefCell, rc::Rc};

use app_kit::{Lang, Look, Spec, Theme};
use app_shell_core::{
    motion::preset::MotionSettings,
    open::{
        collapse::Trigger,
        dim::{Fading, SeeThrough},
        haptic::Strength,
        session::OpenedBy,
    },
    place::{NOTCH_DROP_HEIGHT, Notch},
    settings::IslandSettings,
};
use app_shell_native::{
    Fullscreen,
    space::{SpaceDirection, SpaceSwitch},
};
use gpui::{Role, TestAppContext, point, px};

use super::{AWAY, BAR, Bench, bench, bench_with};
use crate::{
    Face,
    island::mac::{sweep_colors, sweep_runs},
};

const NOTCH: Notch = Notch::real(200.0, 32.0);

fn record_taps(bench: &mut Bench<'_>) -> Rc<RefCell<Vec<Strength>>> {
    let taps = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&taps);
    bench.ask(|island, _, _| {
        island.on_hover_haptic(Rc::new(move |strength| sink.borrow_mut().push(strength)));
    });
    taps
}

fn drawn_height(bench: &mut Bench<'_>) -> f64 {
    let (_, top, _, bottom) = bench.sides("浮屿").expect("the island is drawn");
    bottom - top
}

fn has_sweep(bench: &mut Bench<'_>) -> bool {
    bench.ask(|island, _, _| island.has_mac_sweep())
}

#[gpui::test]
fn entering_the_collapsed_island_taps_once_with_cooldown_and_stays_quiet_when_open_or_tucked(
    cx: &mut TestAppContext,
) {
    let settings = IslandSettings {
        trigger: Trigger::Click,
        ..IslandSettings::default()
    };
    let mut bench = bench_with(cx, settings);
    let taps = record_taps(&mut bench);

    bench.move_to(BAR);
    bench.move_to(AWAY);
    assert!(taps.borrow().is_empty());

    bench.ask(|island, _, _| island.set_hover_haptic(Some(Strength::Medium)));
    bench.move_to(BAR);
    bench.move_to(point(px(510.0), px(12.0)));
    assert_eq!(*taps.borrow(), [Strength::Medium]);

    bench.move_to(AWAY);
    bench.wait(200);
    bench.move_to(BAR);
    assert_eq!(*taps.borrow(), [Strength::Medium]);

    bench.move_to(AWAY);
    bench.wait(450);
    bench.move_to(BAR);
    assert_eq!(*taps.borrow(), [Strength::Medium, Strength::Medium]);

    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    bench.move_to(AWAY);
    bench.wait(1_000);
    bench.move_to(point(px(500.0), px(120.0)));
    assert_eq!(*taps.borrow(), [Strength::Medium, Strength::Medium]);

    bench.ask(|island, window, cx| island.fold(window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    assert_eq!(*taps.borrow(), [Strength::Medium, Strength::Medium]);

    bench.move_to(AWAY);
    bench.ask(|island, window, cx| island.tuck_away(window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Strip);
    bench.move_to(point(px(500.0), px(1.0)));
    assert_eq!(*taps.borrow(), [Strength::Medium, Strength::Medium]);

    bench.ask(|island, window, cx| {
        island.bring_out(window, cx);
        island.show(false, window, cx);
    });
    bench.wait(1_000);
    bench.ask(|island, window, cx| island.show(true, window, cx));
    bench.move_to(BAR);
    assert_eq!(
        *taps.borrow(),
        [Strength::Medium, Strength::Medium, Strength::Medium]
    );
}

#[gpui::test]
fn hover_expand_still_taps_on_the_way_into_the_collapsed_bar(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, IslandSettings::default());
    let taps = record_taps(&mut bench);
    bench.ask(|island, _, _| island.set_hover_haptic(Some(Strength::Strong)));

    bench.move_to(BAR);
    bench.wait(100);
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(*taps.borrow(), [Strength::Strong]);

    bench.move_to(point(px(520.0), px(150.0)));
    bench.wait(700);
    assert_eq!(*taps.borrow(), [Strength::Strong]);
}

#[test]
fn notch_sweep_runs_left_to_right_mirrors_for_left_and_splits_when_direction_is_unknown() {
    let island = (360.0, 70.0);
    let right_early = sweep_runs(Some(SpaceDirection::Right), NOTCH, island, 0.2);
    let right_late = sweep_runs(Some(SpaceDirection::Right), NOTCH, island, 0.8);
    assert_eq!(right_early.len(), 1);
    assert_eq!(right_late.len(), 1);
    let early_x = right_early[0].first().expect("start").0;
    let late_x = right_late[0].last().expect("end").0;
    assert!(early_x < 180.0 && late_x > 180.0, "{early_x} -> {late_x}");

    let left_early = sweep_runs(Some(SpaceDirection::Left), NOTCH, island, 0.2);
    assert_eq!(left_early.len(), 1);
    for ((rx, ry), (lx, ly)) in right_early[0].iter().zip(left_early[0].iter()) {
        assert!((lx - (island.0 - rx)).abs() < 1e-6);
        assert!((ly - ry).abs() < 1e-6);
    }

    let both = sweep_runs(None, NOTCH, island, 0.5);
    assert_eq!(both.len(), 2);
    for ((ax, ay), (bx, by)) in both[0].iter().zip(both[1].iter()) {
        assert!((bx - (island.0 - ax)).abs() < 1e-6);
        assert!((by - ay).abs() < 1e-6);
    }
}

#[test]
fn notch_sweep_stays_outside_the_physical_notch_without_a_drop_row_and_rejects_bad_sizes() {
    let island = (360.0, NOTCH.height);
    let left_edge = (island.0 - NOTCH.width) / 2.0;
    let right_edge = left_edge + NOTCH.width;
    let corner_r = 8.0_f64;
    for dir in [Some(SpaceDirection::Right), Some(SpaceDirection::Left), None] {
        for step in 1..10 {
            let share = f64::from(step) / 10.0;
            for run in sweep_runs(dir, NOTCH, island, share) {
                for (x, y) in run {
                    assert!(x.is_finite() && y.is_finite());
                    let in_box = x > left_edge && x < right_edge && y < NOTCH.height;
                    if in_box {
                        let cx = if x < island.0 / 2.0 {
                            left_edge + corner_r
                        } else {
                            right_edge - corner_r
                        };
                        let cy = NOTCH.height - corner_r;
                        let dist = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                        assert!(
                            y > cy && dist > corner_r,
                            "point ({x}, {y}) cuts inside the physical camera notch"
                        );
                    }
                }
            }
        }
    }
    let mid_run = sweep_runs(Some(SpaceDirection::Right), NOTCH, island, 0.5);
    assert!(mid_run[0].iter().any(|&(_, y)| y > NOTCH.height));
    assert!(sweep_runs(Some(SpaceDirection::Right), Notch::real(f64::NAN, 32.0), island, 0.5).is_empty());
    assert!(sweep_runs(Some(SpaceDirection::Right), Notch::real(200.0, f64::INFINITY), island, 0.5).is_empty());
    assert!(sweep_runs(Some(SpaceDirection::Right), NOTCH, (f64::INFINITY, 32.0), 0.5).is_empty());
    assert!(sweep_runs(Some(SpaceDirection::Right), Notch::real(0.0, 32.0), island, 0.5).is_empty());
}

#[gpui::test]
fn desktop_switch_sweeps_and_drops_desktop_number_under_a_real_notch_in_both_languages(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx);
    bench.ask(|island, _, cx| island.set_notch(Some(NOTCH), cx));
    bench.wait(1_000);
    assert_eq!(drawn_height(&mut bench), NOTCH.height);

    bench.ask(|island, _, cx| {
        island.space_switched(
            SpaceSwitch {
                direction: Some(SpaceDirection::Right),
                desktop: Some(2),
                desktops: 3,
            },
            cx,
        );
    });
    assert!(has_sweep(&mut bench));
    for _ in 0..3 {
        bench.wait(230);
    }
    assert!(bench.shows("桌面 2"));
    assert!(
        bench
            .nodes()
            .iter()
            .any(|node| node.role() == Role::Status && node.label() == Some("桌面 2"))
    );
    assert_eq!(drawn_height(&mut bench), NOTCH.height + NOTCH_DROP_HEIGHT);
    let (_, top, _, bottom) = bench.sides("桌面 2").expect("desktop notice drawn");
    assert!(top >= NOTCH.height && bottom <= NOTCH.height + NOTCH_DROP_HEIGHT);
    assert!(bench.host.line_seen.borrow().is_empty());

    bench.wait(250);
    assert!(!has_sweep(&mut bench));
    assert!(bench.shows("桌面 2"));

    bench.wait(700);
    bench.wait(800);
    assert!(!bench.shows("桌面 2"));
    assert_eq!(drawn_height(&mut bench), NOTCH.height);

    bench.cx.update(|_, cx| {
        Theme::new(&Spec {
            lang: Lang::En,
            ..Spec::default()
        })
        .install(cx);
    });
    bench.ask(|island, _, cx| {
        island.space_switched(
            SpaceSwitch {
                direction: Some(SpaceDirection::Left),
                desktop: Some(3),
                desktops: 4,
            },
            cx,
        );
    });
    bench.wait(300);
    assert!(bench.shows("Desktop 3"));
}

#[gpui::test]
fn reduce_motion_shows_desktop_number_at_once_without_sweeping(cx: &mut TestAppContext) {
    let settings = IslandSettings {
        motion: MotionSettings {
            reduced: true,
            ..MotionSettings::default()
        },
        ..IslandSettings::default()
    };
    let mut first = bench_with(cx, settings);
    first.ask(|island, _, cx| island.set_notch(Some(NOTCH), cx));
    first.redraw();

    first.ask(|island, _, cx| {
        island.space_switched(
            SpaceSwitch {
                direction: Some(SpaceDirection::Right),
                desktop: Some(2),
                desktops: 3,
            },
            cx,
        );
    });
    first.redraw();
    assert!(!has_sweep(&mut first));
    assert!(first.shows("桌面 2"));
    assert_eq!(drawn_height(&mut first), NOTCH.height + NOTCH_DROP_HEIGHT);
    drop(first);

    let mut system_reduced = bench(cx);
    system_reduced.cx.update(|_, cx| cx.set_reduce_motion(true));
    system_reduced.ask(|island, _, cx| island.set_notch(Some(NOTCH), cx));
    system_reduced.redraw();
    system_reduced.ask(|island, _, cx| {
        island.space_switched(
            SpaceSwitch {
                direction: Some(SpaceDirection::Left),
                desktop: Some(1),
                desktops: 2,
            },
            cx,
        );
    });
    system_reduced.redraw();
    assert!(!has_sweep(&mut system_reduced));
    assert!(system_reduced.shows("桌面 1"));
    assert!(!system_reduced.ask(|island, _, cx| island.mac_is_moving(cx)));
    system_reduced.wait(1_700);
    assert!(!system_reduced.shows("桌面 1"));
}

#[gpui::test]
fn exiting_fullscreen_tuck_still_sweeps_and_drops_desktop_number(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, _, cx| island.set_notch(Some(NOTCH), cx));
    bench.wait(1_000);

    bench.ask(|island, window, cx| {
        island.fullscreen = Fullscreen {
            somewhere: true,
            here: true,
        };
        island.look_around(None, window, cx);
    });
    bench.wait(500);
    assert_eq!(bench.face(), Face::Strip);

    bench.ask(|island, window, cx| {
        island.fullscreen = Fullscreen::default();
        island.look_around(None, window, cx);
        island.space_switched(
            SpaceSwitch {
                direction: None,
                desktop: Some(2),
                desktops: 2,
            },
            cx,
        );
    });
    assert!(has_sweep(&mut bench));
    bench.wait(400);
    assert!(bench.shows("桌面 2"));
    assert_eq!(drawn_height(&mut bench), NOTCH.height + NOTCH_DROP_HEIGHT);
}

#[gpui::test]
fn desktop_notice_fades_out_and_clears_on_fullscreen_switch_or_hide(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, _, cx| island.set_notch(Some(NOTCH), cx));
    bench.wait(1_000);

    bench.ask(|island, _, cx| {
        island.space_switched(
            SpaceSwitch {
                direction: Some(SpaceDirection::Right),
                desktop: Some(2),
                desktops: 3,
            },
            cx,
        );
    });
    bench.wait(900);
    assert!(!has_sweep(&mut bench));
    assert!(!bench.ask(|island, _, cx| island.mac_is_moving(cx)));
    assert_eq!(bench.ask(|island, _, _| island.mac_notice_opacity()), 1.0);

    bench.wait(640);
    assert!(bench.ask(|island, _, cx| island.mac_is_moving(cx)));
    let fading = bench.ask(|island, _, _| island.mac_notice_opacity());
    assert!(fading > 0.0 && fading < 1.0, "expected fade-out opacity, got {fading}");

    bench.wait(100);
    assert!(!bench.shows("桌面 2"));

    bench.ask(|island, _, cx| {
        island.space_switched(
            SpaceSwitch {
                direction: Some(SpaceDirection::Right),
                desktop: Some(2),
                desktops: 3,
            },
            cx,
        );
    });
    bench.wait(200);
    assert!(bench.shows("桌面 2"));
    bench.ask(|island, _, cx| {
        island.space_switched(
            SpaceSwitch {
                direction: Some(SpaceDirection::Right),
                desktop: None,
                desktops: 3,
            },
            cx,
        );
    });
    bench.redraw();
    assert!(has_sweep(&mut bench));
    assert!(!bench.shows("桌面 2"));

    bench.ask(|island, _, cx| {
        island.space_switched(
            SpaceSwitch {
                direction: Some(SpaceDirection::Left),
                desktop: Some(2),
                desktops: 3,
            },
            cx,
        );
    });
    bench.wait(200);
    assert!(bench.shows("桌面 2"));
    bench.ask(|island, window, cx| {
        island.show(false, window, cx);
        island.show(true, window, cx);
    });
    bench.redraw();
    assert!(!has_sweep(&mut bench));
    assert!(!bench.shows("桌面 2"));
}

#[gpui::test]
fn desktop_switch_respects_fullscreen_single_desktop_switches_and_inactive_states(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx);
    bench.ask(|island, _, cx| island.set_notch(Some(NOTCH), cx));
    bench.wait(1_000);

    bench.ask(|island, _, cx| {
        island.space_switched(
            SpaceSwitch {
                direction: Some(SpaceDirection::Right),
                desktop: Some(1),
                desktops: 1,
            },
            cx,
        );
    });
    bench.redraw();
    assert!(has_sweep(&mut bench));
    assert!(!bench.shows("桌面 1"));
    assert_eq!(drawn_height(&mut bench), NOTCH.height);
    bench.wait(1_000);

    bench.ask(|island, _, cx| {
        island.space_switched(
            SpaceSwitch {
                direction: Some(SpaceDirection::Right),
                desktop: None,
                desktops: 3,
            },
            cx,
        );
    });
    bench.redraw();
    assert!(has_sweep(&mut bench));
    assert_eq!(drawn_height(&mut bench), NOTCH.height);
    bench.wait(1_000);

    bench.ask(|island, _, cx| {
        island.set_space_switch(false, true, cx);
        island.space_switched(
            SpaceSwitch {
                direction: Some(SpaceDirection::Right),
                desktop: Some(2),
                desktops: 2,
            },
            cx,
        );
    });
    bench.wait(300);
    assert!(!has_sweep(&mut bench));
    assert!(bench.shows("桌面 2"));
    bench.wait(1_600);

    bench.ask(|island, _, cx| {
        island.set_space_switch(true, false, cx);
        island.space_switched(
            SpaceSwitch {
                direction: Some(SpaceDirection::Left),
                desktop: Some(1),
                desktops: 2,
            },
            cx,
        );
    });
    bench.redraw();
    assert!(has_sweep(&mut bench));
    assert!(!bench.shows("桌面 1"));

    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.redraw();
    assert!(!has_sweep(&mut bench));

    bench.ask(|island, window, cx| {
        island.fold(window, cx);
        island.set_space_switch(true, true, cx);
        island.set_notch(Some(Notch::simulated(1.0)), cx);
    });
    bench.wait(1_000);
    bench.ask(|island, _, cx| {
        island.space_switched(
            SpaceSwitch {
                direction: Some(SpaceDirection::Right),
                desktop: Some(2),
                desktops: 2,
            },
            cx,
        );
    });
    bench.redraw();
    assert!(!has_sweep(&mut bench));
    assert!(!bench.shows("桌面 2"));

    bench.ask(|island, window, cx| {
        island.set_notch(Some(NOTCH), cx);
        island.tuck_away(window, cx);
    });
    bench.wait(1_000);
    bench.ask(|island, _, cx| {
        island.space_switched(
            SpaceSwitch {
                direction: Some(SpaceDirection::Right),
                desktop: Some(2),
                desktops: 2,
            },
            cx,
        );
    });
    bench.redraw();
    assert!(!has_sweep(&mut bench));
    assert!(!bench.shows("桌面 2"));

    bench.ask(|island, window, cx| {
        island.bring_out(window, cx);
        island.set_quiet(true, window, cx);
    });
    bench.wait(1_000);
    bench.ask(|island, _, cx| {
        island.space_switched(
            SpaceSwitch {
                direction: Some(SpaceDirection::Right),
                desktop: Some(2),
                desktops: 2,
            },
            cx,
        );
    });
    bench.redraw();
    assert!(!has_sweep(&mut bench));
    assert!(!bench.shows("桌面 2"));
}

#[gpui::test]
fn a_faded_island_wakes_for_the_desktop_number_and_not_for_the_sweep_alone(
    cx: &mut TestAppContext,
) {
    let look = SeeThrough {
        material: app_shell_core::settings::Material::Solid,
        fade: None,
        ground: 1.0,
        closed: None,
        peek: None,
        island: 0.9,
        idle: Some(Fading {
            after_ms: 30_000.0,
            down_to: 0.35,
        }),
    };
    let switched = SpaceSwitch {
        direction: Some(SpaceDirection::Right),
        desktop: Some(2),
        desktops: 3,
    };
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.set_notch(Some(NOTCH), cx);
        island.set_see_through(look, window, cx);
    });
    bench.wait(1_000);
    bench.wait(31_000);
    bench.wait(1_000);
    let opacity = |bench: &mut Bench<'_>| bench.ask(|island, _, _| island.opacity());
    assert_eq!(opacity(&mut bench), 0.35);

    bench.ask(|island, _, cx| island.space_switched(switched, cx));
    bench.wait(400);
    bench.wait(400);
    assert!(bench.shows("桌面 2"));
    assert_eq!(opacity(&mut bench), 0.9);

    bench.wait(1_000);
    bench.wait(1_000);
    assert!(!bench.shows("桌面 2"));
    assert_eq!(opacity(&mut bench), 0.9);
    bench.wait(31_000);
    bench.wait(1_000);
    assert_eq!(opacity(&mut bench), 0.35);

    bench.ask(|island, _, cx| {
        island.set_space_switch(true, false, cx);
        island.space_switched(switched, cx);
    });
    bench.wait(400);
    assert!(has_sweep(&mut bench));
    assert_eq!(opacity(&mut bench), 0.35);
}

#[gpui::test]
fn switching_again_changes_the_number_without_blinking(cx: &mut TestAppContext) {
    let to = |desktop| SpaceSwitch {
        direction: Some(SpaceDirection::Right),
        desktop: Some(desktop),
        desktops: 4,
    };
    let mut bench = bench(cx);
    bench.ask(|island, _, cx| island.set_notch(Some(NOTCH), cx));
    bench.wait(1_000);
    bench.ask(|island, _, cx| island.space_switched(to(2), cx));
    bench.wait(500);
    let opacity = |bench: &mut Bench<'_>| bench.ask(|island, _, _| island.mac_notice_opacity());
    assert_eq!(opacity(&mut bench), 1.0);

    bench.ask(|island, _, cx| island.space_switched(to(3), cx));
    bench.redraw();
    assert!(bench.shows("桌面 3"));
    assert_eq!(opacity(&mut bench), 1.0);

    bench.wait(1_000);
    assert!(bench.shows("桌面 3"));
    bench.wait(700);
    assert!(!bench.shows("桌面 3"));
}

#[test]
fn the_sweep_is_white_on_a_dark_island_and_can_be_seen_on_a_light_one() {
    let themed = |look| {
        Theme::new(&Spec {
            look,
            accent: Some(0xff_8800),
            ..Spec::default()
        })
    };
    let dark = themed(Look::Dark);
    assert_eq!(sweep_colors(&dark), (dark.colors.knob, dark.colors.knob));
    let light = themed(Look::Light);
    assert_eq!(
        sweep_colors(&light),
        (light.colors.accent, light.colors.accent)
    );
}
