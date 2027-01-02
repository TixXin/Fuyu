use std::{rc::Rc, time::Duration};

use app_shell_core::place::{
    DRAG_HOLD, Grab, Mode, Notch, Placement, Position, Rect, Screen as Known, ScreenRecheck, Stage,
    aligned_drag, begin_drag, drag_at_scale, drag_moved, drag_snap, drop_island, island_spot,
    out_at_top_after, position_to_save, screen_id, starts_drag,
};
use app_shell_core::settings::{IslandForm, MenuBarPlacement};
use app_shell_native::{Panel, Pixels as Area, Point as Spot, Screen, cursor, screens};
use gpui::{
    Bounds, Context, DispatchPhase, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Styled, Task, Window, canvas,
};

use crate::island::{Face, Island};

#[derive(Clone)]
pub struct Ground {
    pub screens: Rc<dyn Fn() -> Vec<Screen>>,
    pub cursor: Rc<dyn Fn() -> Option<Spot>>,
}

impl Ground {
    pub fn system() -> Self {
        Self {
            screens: Rc::new(screens),
            cursor: Rc::new(cursor),
        }
    }
}

pub(crate) struct Layout {
    pub real: Vec<Screen>,
    pub known: Vec<Known>,
    pub primary: usize,
}

pub(crate) fn rect(area: &Area) -> Rect {
    Rect::new(area.left, area.top, area.width(), area.height())
}

fn area(window: Rect) -> Area {
    Area::new(window.left, window.top, window.width, window.height)
}

impl Layout {
    fn of(real: Vec<Screen>) -> Self {
        let known = real
            .iter()
            .map(|screen| {
                let id = screen_id(Some(&screen.id));
                let scale = f64::from(screen.scale);
                Known {
                    notch: notch_of(screen),
                    ..Known::new(id, rect(&screen.area), rect(&screen.work), scale)
                }
            })
            .collect();
        let primary = real.iter().position(|screen| screen.primary);
        Self {
            known,
            primary: primary.unwrap_or(0),
            real,
        }
    }

    fn scale_at(&self, at: Spot) -> Option<f64> {
        let under = |screen: &&Known| screen.frame.contains((at.x, at.y));
        self.known.iter().find(under).map(|screen| screen.scale)
    }
}

pub(crate) fn notch_of(screen: &Screen) -> Option<Notch> {
    let notch = screen.notch.as_ref()?;
    let side = |length: i32| f64::from(length as f32 / screen.scale);
    Some(Notch::real(side(notch.width()), side(notch.height())))
}

struct Press {
    at: Point<Pixels>,
    cursor: Spot,
    _hold: Task<()>,
}

struct Hand {
    grab: Grab,
    before: Option<Position>,
}

const PICTURE_GAP: f64 = 8.0;

#[derive(Default)]
pub(crate) struct Put {
    ground: Option<Ground>,
    kept: Option<Position>,
    stage: Stage,
    window: Rect,
    scale: f64,
    drawn_in: (f64, f64),
    press: Option<Press>,
    hand: Option<Hand>,
    moved: bool,
    waiting: Option<Area>,
    looks: bool,
    out: bool,
    tucked: bool,
    mode: Mode,
    recheck: ScreenRecheck,
    rechecking: Option<Task<()>>,
}

impl Put {
    pub fn layout(&self) -> Option<Layout> {
        let ground = self.ground.as_ref()?;
        Some(Layout::of((ground.screens)()))
    }

    pub(crate) fn ground(&self) -> Option<&Ground> {
        self.ground.as_ref()
    }

    pub fn cursor(&self) -> Option<Spot> {
        (self.ground.as_ref()?.cursor)()
    }

    pub fn waits_for_a_draw(&self) -> bool {
        self.waiting.is_some()
    }

    pub fn is_dragging(&self) -> bool {
        self.hand.is_some()
    }

    pub fn was_dragged(&self) -> bool {
        self.moved
    }

