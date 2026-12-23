use tauri::PhysicalPosition;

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
}

impl Desk {
    fn new(screen: Screen, base: IslandWindowState, peek_delay: u32, guarded: bool) -> Self {
        let window = screen.place(IslandWindowState { is_tucked: true, ..base }).0.position;
        Self {
            screen, base, guarded, peek_delay, window, edge: EdgeHover::default(), report: HoverReport::default(), now: 0, tucked: true,
            slide: None, hovering: false, peek_at: None, retract_at: None, reveals: 0,
        }
    }

    fn set_tucked(&mut self, tucked: bool) {
        self.tucked = tucked;
        self.slide = Some((self.now, self.window));
        self.peek_at = None;
        self.retract_at = (!tucked && !self.hovering).then_some(self.now + RETRACT_MS);
        self.reveals += u32::from(!tucked);
    }

    fn state(&self) -> IslandWindowState {
        IslandWindowState { is_tucked: self.tucked, out_at_top: !self.tucked, ..self.base }
    }

    fn step(&mut self, (x, y): (f64, f64)) -> bool {
        self.now += TICK_MS;
        let (placed, state) = self.screen.place(self.state());
        if let Some((started, from)) = self.slide {
            let progress = f64::from(self.now - started) / f64::from(SLIDE_MS);
            let at = |(x, y): (i32, i32)| PhysicalPosition::new(x, y);
            let position = interpolate_stage_position(at(from), at(placed.position), progress);
            self.window = (position.x, position.y);
            if progress >= 1.0 {
                self.slide = None;
            }
        }
        let stage = (f64::from(self.window.0), f64::from(self.window.1), f64::from(placed.stage_size.0), f64::from(placed.stage_size.1));
        let on_island = cursor_on_island(stage.0, stage.1, stage.2, stage.3, x, y, state);
        let near = on_island || cursor_near_island(stage.0, stage.1, stage.2, stage.3, x, y, state);
        let inside = if self.guarded { self.edge.poll(state, on_island, Some(stage), Some((x, y))) } else { on_island };
        let sliding = self.slide.is_some() && !(self.guarded && self.edge.parked());
        if let Some(hovering) = self.report.inside(inside, sliding, near) {
            self.hovering = hovering;
            self.peek_at = (hovering && self.tucked).then_some(self.now + self.peek_delay);
            self.retract_at = (!hovering && !self.tucked).then_some(self.now + RETRACT_MS);
        }
        if self.peek_at.is_some_and(|at| self.now >= at) {
            self.set_tucked(false);
        } else if self.retract_at.is_some_and(|at| self.now >= at) {
            self.set_tucked(true);
        }
        !should_ignore_cursor(state, on_island, false)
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
