use super::super::fit::{FitInput, fit_stage};
use super::super::*;

#[derive(Clone, Copy)]
struct Display {
    name: &'static str,
    screen: Screen,
}

struct Shown {
    window: Rect,
    stage: Stage,
    island: Area,
}

impl Shown {
    fn unclipped(&self) -> Area {
        unclipped_island_area(self.window.into(), &self.stage)
    }
}

impl Display {
    const fn new(name: &'static str, frame: Rect, work: Rect, scale: f64) -> Self {
        Self {
            name,
            screen: Screen::new(0, frame, work, scale),
        }
    }

    fn show_between(self, stage: &Stage, top_is_outer: bool, bottom_is_outer: bool) -> Shown {
        let input = FitInput {
            screen: self.screen,
            under_menu_bar: stage.under_menu_bar,
            notch: None,
            top_is_outer,
            bottom_is_outer,
            size: stage_size_for(stage),
            on_taskbar: None,
        };
        let fit = fit_stage(stage, &input);
        let stage = fit.applied_to(stage);
        Shown {
            window: fit.window,
            stage,
            island: island_area(fit.window.into(), &stage),
        }
    }

    fn show(self, stage: &Stage) -> Shown {
        self.show_between(stage, true, true)
    }

    fn centered_x(self) -> i32 {
        self.screen.frame.left + (self.screen.frame.width - STAGE_WIDTH as i32) / 2
    }
}

fn assert_inside_work(island: Area, work: Rect, context: &str) {
    let allowed = Area::from(work);
    let slack = 0.5;
    assert!(
        island.left >= allowed.left - slack
            && island.right() <= allowed.right() + slack
            && island.top >= allowed.top - slack
            && island.bottom() <= allowed.bottom() + slack,
        "{context}: {island:?} outside {work:?}",
    );
}

fn assert_near(before: Area, after: Area, context: &str) {
    assert!(
        (before.left - after.left).abs() <= 1.0
            && (before.top - after.top).abs() <= 1.0
            && (before.width - after.width).abs() <= 1.0
            && (before.height - after.height).abs() <= 1.0,
        "{context}: before={before:?} after={after:?}",
    );
}

fn standard_displays() -> Vec<Display> {
    let mut displays = Vec::new();
    for (name, width, height) in [
        ("1920x1080", 1920, 1080),
        ("2560x1440", 2560, 1440),
        ("3840x2160", 3840, 2160),
    ] {
        for scale in [1.0_f64, 1.25, 1.5, 1.75, 2.0] {
            let bar = (48.0 * scale).round() as i32;
            let frame = Rect::new(0, 0, width, height);
            displays.push(Display::new(
                name,
                frame,
                Rect {
                    height: height - bar,
                    ..frame
                },
                scale,
            ));
        }
    }
    displays.extend([
        Display::new(
            "left-negative-1080p-100%",
            Rect::new(-1920, 0, 1920, 1080),
            Rect::new(-1920, 0, 1920, 1032),
            1.0,
        ),
        Display::new(
            "upper-negative-1440p-125%-top-bar",
            Rect::new(-320, -1440, 2560, 1440),
            Rect::new(-320, -1380, 2560, 1380),
            1.25,
        ),
        Display::new(
            "right-mixed-4k-150%-side-taskbar",
            Rect::new(1920, -200, 3840, 2160),
            Rect::new(1992, -200, 3768, 2160),
            1.5,
        ),
    ]);
    displays
}

fn base_stage(expanded_width: f64, expanded_height: f64, scale: f64) -> Stage {
    Stage {
        collapsed_scale: scale,
        expanded_scale: scale,
        expanded_width,
        widest_width: expanded_width,
        expanded_height,
        ..Stage::default()
    }
}

fn overlap(island: Area, screen: Area) -> f64 {
    let across = island.right().min(screen.right()) - island.left.max(screen.left);
    let down = island.bottom().min(screen.bottom()) - island.top.max(screen.top);
    across.max(0.0) * down.max(0.0)
}

