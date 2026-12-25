use tauri::PhysicalPosition;

use super::super::drag_passthrough::{external_drag_passthrough, ExternalDragGuard};
use super::super::geometry::{
    cursor_near_island, cursor_on_island, interpolate_stage_position, island_rect, should_ignore_cursor, stage_height_for,
    stage_width_for, IslandOnScreen,
};
use super::super::hover_report::HoverReport;
use super::super::notch::Notch;
use super::super::stage_fit::{place_stage, ScreenPlacementInput, StagePlacement};
use super::super::state::{Edge, IslandPosition, IslandWindowState, TuckStyle};
use super::EdgeHover;

const TICK_MS: u32 = 12;
const SLIDE_MS: u32 = 320;
const RETRACT_MS: u32 = 300;
const HALF_MINUTE_MS: u32 = 30_000;

#[derive(Clone, Copy)]
struct Screen {
    top: i32,
    bars: (i32, i32),
    scale: f64,
    top_is_outer: bool,
    bottom_is_outer: bool,
}

const PLAIN: Screen = Screen { top: 0, bars: (0, 0), scale: 1.0, top_is_outer: true, bottom_is_outer: true };

impl Screen {
    fn place(self, state: IslandWindowState) -> (StagePlacement, IslandWindowState) {
        let (width, height) = ((1920.0 * self.scale) as i32, (1080.0 * self.scale) as i32);
        let stage = (stage_width_for(state), stage_height_for(state));
        let input = ScreenPlacementInput {
            monitor_origin: (0, self.top),
            monitor_size: (width as u32, height as u32),
            work: (0, self.top + self.bars.0, width, height - self.bars.0 - self.bars.1),
            scale: self.scale,
            under_menu_bar: state.under_menu_bar,
            notch: state.notch,
            top_is_outer: self.top_is_outer,
            bottom_is_outer: self.bottom_is_outer,
            centered_x: (width - (stage.0 * self.scale).round() as i32) / 2,
            stage_logical_size: stage,
            on_taskbar: None,
        };
        let placed = place_stage(state, input);
        (placed, placed.positioned_state(state, state.notch))
    }

    fn rect(self, state: IslandWindowState) -> IslandOnScreen {
        let (placed, positioned) = self.place(state);
        let (x, y) = placed.position;
        let (width, height) = placed.stage_size;
        island_rect(f64::from(x), f64::from(y), f64::from(width), f64::from(height), positioned)
    }
}

struct Desk {
    screen: Screen,
    base: IslandWindowState,
    guarded: bool,
    edge: EdgeHover,
    report: HoverReport,
    now: u32,
    tucked: bool,
    slide: Option<(u32, (i32, i32))>,
    window: (i32, i32),
    hovering: bool,
    peek_delay: u32,
    peek_at: Option<u32>,
    retract_at: Option<u32>,
    reveals: u32,
    pressed: bool,
    guard: ExternalDragGuard,
    entered_while_out: u32,
    lag: u32,
    settled: ((i32, i32), IslandWindowState),
}

impl Desk {
    fn new(screen: Screen, base: IslandWindowState, peek_delay: u32, guarded: bool) -> Self {
        let (placed, state) = screen.place(IslandWindowState { is_tucked: true, ..base });
        let window = placed.position;
        Self {
            screen, base, guarded, peek_delay, window, edge: EdgeHover::default(), report: HoverReport::default(), now: 0, tucked: true,
            slide: None, hovering: false, peek_at: None, retract_at: None, reveals: 0,
            pressed: false, guard: ExternalDragGuard::default(), entered_while_out: 0,
            lag: 0, settled: (placed.stage_size, state),
        }
    }

    fn set_tucked(&mut self, tucked: bool) {
        self.tucked = tucked;
        self.slide = Some((self.now + self.lag * TICK_MS, self.window));
        self.peek_at = None;
        self.retract_at = (!tucked && !self.hovering).then_some(self.now + RETRACT_MS);
        self.reveals += u32::from(!tucked);
    }