    pub fn scale(&self) -> f64 {
        self.scale.max(0.1)
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    pub fn window(&self) -> Rect {
        self.window
    }

    pub fn try_position(&mut self, position: Option<Position>) -> bool {
        let changed = self.kept != position;
        self.kept = position;
        changed
    }

    pub fn is_home(&self) -> bool {
        self.stage.placed_position().is_none()
    }

    pub fn hugs_the_top(&self) -> bool {
        self.stage.attached_edge == Some(app_shell_core::place::Edge::Top)
    }

    pub fn picture_of(&mut self, stage: &Stage) {
        self.stage.attached_edge = stage.attached_edge;
        self.stage.align.anchor_y = if stage.attached_edge.is_none() { PICTURE_GAP } else { 0.0 };
        self.stage.position = stage.side().map(|edge| Position {
            edge: Some(edge),
            along: stage.placed_position().and_then(|position| position.along),
            ..Position::at(0, 0)
        });
    }

    pub fn picture_room(&mut self, width: f32, height: f32) {
        self.stage.align.work_height = f64::from(height);
        self.drawn_in(width, height);
    }

    pub fn drawn_in(&mut self, width: f32, height: f32) {
        self.drawn_in = (f64::from(width), f64::from(height));
    }

    pub fn spot_of(&self, size: (f64, f64)) -> (f64, f64) {
        let (left, top) = island_spot(&self.stage, self.drawn_in, size);
        if !self.stage.dragging && let Some((_, along)) = self.stage.placed_position().and_then(Position::side) {
            let align = self.stage.align;
            let center = align.work_top + along * align.work_height;
            let top = (center - size.1 / 2.0).clamp(0.0, (self.drawn_in.1 - size.1).max(0.0));
            return (left, top);
        }
        (left, top)
    }

    fn at_top(&self) -> bool {
        self.tucked || self.out
    }

    pub fn sat(&mut self, placed: &Placement, scale: f64, after_draw: bool) -> Option<Area> {
        self.stage = placed.stage;
        self.window = placed.window;
        self.scale = scale;
        if let Some((_, along)) = self.stage.placed_position().and_then(Position::side) {
            let align = &mut self.stage.align;
            let work_top = self.window.top + (align.work_top * scale).round() as i32;
            let height = (align.work_height * scale).round() as i32;
            let middle = along * f64::from(height);
            let y = (middle - f64::from(self.window.height) / 2.0).round() as i32;
            self.window.top = work_top + y.clamp(0, (height - self.window.height).max(0));
            align.work_top = f64::from(work_top - self.window.top) / scale;
        }
        let area = area(self.window);
        self.waiting = after_draw.then_some(area);
        self.looks |= after_draw;
        (!after_draw).then_some(area)
    }
}

fn carry_to(panel: &Panel, window: Rect) {
    let (there, area) = (panel.frame(), area(window));
    if there == area {
        return;
    }
    if (there.width(), there.height()) == (area.width(), area.height()) {
        panel.move_to(Spot {
            x: area.left,
            y: area.top,
        });
    } else {
        panel.place(area);
    }
}

pub(crate) fn is_beyond(at: Point<Pixels>, window: &Window) -> bool {
    !Bounds::new(Point::default(), window.viewport_size()).contains(&at)
}

pub(crate) fn hand(cx: &Context<Island>) -> impl IntoElement + use<> {
    let (moving, letting_go) = (cx.weak_entity(), cx.weak_entity());
    canvas(
        |_, _, _| (),
        move |_, (), window: &mut Window, _| {
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    drop(moving.update(cx, |island, cx| {
                        if island.resize_move(event, cx) {
                            return;
                        }
                        island.hand_moved(event, cx);
                        let held = event.pressed_button.is_some();
                        island.heard(event.position, held, window, cx);
                    }));
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    drop(letting_go.update(cx, |island, cx| {
                        if event.button == MouseButton::Left {
                            if island.end_resize(cx) {
                                return;
                            }
                            island.set_down(cx);
                        }
                        let within = !is_beyond(event.position, window);
                        island.heard(event.position, within, window, cx);
                    }));
                }
            });
        },
    )
    .absolute()
    .size_0()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayMoveError {
    Dragging,
    FollowMode,
    Disconnected,
    Unplaceable,
}

