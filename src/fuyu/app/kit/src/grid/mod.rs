mod acts;
mod carry;
mod fall;
mod places;
mod visibility;

use std::{collections::HashSet, rc::Rc};

use gpui::{AnyElement, App, ClickEvent, Context, DragMoveEvent, EventEmitter, ExternalPaths, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke, ListAlignment, ListOffset, ListState, MouseButton, MouseDownEvent, ParentElement, Pixels, Render, Role, SharedString, StatefulInteractiveElement, Styled, Toggled, Window, canvas, div, prelude::FluentBuilder, px};

use crate::{reach::Reached, badge::{Badge, BadgeKind}, button::Button, control::{Draw, Edged, FADED, Lettered, Outlined, Ring, mark}, drag_out::hand_over, fit::{Tall, fitted}, empty::{Empty, EmptyKind, bone}, list::{Group, ListDone, ListEvent, Row, Ways, carry::{Carried, Ghost}, heading, outside, pick::{How, Picks, Tap}, rows::Held, takes_files}, popup::{notify_later, watch_width}, stack::bar, text::Text, theme::{lively, Radius, Size, Theme, Tone, over, unit}, words::Word};

use gpui_base::input::Escape;

use acts::Acts;
use carry::{Carry, Side};
use fall::Fall;
use places::{Line, Spot, Way, column_of, first_spot, line_of, lines, step};
use crate::list::visibility::{Sample, TailView, Watch};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Columns {
    Count(usize),
    Least(f32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    #[default]
    Picture,
    Tile,
    Waterfall,
}

#[derive(Clone)]
pub struct GridSpec {
    pub name: SharedString,
    pub total: usize,
    pub groups: Vec<Group>,
    pub columns: Columns,
    pub look: Look,
    pub gap: Size,
    pub ratios: Rc<[f32]>,
    pub picks: bool,
    pub tallest: Option<f32>,
    pub empty: Option<Draw>,
}

impl Default for GridSpec {
    fn default() -> Self {
        Self { name: SharedString::default(), total: 0, groups: Vec::new(), columns: Columns::Least(140.0), look: Look::Picture, gap: Size::S, ratios: Rc::default(), picks: false, tallest: None, empty: None }
    }
}

pub struct Grid {
    spec: GridSpec,
    ways: Ways,
    lines: Vec<Line>,
    fall: Fall,
    fall_top: usize,
    fall_gap: Pixels,
    columns: usize,
    width: Pixels,
    held: Held,
    tail: Watch,
    closed: HashSet<SharedString>,
    picked: Option<SharedString>,
    picks: Picks,
    carry: Option<Carry>,
    acts: Acts,
    at: Spot,
    here: Option<(Spot, SharedString)>,
    column: usize,
    state: ListState,
    tall: Tall,
    handle: FocusHandle,
    keyboard: bool,
    asking: bool,
}

impl EventEmitter<ListEvent> for Grid {}

impl EventEmitter<ListDone> for Grid {}

impl Focusable for Grid {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.handle.clone()
    }
}

const SPARE: f32 = 300.0;
const MAX_COLUMNS: usize = 32;

impl Grid {
    pub fn new(spec: GridSpec, cx: &mut Context<Self>) -> Self {
        let closed = spec.groups.iter().filter(|group| group.collapsed).map(|group| group.id.clone()).collect();
        let columns = if let Columns::Count(count) = spec.columns { count.clamp(1, MAX_COLUMNS) } else { 0 };
        let is_fall = spec.look == Look::Waterfall;
        let lines = if columns == 0 || is_fall { Vec::new() } else { lines(spec.total, &spec.groups, &closed, columns) };
        let state = ListState::new(lines.len(), ListAlignment::Top, px(if is_fall { fall::HIGHEST } else { SPARE }));
        let at = first_spot(&lines);
        Self { tail: Watch::new(spec.total), spec, ways: Ways::default(), lines, fall: Fall::default(), fall_top: 0, fall_gap: px(0.0), columns, width: px(0.0), held: Held::default(), closed, picked: None, picks: Picks::default(), carry: None, acts: Acts::default(), at, here: None, column: 0, state, tall: Tall::default(), handle: cx.focus_handle(), keyboard: false, asking: false }
    }