    fn state(&self) -> IslandWindowState {
        IslandWindowState { is_tucked: self.tucked, out_at_top: !self.tucked, ..self.base }
    }

    fn step(&mut self, (x, y): (f64, f64)) -> bool {
        self.now += TICK_MS;
        let asked = self.state();
        let (placed, settled) = self.screen.place(asked);
        let waiting = self.slide.is_some_and(|(started, _)| self.now <= started);
        if !waiting {
            self.settled = (placed.stage_size, settled);
        }
        let (size, settled) = self.settled;
        let state = IslandWindowState { is_tucked: asked.is_tucked, out_at_top: asked.out_at_top, ..settled };
        if let Some((started, from)) = self.slide.filter(|_| !waiting) {
            let progress = f64::from(self.now - started) / f64::from(SLIDE_MS);
            let at = |(x, y): (i32, i32)| PhysicalPosition::new(x, y);
            let position = interpolate_stage_position(at(from), at(placed.position), progress);
            self.window = (position.x, position.y);
            if progress >= 1.0 {
                self.slide = None;
            }
        }
        let stage = (f64::from(self.window.0), f64::from(self.window.1), f64::from(size.0), f64::from(size.1));
        let on_island = cursor_on_island(stage.0, stage.1, stage.2, stage.3, x, y, state);
        let near = on_island || cursor_near_island(stage.0, stage.1, stage.2, stage.3, x, y, state);
        let dragging = self.guard.poll(self.pressed, on_island, false, false);
        let inside = if external_drag_passthrough(state, dragging) {
            self.edge.forget();
            false
        } else if self.guarded {
            self.edge.poll(state, on_island, Some(stage), Some((x, y)))
        } else {
            on_island
        };
        let moving = self.slide.is_some() && !waiting;
        let landing = moving.then_some((f64::from(placed.position.0), f64::from(placed.position.1), stage.2, stage.3));
        let sliding = moving && !(self.guarded && self.edge.parked());
        if let Some(hovering) = self.report.inside(inside, sliding, near) {
            self.hovering = hovering;
            self.peek_at = (hovering && self.tucked).then_some(self.now + self.peek_delay);
            self.retract_at = (!hovering && !self.tucked).then_some(self.now + RETRACT_MS);
            self.entered_while_out += u32::from(hovering && !self.tucked);
        }
        if self.peek_at.is_some_and(|at| self.now >= at) {
            self.set_tucked(false);
        } else if self.retract_at.is_some_and(|at| self.now >= at) {
            self.set_tucked(true);
        }
        !should_ignore_cursor(state, on_island || (self.guarded && self.edge.catches_press(landing, state, Some((x, y)))), false)
    }

    fn rest(&mut self, cursor: (f64, f64), ms: u32) {
        for _ in 0..ms / TICK_MS {
            self.step(cursor);
        }
    }
}

fn island(tuck_style: TuckStyle, margin_y: f64) -> IslandWindowState {
    IslandWindowState { tuck_style, margin_y, under_menu_bar: true, ..IslandWindowState::default() }
}

fn docked(edge: Edge, y: i32) -> Option<IslandPosition> {
    Some(IslandPosition { edge: Some(edge), along: Some(0.5), ..IslandPosition::at(700, y) })
}

fn parked_reveals(screen: Screen, base: IslandWindowState, cursor: (f64, f64), peek_delay: u32, guarded: bool) -> (u32, bool) {
    let mut desk = Desk::new(screen, base, peek_delay, guarded);
    desk.rest((cursor.0, f64::from(screen.top) + 540.0 * screen.scale), 60);
    desk.rest(cursor, HALF_MINUTE_MS);
    (desk.reveals, desk.tucked)
}