impl Island {
    pub fn set_ground(&mut self, ground: Ground, cx: &mut Context<Self>) {
        self.follow.clear();
        self.put.ground = Some(ground);
        self.put.kept = self.host().position_kept(cx);
        self.sit(cx);
    }

    pub fn position(&self) -> Option<Position> {
        self.put.kept
    }

    pub fn set_position(&mut self, position: Option<Position>, cx: &mut Context<Self>) {
        self.forget_hand();
        self.follow.clear();
        self.put.kept = position;
        self.put.out = false;
        self.sit(cx);
    }

    pub fn island_edge(&self) -> Option<app_shell_core::place::Edge> {
        self.put.stage().side()
    }

    pub fn island_displays(&self) -> Vec<(Screen, bool)> {
        let Some(layout) = self.put.layout() else { return Vec::new() };
        let here = app_shell_core::place::island_screen(self.put.window(), self.put.stage(), &layout.known);
        layout.real.into_iter().enumerate().map(|(index, screen)| (screen, Some(index) == here)).collect()
    }

    pub fn try_place_on_display(&mut self, target: &Screen, cx: &mut Context<Self>) -> Result<(), DisplayMoveError> {
        if self.put.is_dragging() {
            return Err(DisplayMoveError::Dragging);
        }
        if self.follows() != app_shell_core::place::MonitorFollow::Primary {
            return Err(DisplayMoveError::FollowMode);
        }
        let Some(layout) = self.put.layout() else { return Err(DisplayMoveError::Unplaceable) };
        let Some(index) = layout.real.iter().position(|screen| screen == target) else {
            return Err(DisplayMoveError::Disconnected);
        };
        if index == layout.primary {
            self.send_home(cx);
            return Ok(());
        }
        let screen = &layout.known[index];
        let stage = Stage { mode: Mode::Collapsed, tucked: false, absent: None, stage_width: 0.0,
            followed_monitor: None, ..self.stage_now().sent_home() };
        let Some(placed) = app_shell_core::place::place(&stage, &layout.known, index) else {
            return Err(DisplayMoveError::Unplaceable);
        };
        if placed.screen != index {
            return Err(DisplayMoveError::Unplaceable);
        }
        let position = Position {
            screen: Some(screen.mark()),
            ..Position::at(placed.window.left, placed.window.top)
        };
        let position = position_to_save(position, placed.size.0, screen.scale);
        self.forget_hand();
        self.put.out = false;
        self.keep_position(Some(position), cx);
        self.sit(cx);
        Ok(())
    }

    pub fn place_on_display(&mut self, target: &Screen, cx: &mut Context<Self>) -> bool {
        self.try_place_on_display(target, cx).is_ok()
    }

    pub fn send_home(&mut self, cx: &mut Context<Self>) {
        let was_away = self.put.kept.is_some();
        self.set_position(None, cx);
        if was_away {
            self.host().position_changed(None, cx);
        }
    }

    pub fn screens_changed(&mut self, cx: &mut Context<Self>) {
        self.sit(cx);
        let now = cx.background_executor().now();
        self.put.recheck.note(now, true);
        self.look_later(cx);
    }

    fn look_later(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        self.put.rechecking = self.put.recheck.remaining(now).map(|wait: Duration| {
            cx.spawn(async move |island, cx| {
                cx.background_executor().timer(wait).await;
                drop(island.update(cx, |island, cx| {
                    let now = cx.background_executor().now();
                    if island.put.recheck.take_due(now).is_some() {
                        island.sit(cx);
                    }
                    island.look_later(cx);
                }));
            })
        });
    }