    pub fn respec(&mut self, spec: GridSpec, cx: &mut Context<Self>) {
        self.tail.restart(spec.total);
        for group in &spec.groups {
            let before = self.spec.groups.iter().find(|old| old.id == group.id);
            if before.is_none_or(|old| old.collapsed != group.collapsed) {
                if group.collapsed { self.closed.insert(group.id.clone()) } else { self.closed.remove(&group.id) };
            }
        }
        self.remember();
        if spec.total != self.spec.total || spec.groups != self.spec.groups {
            self.carry = None;
        }
        self.picks.cancel();
        self.held.stale(spec.total);
        self.spec = spec;
        self.arrange(cx);
    }

    pub fn set_ways(&mut self, ways: Ways, cx: &mut Context<Self>) {
        if !ways.many {
            self.picks = Picks::default();
        }
        self.ways = ways;
        cx.notify();
    }

    pub fn put_rows(&mut self, from: usize, rows: Vec<Row>, cx: &mut Context<Self>) {
        self.tail.received(from, rows.len());
        let end = from + rows.len();
        self.remember();
        if !self.held.same(from, &rows) {
            self.carry = None;
        }
        self.held.put(from, rows, self.spec.total);
        self.follow();
        if self.falls() {
            cx.notify();
        } else if self.spec.groups.is_empty() && self.columns > 0 {
            let last = end.div_ceil(self.columns).min(self.lines.len());
            let first = from / self.columns;
            if first < last {
                self.state.remeasure_items(first..last);
            }
        } else {
            for (at, line) in self.lines.iter().enumerate() {
                if matches!(line, Line::Cells(range) if range.start < end && range.end > from) {
                    self.state.remeasure_items(at..at + 1);
                }
            }
        }
        self.finish_picks(cx);
    }

    pub fn rows_failed(&mut self, from: usize, cx: &mut Context<Self>) {
        self.tail.failed(from);
        self.held.failed(from);
        self.finish_picks(cx);
    }

    fn finish_picks(&mut self, cx: &mut Context<Self>) {
        let changed = self.picks.finish(&mut self.held, self.spec.total) || self.picks.drop_gone(&self.held, self.spec.total);
        self.tell_picks(changed, cx);
        self.ask_later(cx);
    }

    fn remember(&mut self) {
        if self.here.is_none()
            && let Spot::Cell(at @ 1..) = self.at
        {
            self.here = self.held.find(at).map(|row| (self.at, row.id.clone()));
        }
    }

    fn follow(&mut self) {
        let Some((spot, id)) = self.here.as_mut().filter(|(spot, _)| *spot == self.at) else {
            return;
        };
        if let Some(at) = self.held.place(id).map(Spot::Cell).filter(|at| line_of(&self.lines, *at).is_some()) {
            *spot = at;
            self.at = at;
            self.column = column_of(&self.lines, at).unwrap_or(self.column);
        }
    }

    pub fn pick(&mut self, id: Option<SharedString>, cx: &mut Context<Self>) {
        self.picked = id;
        cx.notify();
    }

    pub fn picked(&self) -> Option<&SharedString> {
        self.picked.as_ref()
    }

    pub fn chosen(&self) -> &[SharedString] {
        &self.picks.ids
    }

    pub fn choose(&mut self, ids: Vec<SharedString>, cx: &mut Context<Self>) {
        self.picks.set(ids);
        cx.notify();
    }

    pub fn show(&mut self, row: usize, cx: &mut Context<Self>) {
        self.go(Spot::Cell(row), true, cx);
        self.picks.stand(row, &self.held);
    }