fn distance(island: Area, screen: Area) -> f64 {
    let (x, y) = island.center();
    (x - x.clamp(screen.left, screen.right())).hypot(y - y.clamp(screen.top, screen.bottom()))
}

fn belongs_to(island: Area, displays: &[Display]) -> &'static str {
    let covers = |display: &&Display| overlap(island, display.screen.frame.into());
    let away = |display: &&Display| distance(island, display.screen.frame.into());
    displays
        .iter()
        .filter(|display| covers(display) > 0.0)
        .max_by(|a, b| covers(a).total_cmp(&covers(b)))
        .or_else(|| displays.iter().min_by(|a, b| away(a).total_cmp(&away(b))))
        .map_or("nowhere", |display| display.name)
}

#[test]
fn right_and_left_near_edge_top_and_bottom_islands_expand_inside_work_area_and_collapse_back() {
    for display in standard_displays() {
        let (room_w, room_h) = stage_room(Some(&display.screen));
        for island_scale in [0.91_f64, 1.0, 1.4] {
            let max_w = max_expanded_width(island_scale, room_w);
            let max_h = max_expanded_height(island_scale, room_h);
            for (panel_label, panel_w, panel_h) in [
                ("default-800x320", 800.0, 320.0),
                ("tall-560x490", 560.0, 490.0),
                ("max-panel", max_w, max_h),
            ] {
                let template = base_stage(panel_w, panel_h, island_scale);
                let stage_w = stage_width_for(&template);
                let stage_pw = (stage_w * display.screen.scale).round();
                let collapsed_pw = COLLAPSED_WIDTH * island_scale * display.screen.scale;
                if collapsed_pw > f64::from(display.screen.work.width) {
                    continue;
                }
                let margin_px = (20.0 * display.screen.scale).round();
                let near_left_cx =
                    f64::from(display.screen.work.left) + collapsed_pw / 2.0 + margin_px;
                let near_right_cx =
                    f64::from(display.screen.work.right()) - collapsed_pw / 2.0 - margin_px;
                let flush_right_cx = f64::from(display.screen.work.right()) - collapsed_pw / 2.0;
                let flush_left_cx = f64::from(display.screen.work.left) + collapsed_pw / 2.0;

                for (x_label, cx) in [
                    ("flush-left", flush_left_cx),
                    ("near-left", near_left_cx),
                    ("near-right", near_right_cx),
                    ("flush-right", flush_right_cx),
                ] {
                    let nominal_x = (cx - stage_pw / 2.0).round() as i32;
                    for (edge_label, pos) in [
                        ("top", Position::at(nominal_x, display.screen.work.top)),
                        (
                            "bottom",
                            Position {
                                edge: Some(Edge::Bottom),
                                ..Position::at(
                                    nominal_x,
                                    display.screen.work.bottom()
                                        - (460.0 * display.screen.scale).round() as i32,
                                )
                            },
                        ),
                    ] {
                        let ctx = format!(
                            "{}@{} scale={island_scale} {panel_label} {edge_label}-{x_label}",
                            display.name, display.screen.scale
                        );
                        let mut collapsed = template;
                        collapsed.position = Some(pos);
                        collapsed.attached_edge = Some(if edge_label == "bottom" {
                            Edge::Bottom
                        } else {
                            Edge::Top
                        });

                        let p_collapsed = display.show(&collapsed);
                        let rect_before = p_collapsed.island;
                        assert_inside_work(
                            rect_before,
                            display.screen.work,
                            &format!("{ctx} (collapsed before)"),
                        );

                        let mut expanded = collapsed;
                        expanded.mode = Mode::Expanded;
                        let p_expanded = display.show(&expanded);
                        let rect_expanded = p_expanded.island;
                        assert_inside_work(
                            rect_expanded,
                            display.screen.work,
                            &format!("{ctx} (expanded)"),
                        );
                        assert_eq!(
                            p_collapsed.window.left, p_expanded.window.left,
                            "{ctx}: stage_x must not jump on expand"
                        );

                        let hit = |x: f64, y: f64| {
                            cursor_on_island(p_expanded.window.into(), (x, y), &p_expanded.stage)
                        };
                        let mid_y = rect_expanded.top + rect_expanded.height / 2.0;
                        assert!(
                            hit(rect_expanded.left + 2.0, mid_y),
                            "{ctx}: hit inside left edge"
                        );
                        assert!(
                            hit(rect_expanded.left + rect_expanded.width - 2.0, mid_y),
                            "{ctx}: hit inside right edge"
                        );
                        assert!(
                            !hit(rect_expanded.left - 2.0, mid_y),
                            "{ctx}: miss outside left edge"
                        );
                        assert!(
                            !hit(rect_expanded.left + rect_expanded.width + 2.0, mid_y),
                            "{ctx}: miss outside right edge"
                        );

                        let p_after = display.show(&collapsed);
                        let rect_after = p_after.island;
                        assert_near(rect_before, rect_after, &format!("{ctx} (collapse back)"));
                    }
                }
            }
        }
    }
}