    pub(crate) fn keep_position(&mut self, position: Option<Position>, cx: &mut Context<Self>) {
        self.follow.position = None;
        if self.put.kept != position {
            self.put.kept = position;
            self.host().position_changed(position.as_ref(), cx);
        }
    }

    pub(crate) fn stage_now(&self) -> Stage {
        let (width, height) = self.bar_size();
        let panel = self.panel_size();
        let settings = self.settings();
        let notch = settings.form == IslandForm::Notch;
        let margin_y = match settings.form {
            IslandForm::Notch => 0.0,
            IslandForm::Pill if settings.margin_y == 0.0 => 10.0,
            _ => settings.margin_y,
        };
        Stage {
            mode: self.stage_mode(),
            out_at_top: self.put.at_top(),
            collapsed_scale: settings.collapsed_scale,
            expanded_scale: settings.expanded_scale,
            collapsed_width: width / settings.collapsed_scale,
            collapsed_height: height / settings.collapsed_scale,
            side_column_height: self.column_height() / settings.collapsed_scale,
            expanded_width: panel.width / settings.expanded_scale,
            expanded_height: panel.height / settings.expanded_scale,
            margin_y,
            under_menu_bar: !notch && settings.menu_bar_placement == MenuBarPlacement::Below,
            fit_notch: notch,
            auto_form: settings.form == IslandForm::Auto,
            snaps_home: true,
            only_top: false,
            monitor_follow: self.follows(),
            followed_monitor: self.follow.at,
            ..self.put.stage
        }
    }

    pub(crate) fn stage_to_place(&self) -> Stage {
        let position = self.follow.position.unwrap_or(self.put.kept);
        Stage {
            position,
            attached_edge: position.and_then(|position| position.edge),
            stage_width: 0.0,
            absent: None,
            ..self.stage_now()
        }
    }

    fn stage_mode(&self) -> Mode {
        if self.is_open() {
            Mode::Expanded
        } else {
            Mode::Collapsed
        }
    }

    pub(crate) fn note_tuck(&mut self, cx: &mut Context<Self>) {
        let was = self.put.at_top();
        let before = Stage {
            tucked: self.put.tucked,
            mode: self.put.mode,
            out_at_top: self.put.out,
            ..Stage::default()
        };
        self.put.tucked = self.is_tucked();
        self.put.mode = self.stage_mode();
        self.put.out = out_at_top_after(&before, self.put.tucked, self.put.mode);
        if was != self.put.at_top() && !self.put.is_home() {
            self.settle(true, cx);
        }
    }

    pub(crate) fn hand_down(
        &mut self,
        event: &MouseDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.resizing() {
            return;
        }
        let takes = match self.face() {
            Face::Bar | Face::Peek => {
                !self.on_button(event.position) && !self.in_peek_drawer(event.position)
            }
            Face::Panel => true,
            Face::Strip | Face::Card => false,
        };
        let Some(cursor) = self
            .put
            .cursor()
            .filter(|_| takes && self.put.window.is_usable())
        else {
            return;
        };
        let hold = cx.spawn(async move |island, cx| {
            cx.background_executor().timer(DRAG_HOLD).await;
            drop(island.update(cx, Self::pick_up));
        });
        self.put.press = Some(Press {
            at: event.position,
            cursor,
            _hold: hold,
        });
    }

    fn pick_up(&mut self, cx: &mut Context<Self>) {
        let Some(Press { cursor, .. }) = self.put.press.take() else {
            return;
        };
        let now = Stage {
            out_at_top: false,
            ..self.stage_now()
        };
        let Some(mut held) = begin_drag(&now, self.put.window) else {
            return;
        };
        if held.side().is_some() {
            let size = now.base_size();
            let drawn = (size.0 * now.active_scale(), size.1 * now.active_scale());
            held.align.anchor_y = self.put.spot_of(drawn).1;
        }
        let at = (f64::from(cursor.x), f64::from(cursor.y));
        self.put.hand = Some(Hand {
            grab: Grab::of(at, self.put.window, self.put.scale),
            before: self.put.kept,
        });
        self.put.stage = held;
        self.put.out = false;
        self.put.moved = true;
        self.put.waiting = None;
        self.forget_click();
        self.set_notch(None, cx);
    }