    fn go(&mut self, spot: Spot, settles: bool, cx: &mut Context<Self>) {
        let Some(line) = line_of(&self.lines, spot) else {
            return;
        };
        self.at = spot;
        if settles {
            self.column = column_of(&self.lines, spot).unwrap_or(self.column);
        }
        if self.falls() {
            self.reveal_in_fall(spot, line);
        } else {
            self.state.scroll_to_reveal_item(line);
        }
        cx.notify();
    }

    fn falls(&self) -> bool {
        self.spec.look == Look::Waterfall
    }

    fn reveal_in_fall(&self, spot: Spot, line: usize) {
        let Spot::Cell(at) = spot else { return };
        let Some((offset, _)) = self.fall.offset(at) else { return };
        if !self.state.bounds_for_item(line).is_some_and(|band| self.fall.is_shown(at, band.top(), self.state.viewport_bounds())) {
            self.state.scroll_to(ListOffset { item_ix: line, offset_in_item: px(offset) });
        }
    }

    fn pour(&mut self) -> Vec<Line> {
        if self.width <= px(0.0) {
            return Vec::new();
        }
        self.fall = Fall::new(self.spec.total, &self.spec.ratios, self.columns, self.width.into(), self.fall_gap.into());
        self.fall.lines()
    }

    fn arrange(&mut self, cx: &mut Context<Self>) {
        self.tail.invalidate();
        self.columns = match self.spec.columns {
            Columns::Count(count) => count.clamp(1, MAX_COLUMNS),
            Columns::Least(_) if self.width <= px(0.0) => 0,
            Columns::Least(_) => self.columns.clamp(1, MAX_COLUMNS),
        };
        let new = if self.columns == 0 { Vec::new() } else if self.falls() { self.pour() } else { lines(self.spec.total, &self.spec.groups, &self.closed, self.columns) };
        let same = self.lines.iter().zip(&new).take_while(|(old, new)| old == new).count();
        self.state.splice(same..self.lines.len(), new.len() - same);
        self.lines = new;
        if line_of(&self.lines, self.at).is_none() {
            let at = match self.at {
                Spot::Cell(at) if at >= self.spec.total && self.spec.total > 0 && line_of(&self.lines, Spot::Cell(self.spec.total - 1)).is_some() => Spot::Cell(self.spec.total - 1),
                _ => first_spot(&self.lines),
            };
            if let Some((spot, _)) = self.here.as_mut().filter(|(spot, _)| *spot == self.at) {
                *spot = at;
            }
            self.at = at;
        }
        cx.notify();
    }

    fn widen(&mut self, width: Pixels, window: &Window, cx: &mut Context<Self>) {
        let theme = Theme::of(cx);
        let rem = window.rem_size();
        let gap = theme.space(self.spec.gap).to_pixels(rem);
        let is_poured = !self.falls() || (self.width == width && self.fall_gap == gap && !self.lines.is_empty());
        self.fall_gap = gap;
        self.width = width;
        if width <= px(0.0) {
            return;
        }
        let Columns::Least(least) = self.spec.columns else {
            if !is_poured {
                self.arrange(cx);
                notify_later(cx);
            }
            return;
        };
        let columns = if least.is_finite() && least > 0.0 {
            let pitch = (unit(least).to_pixels(rem) + gap).max(px(1.0));
            (((width + gap) / pitch).floor() as usize).clamp(1, MAX_COLUMNS)
        } else {
            1
        };
        if columns == self.columns && is_poured {
            return;
        }
        let top = self.lines.get(self.state.logical_scroll_top().item_ix).map(|line| match line {
            Line::Head(group) => Spot::Head(*group),
            Line::Cells(range) => Spot::Cell(range.start),
            Line::Band(cells) => Spot::Cell(cells.first().copied().unwrap_or_default()),
        });
        self.columns = columns;
        self.arrange(cx);
        self.state.reset(self.lines.len());
        if let Some(line) = top.and_then(|top| line_of(&self.lines, top)) {
            self.state.scroll_to(ListOffset { item_ix: line, offset_in_item: px(0.0) });
        }
        self.column = column_of(&self.lines, self.at).unwrap_or(0);
        notify_later(cx);
    }