#[test]
fn left_and_right_docked_side_islands_expand_inside_work_area_across_resolutions_and_scales() {
    for display in standard_displays() {
        let (room_w, room_h) = stage_room(Some(&display.screen));
        for island_scale in [0.91_f64, 1.0, 1.4] {
            let max_w = max_expanded_width(island_scale, room_w);
            let max_h = max_expanded_height(island_scale, room_h);
            for (panel_label, panel_w, panel_h) in [
                ("default-800x320", 800.0, 320.0),
                ("max-panel", max_w, max_h),
                ("oversized-from-4k", 3200.0, 1800.0),
            ] {
                for edge in [Edge::Left, Edge::Right] {
                    for along in [0.0_f64, 0.5, 1.0] {
                        let ctx = format!(
                            "{}@{} scale={island_scale} {panel_label} side={edge:?} along={along}",
                            display.name, display.screen.scale
                        );
                        let mut collapsed = base_stage(panel_w, panel_h, island_scale);
                        collapsed.attached_edge = Some(edge);
                        collapsed.side_column_height = 240.0;
                        collapsed.position = Some(Position {
                            edge: Some(edge),
                            along: Some(along),
                            ..Position::at(display.screen.work.left, display.screen.work.top)
                        });
                        let p_col = display.show(&collapsed);
                        let rect_col = p_col.island;
                        assert_inside_work(
                            rect_col,
                            display.screen.work,
                            &format!("{ctx} (collapsed)"),
                        );

                        let mut expanded = collapsed;
                        expanded.mode = Mode::Expanded;
                        let p_exp = display.show(&expanded);
                        let rect_exp = p_exp.island;
                        assert_inside_work(
                            rect_exp,
                            display.screen.work,
                            &format!("{ctx} (expanded)"),
                        );

                        let p_back = display.show(&collapsed);
                        assert_near(rect_col, p_back.island, &format!("{ctx} (back)"));
                    }
                }
            }
        }
    }
}

