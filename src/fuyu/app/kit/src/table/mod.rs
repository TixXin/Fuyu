mod cells;

use std::{collections::HashMap, rc::Rc};

use gpui::{AnyElement, App, AppContext, ClickEvent, Context, Div, DragMoveEvent, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, Keystroke, ListAlignment, ListState, ParentElement, Pixels, Render, Role, ScrollHandle, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, point, prelude::FluentBuilder, px};

use crate::{reach::Reached, code::hold_sideways, control::{Cut, Draw, Edged, Lettered, Outlined, Ring, even_digits, ring_width}, fit::{Tall, fitted}, empty::{Empty, EmptyKind}, icon::Icon, popup::{notify_later, watch_width}, stack::bar, text::Text, theme::{lively, Radius, Size, Theme, Tone, unit}, words::Word};

pub use cells::{Cell, Column, Key, Line, Side, Sort, Width};
use cells::{order, starts_down, widths};

#[derive(Clone, Default)]
pub struct TableSpec {
    pub name: SharedString,
    pub columns: Vec<Column>,
    pub lines: Vec<Line>,
    pub total: Vec<Cell>,
    pub sort: Option<Sort>,
    pub picks: bool,
    pub tallest: Option<f32>,
    pub empty: Option<Draw>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TableEvent {
    Press(SharedString),
    Pick(SharedString),
    Sort(Sort),
    Width { column: SharedString, wide: Option<f32> },
}

pub struct Table {
    spec: TableSpec,
    order: Vec<usize>,
    set: HashMap<SharedString, f32>,
    pulled: Option<(f32, Pixels)>,
    room: Pixels,
    picked: Option<SharedString>,
    at: usize,
    state: ListState,
    tall: Tall,
    across: ScrollHandle,
    handle: FocusHandle,
    keyboard: bool,
}

impl EventEmitter<TableEvent> for Table {}

impl Focusable for Table {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.handle.clone()
    }
}

const SPARE: f32 = 200.0;
const LEAST: f32 = 36.0;
const STRIDE: f32 = 48.0;

#[derive(Clone)]
struct Pulled {
    table: gpui::EntityId,
    column: SharedString,
}

struct Unseen;

impl Render for Unseen {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn row_of(order: &[usize], lines: &[Line], id: &SharedString) -> Option<usize> {
    order.iter().position(|line| lines[*line].id == *id)
}

impl Table {
    pub fn new(spec: TableSpec, cx: &mut Context<Self>) -> Self {
        let order = order(&spec.columns, &spec.lines, spec.sort.as_ref());
        let state = ListState::new(order.len(), ListAlignment::Top, px(SPARE));
        Self { spec, order, set: HashMap::new(), pulled: None, room: px(0.0), picked: None, at: 0, state, tall: Tall::default(), across: ScrollHandle::new(), handle: cx.focus_handle(), keyboard: false }
    }

    pub fn respec(&mut self, spec: TableSpec, cx: &mut Context<Self>) {
        let here = self.here().map(|line| line.id.clone());
        let sort = self.spec.sort.take();
        self.spec = spec;
        self.spec.sort = self.spec.sort.take().or(sort);
        self.arrange(here, cx);
    }

    pub fn set_widths(&mut self, widths: HashMap<SharedString, f32>, cx: &mut Context<Self>) {
        self.set = widths;
        cx.notify();
    }

    pub fn pick(&mut self, id: Option<SharedString>, cx: &mut Context<Self>) {
        self.picked = id;
        cx.notify();
    }

    fn here(&self) -> Option<&Line> {
        self.spec.lines.get(*self.order.get(self.at)?)
    }

    fn arrange(&mut self, here: Option<SharedString>, cx: &mut Context<Self>) {
        self.order = order(&self.spec.columns, &self.spec.lines, self.spec.sort.as_ref());
        let (old, new) = (self.state.item_count(), self.order.len());
        if old != new {
            self.state.splice(new.min(old)..old, new.saturating_sub(old));
        }
        self.state.remeasure();
        self.at = here.and_then(|id| row_of(&self.order, &self.spec.lines, &id)).unwrap_or(self.at).min(new.saturating_sub(1));
        cx.notify();
    }