#[test]
fn a_cursor_resting_between_the_floating_island_and_the_screen_edge_brings_it_out_once() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        for style in [TuckStyle::Edge, TuckStyle::Line, TuckStyle::Hidden] {
            for (top, bar, top_is_outer) in [(0, 0, true), (0, 40, true), (1440, 0, false), (1440, 40, false)] {
                let screen = Screen { top, bars: (bar, 0), scale, top_is_outer, ..PLAIN };
                for margin in [0.0, 10.0, 48.0, 160.0] {
                    let dragged = Some(IslandPosition::at((300.0 * scale) as i32, top + 400));
                    for custom_position in [None, dragged] {
                        let base = IslandWindowState { custom_position, ..island(style, margin) };
                        let strip = screen.rect(IslandWindowState { is_tucked: true, ..base });
                        let cursor = (strip.left + strip.width / 2.0, f64::from(top + bar) + 1.0);
                        for delay in [0, 150, 1000] {
                            assert_eq!(parked_reveals(screen, base, cursor, delay, true), (1, false), "{style:?} {scale} {top} {bar} {margin} {delay}");
                        }
                    }
                }
            }
        }
    }
    let cursor = (960.0, 1.0);
    assert!(parked_reveals(PLAIN, island(TuckStyle::Edge, 10.0), cursor, 150, false).0 > 10);
}

#[test]
fn whatever_part_of_the_strip_wakes_the_island_also_keeps_it_out_on_every_edge() {
    let base = IslandWindowState { side_column_height: 48.0, ..island(TuckStyle::Edge, 10.0) };
    let taskbar = Screen { bars: (0, 48), ..PLAIN };
    let notch = Some(Notch::simulated(1.0));
    let cases = [
        (PLAIN, IslandWindowState { custom_position: docked(Edge::Left, 500), ..base }),
        (PLAIN, IslandWindowState { custom_position: docked(Edge::Right, 500), ..base }),
        (taskbar, IslandWindowState { custom_position: docked(Edge::Bottom, 572), ..base }),
        (Screen { bottom_is_outer: false, ..taskbar }, IslandWindowState { custom_position: docked(Edge::Bottom, 572), ..base }),
        (Screen { bars: (40, 0), ..PLAIN }, base),
        (PLAIN, IslandWindowState { notch, fit_notch: true, under_menu_bar: false, margin_y: 0.0, ..base }),
    ];
    for (index, (screen, base)) in cases.into_iter().enumerate() {
        let strip = screen.rect(IslandWindowState { is_tucked: true, ..base });
        for step in 0..=8 {
            let along = f64::from(step) / 8.0;
            let cursor = (strip.left + strip.width * (0.2 + 0.6 * along), strip.top + strip.height * along);
            let (reveals, tucked) = parked_reveals(screen, base, cursor, 0, true);
            assert!(reveals <= 1 && tucked == (reveals == 0), "case {index} {cursor:?} {reveals} {tucked}");
        }
        let middle = (strip.left + strip.width / 2.0, strip.top + strip.height / 2.0);
        assert_eq!(parked_reveals(screen, base, middle, 0, true), (1, false), "case {index}");
    }
}

#[test]
fn leaving_takes_the_island_back_and_only_a_moved_cursor_brings_it_out_again() {
    let mut desk = Desk::new(PLAIN, island(TuckStyle::Edge, 10.0), 0, true);
    desk.rest((960.0, 200.0), 60);
    desk.rest((960.0, 3.0), 1000);
    assert!(!desk.tucked);
    desk.rest((960.0, 200.0), RETRACT_MS / 2);
    desk.rest((960.0, 3.0), HALF_MINUTE_MS);
    assert_eq!((desk.reveals, desk.tucked), (1, true));
    desk.rest((960.0, 4.0), HALF_MINUTE_MS);
    assert_eq!((desk.reveals, desk.tucked), (2, false));
    desk.rest((960.0, 200.0), RETRACT_MS + 2 * TICK_MS);
    assert!(desk.tucked);
}