    fn fold(&mut self, group: usize, cx: &mut Context<Self>) {
        let Some(id) = self.spec.groups.get(group).map(|group| group.id.clone()) else {
            return;
        };
        let open = self.closed.remove(&id);
        if !open {
            self.closed.insert(id.clone());
        }
        cx.emit(ListEvent::Fold { group: id, open });
        self.arrange(cx);
    }

    fn clicked(&self, id: &SharedString, window: &Window, cx: &mut App) -> Option<usize> {
        let at = self.held.fresh_place(id).filter(|at| line_of(&self.lines, Spot::Cell(*at)).is_some());
        if at.is_none() {
            crate::list::row_gone(window, cx);
        }
        at
    }

    fn act(&mut self, spot: Spot, how: How, cx: &mut Context<Self>) {
        self.at = spot;
        self.column = column_of(&self.lines, spot).unwrap_or(self.column);
        let at = match spot {
            Spot::Head(group) => return self.fold(group, cx),
            Spot::Cell(at) => at,
        };
        if how != How::Reach {
            self.picks.stand(at, &self.held);
        }
        cx.notify();
        let Some((id, presses)) = self.held.current(at).map(|row| (row.id.clone(), row.presses)) else {
            return;
        };
        if self.ways.many && (how != How::Plain || !presses) {
            self.choose_one(at, how, cx);
            return;
        }
        if self.spec.picks && self.picked.as_ref() != Some(&id) {
            self.picked = Some(id.clone());
            cx.emit(ListEvent::Pick { id: id.clone(), at });
        }
        if presses {
            cx.emit(ListEvent::Press { id, at });
        }
    }

    fn open_here(&mut self, cx: &mut Context<Self>) -> bool {
        let Spot::Cell(at) = self.at else {
            return false;
        };
        let Some(id) = self.held.current(at).filter(|row| row.doubles && !row.presses).map(|row| row.id.clone()) else {
            return false;
        };
        self.picks.stand(at, &self.held);
        if self.spec.picks && self.picked.as_ref() != Some(&id) {
            self.picked = Some(id.clone());
            cx.emit(ListEvent::Pick { id: id.clone(), at });
        }
        cx.emit(ListDone::Double(id));
        cx.notify();
        true
    }

    fn choose_one(&mut self, at: usize, how: How, cx: &mut Context<Self>) {
        let done = if how == How::Reach { self.picks.reach(at, &mut self.held, self.spec.total) } else { self.picks.toggle(at, &self.held) };
        self.tell_picks(done, cx);
        self.ask_later(cx);
    }

    fn tell_picks(&self, changed: bool, cx: &mut Context<Self>) {
        if changed {
            cx.emit(ListDone::Picks(self.picks.ids.clone()));
        }
        cx.notify();
    }