    fn sort(&mut self, column: &SharedString, cx: &mut Context<Self>) {
        let down = match &self.spec.sort {
            Some(sort) if sort.column == *column => !sort.down,
            _ => starts_down(&self.spec.columns, &self.spec.lines, column),
        };
        let sort = Sort { column: column.clone(), down };
        self.spec.sort = Some(sort.clone());
        let here = self.here().map(|line| line.id.clone()).filter(|_| self.at > 0);
        self.arrange(here, cx);
        cx.emit(TableEvent::Sort(sort));
    }

    fn act(&mut self, at: usize, cx: &mut Context<Self>) {
        self.at = at;
        let Some((id, presses)) = self.here().map(|line| (line.id.clone(), line.presses)) else {
            return;
        };
        if self.spec.picks && self.picked.as_ref() != Some(&id) {
            self.picked = Some(id.clone());
            cx.emit(TableEvent::Pick(id.clone()));
        }
        if presses {
            cx.emit(TableEvent::Press(id));
        }
        cx.notify();
    }

    fn press(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        if let Some(at) = row_of(&self.order, &self.spec.lines, id) {
            self.act(at, cx);
        }
    }

    pub fn steer(&mut self, stroke: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(last) = self.order.len().checked_sub(1).filter(|_| !stroke.modifiers.modified()) else {
            return false;
        };
        let next = match stroke.key.as_str() {
            "down" => (self.at + 1).min(last),
            "up" => self.at.saturating_sub(1),
            "pagedown" => (self.at + 10).min(last),
            "pageup" => self.at.saturating_sub(10),
            "home" => 0,
            "end" => last,
            "enter" | "space" => {
                self.act(self.at, cx);
                return true;
            }
            way @ ("left" | "right") => return self.slide(way == "right", cx),
            _ => return false,
        };
        self.at = next;
        self.state.scroll_to_reveal_item(next);
        cx.notify();
        true
    }

    fn slide(&self, right: bool, cx: &mut Context<Self>) -> bool {
        let (most, old) = (self.across.max_offset().x, self.across.offset());
        if most <= px(0.0) {
            return false;
        }
        let by = px(if right { -STRIDE } else { STRIDE });
        self.across.set_offset(point((old.x + by).clamp(-most, px(0.0)), old.y));
        cx.notify();
        true
    }

    fn pull(&mut self, event: &DragMoveEvent<Pulled>, scale: f32, cx: &mut Context<Self>) {
        let pulled = event.drag(cx).clone();
        let Some((wide, from)) = self.pulled.filter(|_| pulled.table == cx.entity_id()) else {
            return;
        };
        let Some(column) = self.spec.columns.iter().find(|column| column.id == pulled.column) else {
            return;
        };
        let wide = column.fit(wide + f32::from(event.event.position.x - from) / scale).max(LEAST);
        if self.set.insert(pulled.column.clone(), wide) != Some(wide) {
            cx.emit(TableEvent::Width { column: pulled.column, wide: Some(wide) });
            cx.notify();
        }
    }

    fn place(column: &Column, wide: f32, theme: &Theme) -> Div {
        div().relative().flex_none().w(unit(wide)).min_w_0().px(theme.space(Size::S)).flex().items_center().map(|made| match column.side {
            Side::Start => made.justify_start(),
            Side::Center => made.justify_center().text_center(),
            Side::End => made.justify_end().text_right().font_features(even_digits()),
        })
    }