#[test]
fn an_island_tucked_away_while_the_cursor_rests_in_the_gap_stays_away() {
    let mut desk = Desk::new(PLAIN, island(TuckStyle::Edge, 10.0), 0, true);
    desk.rest((960.0, 200.0), 60);
    desk.rest((960.0, 3.0), 1000);
    desk.set_tucked(true);
    desk.step((960.0, 3.0));
    assert!(!desk.hovering);
    desk.rest((960.0, 3.0), HALF_MINUTE_MS);
    assert_eq!((desk.reveals, desk.tucked), (1, true));
}

#[test]
fn the_gap_counts_as_hovering_but_never_takes_clicks() {
    let mut desk = Desk::new(PLAIN, island(TuckStyle::Edge, 10.0), 0, true);
    desk.rest((960.0, 200.0), 60);
    desk.rest((960.0, 3.0), 1000);
    assert!(!desk.step((960.0, 3.0)) && desk.hovering);
    assert!(desk.step((960.0, 20.0)) && desk.hovering);
    assert!(!desk.step((960.0, 3.0)) && desk.hovering);
    assert!(!desk.step((400.0, 3.0)) && !desk.hovering);
}

#[test]
fn a_press_while_the_island_slides_out_is_not_handed_to_the_window_behind_it() {
    let bottom = Screen { bars: (0, 48), ..PLAIN };
    let dock = |screen: Screen| (screen, IslandWindowState { custom_position: docked(Edge::Bottom, 572), ..island(TuckStyle::Edge, 0.0) });
    for (screen, base) in [(PLAIN, island(TuckStyle::Edge, 0.0)), (PLAIN, island(TuckStyle::Edge, 10.0)), dock(bottom)] {
        let strip = screen.rect(IslandWindowState { is_tucked: true, ..base });
        let out = screen.rect(IslandWindowState { out_at_top: true, ..base });
        let x = strip.left + strip.width / 2.0;
        let mut desk = Desk::new(screen, base, 0, true);
        desk.rest((x, 540.0), 60);
        let on_strip = (x, strip.top + strip.height / 2.0);
        while desk.tucked {
            desk.step(on_strip);
        }
        let landing = (x, out.top + out.height / 2.0);
        desk.step(landing);
        let mut frames = 0;
        while desk.slide.is_some() {
            assert!(desk.step(landing), "frame {frames}");
            frames += 1;
        }
        assert!(frames > 5);
        assert!(!desk.step((x, 540.0)));
    }
}

#[test]
fn an_island_that_comes_out_by_itself_does_not_take_a_press_meant_for_the_window_behind_it() {
    let base = island(TuckStyle::Edge, 0.0);
    let out = PLAIN.rect(IslandWindowState { out_at_top: true, ..base });
    let landing = (out.left + out.width / 2.0, out.top + out.height - 4.0);
    let mut desk = Desk::new(PLAIN, base, 0, true);
    desk.rest(landing, 1000);
    desk.set_tucked(false);
    desk.step(landing);
    assert!(desk.slide.is_some() && !desk.step(landing));
}

#[test]
fn a_wide_gap_is_only_a_way_through_and_resting_in_it_lets_the_island_go_back() {
    for scale in [1.0, 1.5] {
        for (margin, resting) in [(60.0, 45.0), (160.0, 35.0), (160.0, 120.0)] {
            let screen = Screen { scale, ..PLAIN };
            let mut desk = Desk::new(screen, island(TuckStyle::Edge, margin), 0, true);
            desk.rest((960.0 * scale, 500.0 * scale), 60);
            desk.rest((960.0 * scale, 3.0), 1000);
            assert!(!desk.tucked);
            desk.rest((960.0 * scale, resting * scale), RETRACT_MS / 2);
            desk.rest((960.0 * scale, (margin + 10.0) * scale), 1000);
            assert_eq!((desk.reveals, desk.tucked, desk.hovering), (1, false, true), "{scale} {margin} {resting}");
            desk.rest((960.0 * scale, resting * scale), HALF_MINUTE_MS);
            assert_eq!((desk.reveals, desk.tucked), (1, true), "{scale} {margin} {resting}");
        }
    }
}