    fn hand_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.set_down(cx);
            return;
        }
        if self.put.is_dragging() {
            self.carry();
            return;
        }
        let Some(press) = &self.put.press else {
            return;
        };
        let spot = |at: Point<Pixels>| (f64::from(f32::from(at.x)), f64::from(f32::from(at.y)));
        if starts_drag(spot(press.at), spot(event.position)) {
            self.pick_up(cx);
            self.carry();
        }
    }

    fn carry(&mut self) {
        let (Some(hand), Some(at), Some(layout)) =
            (&self.put.hand, self.put.cursor(), self.put.layout())
        else {
            return;
        };
        let scale = match self.seat() {
            Some(seat) => f64::from(seat.panel.scale()),
            None => layout.scale_at(at).unwrap_or(self.put.scale),
        };
        let (left, top) = hand.grab.origin((f64::from(at.x), f64::from(at.y)), scale);
        self.rescale(scale);
        let window = Rect {
            left,
            top,
            ..self.put.window
        };
        let (left, top) = aligned_drag(&self.put.stage, &layout.known, window);
        self.put.stage = drag_moved(&self.put.stage, (left, top));
        let window = Rect {
            left,
            top,
            ..window
        };
        self.put.window = window;
        if let Some(seat) = self.seat() {
            seat.panel.soon(move |panel| carry_to(panel, window));
        }
    }

    fn rescale(&mut self, scale: f64) {
        if (scale - self.put.scale).abs() > f64::EPSILON {
            let (stage, window) = drag_at_scale(&self.put.stage, self.put.window, scale);
            self.put.stage = stage;
            self.put.window = window;
            self.put.scale = scale;
        }
    }

    pub(crate) fn set_down(&mut self, cx: &mut Context<Self>) {
        self.put.press = None;
        let Some(hand) = self.put.hand.take() else {
            return;
        };
        let Some(layout) = self.put.layout() else {
            return;
        };
        let under = drag_snap(&self.put.stage, &layout.known, self.put.window);
        if let Some((index, _)) = under {
            self.rescale(layout.known[index].scale);
        }
        let mut landing = self.put.stage;
        if landing.side().is_some() {
            landing.drag_shift.1 = (landing.align.anchor_y * self.put.scale).round() as i32;
        }
        let dropped = drop_island(
            &landing,
            &layout.known,
            layout.primary,
            self.put.window,
            self.put.scale,
        );
        let width = dropped.window_width();
        let position = dropped
            .position
            .map(|position| position_to_save(position, width, self.put.scale));
        self.put.stage = dropped;
        self.put.kept = hand.before;
        self.follow.clear();
        self.keep_position(position, cx);
        self.settle(true, cx);
    }

    fn forget_hand(&mut self) {
        self.put.press = None;
        if self.put.hand.take().is_some() {
            self.put.moved = false;
            self.put.stage = Stage::default();
        }
    }

    pub(crate) fn put_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(area) = self.put.waiting.take()
            && let Some(seat) = self.seat()
        {
            seat.panel.soon(move |panel| panel.place(area));
        }
        if std::mem::take(&mut self.put.looks) {
            cx.defer_in(window, Self::look_at_pointer);
        }
    }

    pub(crate) fn pointer_spot(&self) -> Option<(f64, f64)> {
        let (frame, scale) = (self.put.window, self.put.scale.max(0.1));
        self.put.cursor().map(|at| {
            (
                f64::from(at.x - frame.left) / scale,
                f64::from(at.y - frame.top) / scale,
            )
        })
    }

    fn look_at_pointer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let spot = self.pointer_spot();
        self.pointer_moved(spot, window, cx);
        self.put.moved = false;
    }
}