#[test]
fn free_floating_island_near_any_corner_expands_inside_work_area_and_preserves_roomy_positions() {
    for display in standard_displays() {
        let template = base_stage(800.0, 490.0, 1.0);
        let stage_w = stage_width_for(&template);
        let stage_pw = (stage_w * display.screen.scale).round();
        let collapsed_pw = COLLAPSED_WIDTH * display.screen.scale;
        let collapsed_ph = COLLAPSED_HEIGHT * display.screen.scale;
        let pad = (24.0 * display.screen.scale).round();

        let corners = [
            (
                "top-left",
                f64::from(display.screen.work.left) + collapsed_pw / 2.0 + pad,
                f64::from(display.screen.work.top) + pad,
            ),
            (
                "top-right",
                f64::from(display.screen.work.right()) - collapsed_pw / 2.0 - pad,
                f64::from(display.screen.work.top) + pad,
            ),
            (
                "bottom-left",
                f64::from(display.screen.work.left) + collapsed_pw / 2.0 + pad,
                f64::from(display.screen.work.bottom()) - collapsed_ph - pad,
            ),
            (
                "bottom-right",
                f64::from(display.screen.work.right()) - collapsed_pw / 2.0 - pad,
                f64::from(display.screen.work.bottom()) - collapsed_ph - pad,
            ),
        ];

        for (corner, cx, top_y) in corners {
            let ctx = format!("{}@{} free-{corner}", display.name, display.screen.scale);
            let mut collapsed = template;
            collapsed.attached_edge = None;
            collapsed.position = Some(Position::at(
                (cx - stage_pw / 2.0).round() as i32,
                top_y.round() as i32,
            ));

            let p_col = display.show(&collapsed);
            let rect_before = p_col.island;

            let mut expanded = collapsed;
            expanded.mode = Mode::Expanded;
            let p_exp = display.show(&expanded);
            let rect_exp = p_exp.island;
            assert_inside_work(rect_exp, display.screen.work, &ctx);

            let p_back = display.show(&collapsed);
            assert_near(rect_before, p_back.island, &ctx);
        }

        if f64::from(display.screen.work.width) >= 900.0 * display.screen.scale
            && f64::from(display.screen.work.height) >= 600.0 * display.screen.scale
        {
            let roomy = base_stage(560.0, 320.0, 1.0);
            let roomy_stage_pw = (stage_width_for(&roomy) * display.screen.scale).round() as i32;
            let center_stage_x =
                display.screen.work.left + (display.screen.work.width - roomy_stage_pw) / 2;
            let top_y = display.screen.work.top + (40.0 * display.screen.scale).round() as i32;
            let mut free_center = roomy;
            free_center.attached_edge = None;
            free_center.position = Some(Position::at(center_stage_x, top_y));
            let placed = display.show(&Stage {
                mode: Mode::Expanded,
                ..free_center
            });
            assert_eq!(
                (placed.window.left, placed.window.top),
                (center_stage_x, top_y),
                "{}@{}: roomy position must stay unchanged",
                display.name,
                display.screen.scale
            );
            assert_eq!(placed.stage.align.anchor_x, 0.0);
            assert_eq!(placed.stage.align.anchor_y, 0.0);
        }
    }
}