#[test]
fn a_window_that_moves_a_moment_after_the_state_still_comes_out_once_and_never_opens_by_itself() {
    let bottom = Screen { bars: (0, 48), ..PLAIN };
    for scale in [1.0, 1.25, 1.5, 1.75] {
        for style in [TuckStyle::Edge, TuckStyle::Line, TuckStyle::Hidden] {
            for (collapsed_height, margin) in [(30.0, 0.0), (30.0, 10.0), (38.0, 0.0), (38.0, 10.0)] {
                for docked_at in [None, Some((960.0 * scale) as i32)] {
                    let screen = Screen { scale, ..if docked_at.is_some() { bottom } else { PLAIN } };
                    let position = docked_at.map(|x| IslandPosition { edge: Some(Edge::Bottom), ..IslandPosition::at(x - (410.0 * scale) as i32, 0) });
                    let base = IslandWindowState { collapsed_height, custom_position: position, ..island(style, margin) };
                    let edge = f64::from((1080.0 * scale) as i32 - screen.bars.1) - 1.0;
                    let y = if docked_at.is_some() { edge } else { 1.0 };
                    for lag in 0..=2 {
                        let mut desk = Desk::new(screen, base, 0, true);
                        desk.lag = lag;
                        desk.rest((960.0 * scale, 540.0 * scale), 60);
                        desk.rest((960.0 * scale, y), HALF_MINUTE_MS);
                        assert_eq!(
                            (desk.reveals, desk.tucked, desk.entered_while_out),
                            (1, false, 0),
                            "{style:?} {scale} {collapsed_height} {margin} {docked_at:?} {lag}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn moving_from_the_gap_onto_the_island_is_not_reported_as_coming_in_again() {
    let mut desk = Desk::new(PLAIN, island(TuckStyle::Edge, 10.0), 0, true);
    desk.rest((960.0, 200.0), 60);
    desk.rest((960.0, 3.0), 1000);
    desk.rest((960.0, 25.0), 1000);
    assert_eq!((desk.entered_while_out, desk.hovering), (0, true));
    desk.rest((960.0, 200.0), 96);
    desk.rest((960.0, 25.0), 96);
    assert_eq!((desk.entered_while_out, desk.hovering), (1, true));
}

#[test]
fn letting_go_of_a_drag_on_the_strip_brings_the_island_out_at_once() {
    let mut desk = Desk::new(PLAIN, island(TuckStyle::Edge, 10.0), 0, true);
    desk.rest((960.0, 200.0), 60);
    desk.pressed = true;
    desk.rest((960.0, 200.0), 60);
    desk.rest((960.0, 3.0), 240);
    assert_eq!((desk.reveals, desk.hovering), (0, false));
    desk.pressed = false;
    desk.rest((960.0, 3.0), HALF_MINUTE_MS);
    assert_eq!((desk.reveals, desk.tucked), (1, false));
}

#[test]
fn pressing_in_the_gap_and_letting_go_does_not_count_as_coming_back() {
    let mut desk = Desk::new(PLAIN, island(TuckStyle::Edge, 10.0), 0, true);
    desk.rest((960.0, 200.0), 60);
    desk.rest((960.0, 3.0), 1000);
    assert!(desk.hovering);
    desk.pressed = true;
    desk.rest((960.0, 3.0), 96);
    assert!(!desk.hovering);
    desk.pressed = false;
    desk.rest((960.0, 3.0), 96);
    assert!(!desk.hovering && !desk.tucked);
    desk.rest((960.0, 3.0), HALF_MINUTE_MS);
    assert_eq!((desk.reveals, desk.tucked), (1, true));
}