    pub fn steer(&mut self, stroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.cell_key(stroke, window, cx) {
            return true;
        }
        let held = stroke.modifiers;
        let key = stroke.key.as_str();
        if held.secondary(cx) && !held.shift && !held.alt && key == "a" && self.ways.many {
            let done = self.picks.span(0..self.spec.total, &mut self.held, self.spec.total);
            self.tell_picks(done, cx);
            self.ask_later(cx);
            return true;
        }
        if held.alt && !held.control && !held.platform && self.ways.sorts && !self.falls() && matches!(key, "up" | "down" | "left" | "right") {
            self.nudge(matches!(key, "down" | "right"), matches!(key, "up" | "down"), cx);
            return true;
        }
        if held.control || held.alt || held.platform || held.function || self.lines.is_empty() {
            return false;
        }
        if let Some(digit) = key.parse::<usize>().ok().filter(|digit| (1..=9).contains(digit) && !held.shift) {
            let Some(at) = self.ways.digits.map(|first| first + digit - 1).filter(|at| self.held.find(*at).is_some()) else {
                return false;
            };
            self.act(Spot::Cell(at), How::Plain, cx);
            return true;
        }
        let way = match (key, self.at) {
            ("left" | "right", Spot::Head(group)) => {
                if self.closed.contains(&self.spec.groups[group].id) == (key == "right") {
                    self.fold(group, cx);
                }
                return true;
            }
            ("left", _) => Way::Left,
            ("right", _) => Way::Right,
            ("up", _) => Way::Up(1),
            ("down", _) => Way::Down(1),
            ("pageup", _) => Way::Up(4),
            ("pagedown", _) => Way::Down(4),
            ("home", _) => Way::First,
            ("end", _) => Way::Last,
            ("escape", _) => {
                let any = !self.picks.ids.is_empty();
                let changed = self.picks.clear();
                self.tell_picks(changed, cx);
                return any;
            }
            ("space", _) if self.ways.peeks => {
                self.space_down(Theme::of(cx).motion.hold, cx);
                return true;
            }
            ("space", Spot::Cell(_)) if self.ways.many => {
                self.act(self.at, How::Toggle, cx);
                return true;
            }
            ("enter" | "space", _) => {
                if key != "enter" || !self.open_here(cx) {
                    self.act(self.at, How::Plain, cx);
                }
                return true;
            }
            _ => return false,
        };
        let next = match self.at {
            Spot::Cell(at) if self.falls() => Some(Spot::Cell(self.fall.step(at, way))),
            _ => step(&self.lines, self.at, way, self.column),
        };
        let Some(next) = next else {
            return true;
        };
        self.go(next, !matches!(way, Way::Up(_) | Way::Down(_)), cx);
        if let Spot::Cell(at) = next {
            if !held.shift {
                self.picks.stand(at, &self.held);
            } else if self.ways.many {
                self.choose_one(at, How::Reach, cx);
            }
        }
        true
    }