#[test]
fn tucked_island_on_any_edge_remains_assigned_to_its_display_across_multi_monitor_layouts() {
    let main = Display::new(
        "main-2x-points",
        Rect::new(0, 0, 3008, 1692),
        Rect::new(0, 25, 3008, 1600),
        1.0,
    );
    let side = Display::new(
        "side-1x-points",
        Rect::new(3008, 0, 2560, 1440),
        Rect::new(3008, 25, 2560, 1415),
        1.0,
    );
    let side_by_side = [main, side];

    for own in [main, side] {
        for tuck_style in [TuckStyle::Edge, TuckStyle::Line, TuckStyle::Hidden] {
            let mut top_state = base_stage(560.0, 320.0, 1.0);
            top_state.under_menu_bar = false;
            top_state.tucked = true;
            top_state.tuck_style = tuck_style;
            let area = own.show(&top_state).unclipped();
            assert_eq!(
                belongs_to(area, &side_by_side),
                own.name,
                "top {tuck_style:?} on {}",
                own.name
            );

            let mut bottom_state = top_state;
            bottom_state.attached_edge = Some(Edge::Bottom);
            bottom_state.position = Some(Position {
                edge: Some(Edge::Bottom),
                ..Position::at(
                    own.centered_x(),
                    own.screen.work.bottom() - STAGE_HEIGHT as i32,
                )
            });
            let area = own.show(&bottom_state).unclipped();
            assert_eq!(
                belongs_to(area, &side_by_side),
                own.name,
                "bottom {tuck_style:?} on {}",
                own.name
            );
        }
    }

    for (own, edge) in [(main, Edge::Left), (side, Edge::Right)] {
        for tuck_style in [TuckStyle::Edge, TuckStyle::Line, TuckStyle::Hidden] {
            for along in [0.0, 0.5, 1.0] {
                let mut side_state = base_stage(560.0, 320.0, 1.0);
                side_state.tucked = true;
                side_state.tuck_style = tuck_style;
                side_state.attached_edge = Some(edge);
                side_state.position = Some(Position {
                    edge: Some(edge),
                    along: Some(along),
                    ..Position::at(own.screen.work.left, own.screen.work.top)
                });
                let area = own.show(&side_state).unclipped();
                assert_eq!(
                    belongs_to(area, &side_by_side),
                    own.name,
                    "{edge:?} {tuck_style:?} along={along}"
                );
            }
        }
    }

    let upper = Display::new(
        "upper",
        Rect::new(0, -1440, 2560, 1440),
        Rect::new(0, -1415, 2560, 1415),
        1.0,
    );
    let lower = Display::new(
        "lower",
        Rect::new(0, 0, 3008, 1692),
        Rect::new(0, 0, 3008, 1692),
        1.0,
    );
    let stacked = [upper, lower];

    for tuck_style in [TuckStyle::Edge, TuckStyle::Line, TuckStyle::Hidden] {
        let mut lower_top = base_stage(560.0, 320.0, 1.0);
        lower_top.under_menu_bar = false;
        lower_top.tucked = true;
        lower_top.tuck_style = tuck_style;
        let area = lower.show_between(&lower_top, false, true).unclipped();
        assert_eq!(
            belongs_to(area, &stacked),
            lower.name,
            "stacked lower top {tuck_style:?}"
        );

        let mut upper_bottom = lower_top;
        upper_bottom.attached_edge = Some(Edge::Bottom);
        upper_bottom.position = Some(Position {
            edge: Some(Edge::Bottom),
            ..Position::at(
                upper.centered_x(),
                upper.screen.work.bottom() - STAGE_HEIGHT as i32,
            )
        });
        let area = upper.show_between(&upper_bottom, true, false).unclipped();
        assert_eq!(
            belongs_to(area, &stacked),
            upper.name,
            "stacked upper bottom {tuck_style:?}"
        );

        let mut upper_left_low = lower_top;
        upper_left_low.attached_edge = Some(Edge::Left);
        upper_left_low.position = Some(Position {
            edge: Some(Edge::Left),
            along: Some(1.0),
            ..Position::at(upper.screen.work.left, upper.screen.work.top)
        });
        let area = upper.show(&upper_left_low).unclipped();
        assert_eq!(
            belongs_to(area, &stacked),
            upper.name,
            "stacked upper left along=1 {tuck_style:?}"
        );
    }
}

#[test]
fn an_island_beside_an_edge_never_crosses_it_at_any_width_on_the_way_open() {
    for display in standard_displays() {
        let work = display.screen.work;
        let stage = Stage {
            mode: Mode::Expanded,
            attached_edge: Some(Edge::Top),
            ..base_stage(810.0, 200.0, 1.0)
        };
        let half = COLLAPSED_WIDTH * display.screen.scale / 2.0;
        let window = stage_width_for(&stage) * display.screen.scale;
        for center in [f64::from(work.left) + half, f64::from(work.right()) - half] {
            let left = (center - window / 2.0).round() as i32;
            let shown = display.show(&Stage {
                position: Some(Position::at(left, work.top)),
                ..stage
            });
            for width in (340..=810).step_by(10) {
                let passing = Stage {
                    expanded_width: f64::from(width),
                    ..shown.stage
                };
                let island = island_area(shown.window.into(), &passing);
                let context = format!("{} at {width}", display.name);
                assert_inside_work(island, work, &context);
                let drawn = island.width / display.screen.scale;
                assert!((drawn - f64::from(width)).abs() < 0.5, "{context}: {drawn}");
            }
        }
    }
}