    fn title(&self, at: usize, wide: f32, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let column = &self.spec.columns[at];
        let colors = theme.colors;
        let sorted = self.spec.sort.as_ref().filter(|sort| sort.column == column.id).map(|sort| sort.down);
        let id = column.id.clone();
        let name = match sorted {
            Some(down) => format!("{} {}", column.title, if down { Word::SortedDown } else { Word::SortedUp }.text(theme.lang)).into(),
            None => column.title.clone(),
        };
        let arrow = sorted.map(|down| Icon::new(if down { "arrow-down" } else { "arrow-up" }).size(Size::Xs).paint(Tone::Accent));
        let words = div().min_w_0().cut().child(column.title.clone());
        let edge = {
            let (pulled, reset) = (Pulled { table: cx.entity_id(), column: id.clone() }, id.clone());
            div()
                .id("edge")
                .group("edge")
                .absolute()
                .top_0()
                .bottom_0()
                .right(unit(-4.0))
                .w(unit(8.0))
                .flex()
                .justify_center()
                .cursor_col_resize()
                .child(div().h_full().w(unit(1.5)).group_hover("edge", move |style| style.bg(colors.line_strong)))
                .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.pulled = Some((wide, event.position.x));
                }))
                .on_activate(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    if event.click_count() == 2 && this.set.remove(&reset).is_some() {
                        cx.emit(TableEvent::Width { column: reset.clone(), wide: None });
                        cx.notify();
                    }
                }))
                .on_drag(pulled, |_, _, _, cx| cx.new(|_| Unseen))
        };
        Self::place(column, wide, theme)
            .id(SharedString::from(format!("title-{id}")))
            .role(Role::ColumnHeader)
            .aria_label(name)
            .py(theme.space(Size::Xs))
            .gap(theme.space(Size::Xs))
            .rounded(theme.radius(Radius::Small))
            .ring(theme)
            .when(column.sorts, |made| made.tab_index(0).tab_stop(lively(cx)).cursor_pointer().hover(move |style| style.text_color(colors.text)).on_activate(cx.listener(move |this, _, _, cx| this.sort(&id, cx))))
            .when(sorted.is_some(), |made| made.text_color(colors.text))
            .map(|made| if column.side == Side::End { made.children(arrow).child(words) } else { made.child(words).children(arrow) })
            .child(edge)
    }

    fn cells(&self, cells: &[Cell], wide: &[f32], theme: &Theme, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let blank = Cell::default();
        self.spec
            .columns
            .iter()
            .enumerate()
            .map(|(at, column)| {
                let cell = cells.get(at).unwrap_or(&blank);
                Self::place(column, wide[at], theme)
                    .id(("cell", at))
                    .role(Role::Cell)
                    .aria_label(cell.words.clone())
                    .py(theme.space(Size::S))
                    .child(match &cell.draw {
                        Some(draw) => draw(window, cx),
                        None => div().min_w_0().child(Text::new("words", cell.spans.clone()).lines(1)).into_any_element(),
                    })
                    .into_any_element()
            })
            .collect()
    }

    fn line(&self, at: usize, wide: &[f32], theme: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(line) = self.order.get(at).and_then(|line| self.spec.lines.get(*line)) else {
            return div().into_any_element();
        };
        let colors = theme.colors;
        let picked = self.picked.as_ref() == Some(&line.id);
        let here = at == self.at;
        let cells = self.cells(&line.cells, wide, theme, window, cx);
        let id = line.id.clone();
        div()
            .id(SharedString::from(format!("line-{}", line.id)))
            .role(Role::Row)
            .aria_label(line.cells.first().map(|cell| cell.words.clone()).unwrap_or_default())
            .aria_position_in_set(at + 1)
            .aria_size_of_set(self.order.len())
            .when(self.spec.picks, |made| made.aria_selected(picked))
            .when(here && self.handle.is_focused(window), |made| made.aria_active_descendant())
            .w_full()
            .flex()
            .items_center()
            .rounded(theme.radius(Radius::Small))
            .ring_when(here && self.keyboard, theme)
            .when(picked, |made| made.bg(theme.wash(Tone::Accent)))
            .chosen(picked, theme)
            .when(!picked, |made| made.hover(move |style| style.bg(colors.hover).edged(colors.edge_over)))
            .when(line.presses || self.spec.picks, |made| made.cursor_pointer().on_activate(cx.listener(move |this, _, _, cx| this.press(&id, cx))))
            .children(cells)
            .into_any_element()
    }
}