    fn cell(&mut self, at: usize, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme.colors;
        let tile = self.spec.look == Look::Tile;
        let falls = self.falls();
        let Some(row) = self.held.row(at).cloned() else {
            if falls {
                return div().size_full().rounded(theme.radius(Radius::Medium)).bg(colors.card).into_any_element();
            }
            let blank = div().w_full().min_w_0().flex().flex_col().gap(theme.space(Size::S)).p(theme.space(Size::S));
            return if tile { blank.items_center().child(bone(theme, 0.4, 24.0)).child(bone(theme, 0.7, 9.0)) } else { blank.child(bone(theme, 1.0, 64.0)).child(bone(theme, [0.7, 0.5, 0.6][at % 3], 9.0)) }.into_any_element();
        };
        let spot = Spot::Cell(at);
        let here = spot == self.at;
        let shown = here && self.keyboard;
        let picked = if self.ways.many { self.picks.ids.contains(&row.id) } else { self.picked.as_ref() == Some(&row.id) };
        let doubles = row.doubles;
        let acts = row.presses || doubles || self.spec.picks || self.ways.many;
        let name = row.name();
        let mut draw = |one: &Draw| one(window, cx);
        let lead = row.lead.as_ref().map(&mut draw);
        let meta: Vec<_> = row.meta.iter().map(&mut draw).collect();
        let extra = row.extra.as_ref().map(&mut draw);
        let trail: Vec<_> = row.trail.iter().map(&mut draw).collect();
        let buttons: Vec<_> = row.buttons.iter().map(&mut draw).collect();
        let digit = self.ways.digits.and_then(|first| at.checked_sub(first)).filter(|step| *step < 9).map(|step| Badge::new(BadgeKind::Key((step + 1).to_string().into())));
        let ground = over(colors.hover, over(colors.card, colors.base));
        let more = self.ways.menu.is_some().then(|| {
            let this = cx.entity().downgrade();
            let id = row.id.clone();
            Button::icon_only("cell-more", "ellipsis", format!("{} {name}", Word::Others.text(theme.lang))).size(Size::Xs).on_press(move |window, cx| {
                let point = window.mouse_position();
                let _ = this.update(cx, |this, cx| {
                    if let Some(at) = this.clicked(&id, window, cx) {
                        this.open_menu_at(at, point, window, cx);
                    }
                });
            })
        });
        let tick = self.ways.many.then(|| {
            let id = row.id.clone();
            let box_of = mark(picked, true, theme)
                .bg(if picked { colors.accent } else { ground })
                .id("tick")
                .role(Role::CheckBox)
                .aria_label(name.clone())
                .aria_toggled(Toggled::from(picked))
                .on_activate(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    if let Some(at) = this.clicked(&id, window, cx) {
                        let how = How::from(event.modifiers(), cx);
                        this.act(Spot::Cell(at), if how == How::Plain { How::Toggle } else { how }, cx);
                    }
                }));
            let place = div().absolute().top(theme.space(Size::M)).left(theme.space(Size::M)).child(box_of);
            if picked || shown || !self.picks.ids.is_empty() {
                place
            } else if window.is_a11y_active() {
                place.opacity(0.0).group_hover("cell", |style| style.opacity(1.0))
            } else {
                place.invisible().group_hover("cell", |style| style.visible())
            }
        });
        let corner = (!trail.is_empty() || digit.is_some()).then(|| div().absolute().top(theme.space(Size::M)).right(theme.space(Size::M)).flex().items_center().gap(theme.space(Size::Xs)).sized(theme, Size::S).children(trail).children(digit));
        let tools = (!buttons.is_empty() || more.is_some()).then(|| {
            let place = div().absolute().top(theme.space(Size::S)).right(theme.space(Size::S)).child(div().flex().items_center().gap(unit(2.0)).p(unit(2.0)).rounded(theme.radius(Radius::Medium)).bg(ground).children(buttons).children(more));
            if shown { place } else { place.invisible().group_hover("cell", |style| style.visible()) }
        });
        let field = self.field_of(&row.id);
        let still = field.is_none();
        let title = match field {
            Some(field) => Some(div().w_full().min_w_0().child(field)),
            None => (!name.is_empty() && !falls).then(|| div().max_w_full().min_w_0().child(Text::new("title", row.title.clone()).lines(if tile { 2 } else { 1 }).expands(false))),
        };
        let inside = div()
            .w_full()
            .min_w_0()
            .flex_1()
            .flex()
            .flex_col()
            .gap(theme.space(Size::Xs))
            .when(!falls, |made| made.p(theme.space(Size::S)))
            .when(falls, |made| made.overflow_hidden().rounded(theme.radius(Radius::Medium)))
            .when(tile, |made| made.items_center().justify_center().text_center().py(theme.space(Size::M)))
            .children(lead.map(|lead| div().when(!tile, |made| made.w_full()).when(falls, |made| made.h_full()).min_w_0().when(!falls, |made| made.pb(theme.space(Size::Xs))).child(lead)))
            .children(title)
            .when(!meta.is_empty() && !falls, |made| made.child(div().min_w_0().max_w_full().flex().flex_wrap().items_center().gap(theme.space(Size::S)).sized(theme, Size::S).text_color(colors.dim).children(meta).when(tile, |line| line.justify_center())))
            .children(extra.filter(|_| !falls).map(|extra| div().w_full().min_w_0().child(extra)));
        let side = self.side(at);
        let id = row.id.clone();
        div()
            .id(SharedString::from(format!("cell-{id}")))
            .group("cell")
            .role(Role::GridCell)
            .aria_label(name.clone())
            .aria_position_in_set(at + 1)
            .aria_size_of_set(self.spec.total)
            .when(self.spec.picks || self.ways.many, |made| made.aria_selected(picked))
            .when(here, |made| made.aria_active_descendant())
            .relative()
            .min_w_0()
            .when(falls, |made| made.size_full())
            .flex()
            .flex_col()
            .rounded(theme.radius(Radius::Medium))
            .when(self.carry.is_some_and(|carry| carry.from == at), |made| made.opacity(FADED))
            .ring_when(shown, theme)
            .when(tile, |made| made.bg(colors.card))
            .when(picked, |made| made.bg(theme.wash(Tone::Accent)))
            .chosen(picked, theme)
            .when_some(self.ways.file_target(&self.held, at, &row.id), |made, target| {
                made.on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
                    if this.ways.takes {
                        let visible = line_of(&this.lines, spot).is_some();
                        cx.emit(target.dropped(&this.ways, &this.held, visible, paths));
                    }
                }))
            })
            .when(still && (self.ways.sorts && !falls || self.ways.files.is_some()), |made| {
                let (carried, theme) = (Carried { list: cx.entity_id(), id: row.id.clone(), name }, Rc::clone(theme));
                let made = made.on_drag(carried, move |carried, grip, _, cx| Ghost::of(carried, grip, &theme, cx));
                match self.ways.files.clone() {
                    Some(files) => {
                        let about = self.about(at);
                        let list = cx.weak_entity();
                        made.external_drag_payload(move |_: &Carried, window, cx| {
                            let payload = outside(files(&about, window, cx))?;
                            let (list, rows) = (list.clone(), about.clone());
                            hand_over(payload, window, cx, move |cx| {
                                let _ = list.update(cx, |_, cx| cx.emit(ListDone::Dragged(rows.clone())));
                            })
                        })
                    }
                    None => made,
                }
            })
            .when(self.ways.menu.is_some(), |made| {
                let id = row.id.clone();
                made.on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if let Some(at) = this.clicked(&id, window, cx) {
                        this.open_menu_at(at, event.position, window, cx);
                    }
                }))
            })
            .child(inside)
            .children(corner)
            .children(tick)
            .children(tools)
            .children(side.map(|side| {
                let line = div().absolute().top_0().bottom_0().w(unit(2.0)).rounded_full().bg(colors.accent);
                if side == Side::Before { line.left(unit(-3.0)) } else { line.right(unit(-3.0)) }
            }))
            .when(acts && still, |made| {
                made.cursor_pointer().when(!picked, |made| made.hover(move |style| style.bg(colors.hover).edged(colors.edge_over))).on_activate(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    if let Some(at) = this.clicked(&id, window, cx) {
                        let how = How::from(event.modifiers(), cx);
                        match this.picks.tap(&id, event.click_count()) {
                            Tap::Double if doubles && how == How::Plain => cx.emit(ListDone::Double(id.clone())),
                            Tap::Spare if doubles && how == How::Plain => {}
                            _ => this.act(Spot::Cell(at), how, cx),
                        }
                    }
                }))
            })
            .into_any_element()
    }

    fn line(&mut self, line: usize, theme: &Rc<Theme>, sample: &Sample, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let gap = theme.space(self.spec.gap);
        let made = match self.lines.get(line).cloned() {
            Some(Line::Head(group)) => {
                let Group { id, title, count, .. } = self.spec.groups[group].clone();
                let here = self.at == Spot::Head(group);
                heading(&id, title, count.to_string().into(), !self.closed.contains(&id), theme)
                    .when(here, |made| made.aria_active_descendant())
                    .ring_when(here && self.keyboard, theme)
                    .when(self.lands_on(group), |made| made.bg(theme.wash(Tone::Accent)).chosen(true, theme))
                    .on_activate(cx.listener(move |this, _, _, cx| {
                        if let Some(group) = this.spec.groups.iter().position(|group| group.id == id) {
                            this.act(Spot::Head(group), How::Plain, cx);
                        }
                    }))
                    .into_any_element()
            }
            Some(Line::Cells(range)) => {
                let cells: Vec<_> = range.map(|at| sample.mark(at, self.cell(at, theme, window, cx))).collect();
                div().w_full().grid().grid_cols(u16::try_from(self.columns).unwrap_or(u16::MAX)).gap(gap).children(cells).into_any_element()
            }
            Some(Line::Band(cells)) => {
                let hanging = if line == self.fall_top { self.fall.hanging(line) } else { Vec::new() };
                let cells: Vec<_> = hanging.into_iter().chain(cells).map(|at| (at, sample.mark(at, self.cell(at, theme, window, cx)))).collect();
                return self.fall.band(line, cells);
            }
            None => div().into_any_element(),
        };
        div().w_full().pb(gap).child(made).into_any_element()
    }

    fn ask_later(&mut self, cx: &mut Context<Self>) {
        if self.held.lacks() && !std::mem::replace(&mut self.asking, true) {
            let this = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = this.update(cx, |this, cx| {
                    this.asking = false;
                    for range in this.held.wanted(this.spec.total) {
                        cx.emit(ListEvent::Need(range));
                    }
                });
            });
        }
    }
}

impl Render for Grid {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let inner = self.handle.contains_focused(window, cx);
        self.carry_on(window, cx);
        self.fall_top = self.state.logical_scroll_top().item_ix;
        if !inner {
            self.space_gone(cx);
        }
        self.keyboard = inner && window.last_input_was_keyboard();
        let (sample, finish) = self.tail.sample(self.source(), &self.state, cx);
        let whole = div().id(("grid", cx.entity_id())).role(Role::Grid).aria_label(self.spec.name.clone()).aria_size_of_set(self.spec.total).relative().w_full().min_w_0().when(self.ways.takes, |made| takes_files(made, &theme, cx.listener(|_, paths: &ExternalPaths, _, cx| cx.emit(ListDone::Files(paths.paths().to_vec())))));
        if self.spec.total == 0 && self.spec.groups.is_empty() {
            let empty = match &self.spec.empty {
                Some(empty) => empty(window, cx),
                None => Empty::new("empty", EmptyKind::Nothing, Word::Nothing.shared(theme.lang)).into_any_element(),
            };
            return whole.child(empty).child(finish);
        }
        let this = cx.entity().downgrade();
        let given = Rc::clone(&theme);
        let rows = gpui::list(self.state.clone(), move |line, window, cx| {
            this.update(cx, |this, cx| {
                let made = this.line(line, &given, &sample, window, cx);
                this.ask_later(cx);
                made
            })
            .unwrap_or_else(|_| div().into_any_element())
        });
        let this = cx.entity().downgrade();
        whole
            .map(|made| match self.spec.tallest {
                None => made.h_full().child(rows.size_full()),
                Some(tallest) => made.child(fitted(&self.state, rows, tallest, &self.tall)),
            })
            .child(finish)
            .child(watch_width(move |width, window, cx| {
                let _ = this.update(cx, |this, cx| this.widen(width, window, cx));
            }))
            .children(self.falls().then(|| {
                let this = cx.entity().downgrade();
                canvas(move |_, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        if this.state.logical_scroll_top().item_ix != this.fall_top {
                            notify_later(cx);
                        }
                    });
                }, |_, (), _, _| {}).absolute().size_0()
            }))
            .child(bar(&theme, &self.state, cx))
            .children(self.menu())
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                if this.is_renaming() {
                    cx.stop_propagation();
                    this.renamed(false, window, cx);
                }
            }))
            .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                if event.keystroke.key == "space" {
                    this.space_up(cx);
                }
            }))
            .when(self.ways.sorts, |made| made.on_drag_move(cx.listener(|this, event: &DragMoveEvent<Carried>, _, cx| this.carry_over(event, cx))).on_drop(cx.listener(|this, carried: &Carried, window, cx| this.carry_down(carried, window.mouse_position(), cx))))
            .track_focus(&self.handle.clone().tab_stop(lively(cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.handle.is_focused(window) && this.steer(&event.keystroke, window, cx) {
                    cx.stop_propagation();
                }
            }))
    }
}

#[cfg(test)]
mod tests;