impl Render for Table {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        self.keyboard = self.handle.is_focused(window) && window.last_input_was_keyboard();
        let scale = window.rem_size() / px(16.0);
        let room = f32::from(self.room) / scale;
        let wide = Rc::new(widths(&self.spec.columns, |column| self.set.get(&column.id).copied(), room));
        let whole: f32 = wide.iter().sum::<f32>().max(room);
        let count = self.order.len();
        let head: Vec<_> = (0..self.spec.columns.len()).map(|at| self.title(at, wide[at], &theme, cx)).collect();
        let total = (!self.spec.total.is_empty()).then(|| {
            let cells = self.cells(&self.spec.total, &wide, &theme, window, cx);
            div().id("total").role(Role::Row).px(ring_width(&theme)).flex_none().w_full().flex().items_center().border_t_1().border_color(colors.line_strong).font_weight(FontWeight::MEDIUM).children(cells)
        });
        let this = cx.entity().downgrade();
        let (given, columns) = (Rc::clone(&theme), Rc::clone(&wide));
        let rows = gpui::list(self.state.clone(), move |at, window, cx| this.update(cx, |this, cx| this.line(at, &columns, &given, window, cx)).unwrap_or_else(|_| div().into_any_element()));
        let empty = (count == 0).then(|| match &self.spec.empty {
            Some(empty) => empty(window, cx),
            None => Empty::new("empty", EmptyKind::Nothing, Word::Nothing.shared(theme.lang)).into_any_element(),
        });
        let tallest = self.spec.tallest;
        let body = div()
            .flex()
            .flex_col()
            .w(unit(whole))
            .min_h_0()
            .map(|made| if tallest.is_none() { made.h_full() } else { made })
            .child(div().id("head").role(Role::Row).flex_none().w_full().flex().items_center().border_b_1().border_color(colors.line).sized(&theme, Size::S).font_weight(FontWeight::MEDIUM).text_color(colors.dim).children(head))
            .when(count > 0, |made| {
                made.child(match tallest {
                    None => div().flex_1().min_h_0().child(rows.size_full()),
                    Some(tallest) => fitted(&self.state, rows, tallest, &self.tall),
                })
            })
            .children(total);
        let this = cx.entity().downgrade();
        div()
            .id(("table", cx.entity_id()))
            .role(Role::Table)
            .aria_label(self.spec.name.clone())
            .aria_size_of_set(count)
            .relative()
            .w_full()
            .min_w_0()
            .when(tallest.is_none(), |made| made.h_full())
            .child(watch_width(move |width, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    if this.room != width {
                        this.room = width;
                        notify_later(cx);
                    }
                });
            }))
            .when(self.room > px(0.0), |made| {
                made.child(div().id("across").w_full().when(tallest.is_none(), |made| made.h_full()).overflow_x_scroll().restrict_scroll_to_axis().track_scroll(&self.across).on_scroll(hold_sideways(self.across.clone())).child(body))
            })
            .children(empty)
            .child(bar(&theme, &self.state, cx))
            .on_drag_move(cx.listener(move |this, event: &DragMoveEvent<Pulled>, _, cx| this.pull(event, scale, cx)))
            .capture_any_mouse_up(cx.listener(|this, _, _, _| this.pulled = None))
            .on_mouse_up_out(gpui::MouseButton::Left, cx.listener(|this, _, _, _| this.pulled = None))
            .track_focus(&self.handle.clone().tab_stop(lively(cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.handle.is_focused(window) && this.steer(&event.keystroke, cx) {
                    cx.stop_propagation();
                }
            }))
    }
}

#[cfg(test)]
mod tests;
