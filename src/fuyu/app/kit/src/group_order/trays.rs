use std::rc::Rc;

use gpui::{AnyElement, AppContext, BorderStyle, Bounds, Context, Div, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Pixels, Point, Render, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, quad, transparent_black};

use crate::{reach::Reached, 
    Draw, Lang, Opt, Radius, Size, Theme, Tone,
    control::{Cut, FADED, Lettered, Ring, Tip, by_keyboard, frame, plain_key},
    icon::Icon,
    list::{Row, carry::Carried},
    popup::watch_bounds,
    theme::lively,
    unit,
};

use super::{Cursor, GroupOrder, OrderSpec, drag::Moving, landing::Lit, paint::reveal};

const APART: f32 = 6.0;
const ROUND: f32 = 22.0;
const WIDEST: f32 = 260.0;
const FOLDED: usize = 14;
const NOTE_MOST: f32 = 110.0;
const LOOSE: f32 = 0.8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrayKind {
    #[default]
    Column,
    Line,
    Store,
}

#[derive(Clone, Debug, Default)]
pub struct Tray {
    pub kind: TrayKind,
    pub empty: SharedString,
    pub send: Opt,
    pub quick: Option<Opt>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Piece {
    Pill(SharedString),
    Hole,
    Head(usize),
    Rule(usize),
    More(usize),
    Card,
    Lit,
}

fn dressed(theme: &Theme, first: Option<AnyElement>, lead: Option<AnyElement>, name: SharedString, note: Option<SharedString>) -> Div {
    div()
        .h(theme.control_height(Size::L))
        .max_w(unit(WIDEST))
        .min_w_0()
        .flex_initial()
        .flex()
        .items_center()
        .gap(unit(7.0))
        .map(|made| if first.is_some() { made.pl(unit(5.0)).pr(unit(13.0)) } else { made.pl(unit(12.0)).pr(unit(5.0)) })
        .rounded_full()
        .shadow(theme.glass_edge())
        .children(first)
        .children(lead.map(|lead| div().flex_none().child(lead)))
        .child(div().min_w_0().cut().sized(theme, Size::M).child(name))
        .children(note.map(|note| {
            div().flex_none().max_w(unit(NOTE_MOST)).cut().sized(theme, Size::Xs).text_color(theme.colors.dim).child(note)
        }))
}

pub(super) struct Lifted {
    theme: Rc<Theme>,
    lead: Option<Draw>,
    name: SharedString,
    note: Option<SharedString>,
    adds: bool,
}

impl Render for Lifted {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let lead = self.lead.as_ref().map(|draw| draw(window, cx));
        let round = Icon::new(if self.adds { "plus" } else { "minus" }).size(Size::Xs).paint(Tone::Dim);
        let round = div().flex_none().size(unit(ROUND)).flex().items_center().justify_center().child(round).into_any_element();
        let (first, last) = if self.adds { (Some(round), None) } else { (None, Some(round)) };
        let pill = dressed(theme, first, lead, self.name.clone(), self.note.clone())
            .bg(theme.colors.popup)
            .border_1()
            .border_color(theme.colors.line_strong)
            .shadow_lg();
        frame(theme).child(pill.children(last))
    }
}

fn rule(bounds: Bounds<Pixels>, color: gpui::Hsla, window: &mut Window) {
    window.paint_quad(gpui::fill(bounds, color));
}

impl OrderSpec {
    pub fn tray(mut self, id: impl Into<SharedString>, title: impl Into<SharedString>, rows: Vec<Row>, tray: Tray) -> Self {
        self.trays.push(tray);
        self.group(id, title, rows)
    }

    pub(super) fn is_column(&self, group: usize) -> bool {
        self.trays.get(group).is_some_and(|tray| tray.kind == TrayKind::Column)
    }

    pub(super) fn columns(&self) -> usize {
        self.trays.iter().filter(|tray| tray.kind == TrayKind::Column).count()
    }
}

impl GroupOrder {
    pub(super) fn seen(&self, group: usize) -> std::ops::Range<usize> {
        let range = self.spec.range(group);
        let is_store = self.spec.trays.get(group).is_some_and(|tray| tray.kind == TrayKind::Store);
        if is_store && range.len() > FOLDED + 1 && !self.unfolded { range.start..range.start + FOLDED } else { range }
    }

    pub(super) fn trays(&self, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (card, radius) = (theme.colors.card, theme.radius(Radius::Large));
        let back = self.places.backs(Piece::Card, move |bounds, window| {
            let radius = radius.to_pixels(window.rem_size());
            window.paint_quad(quad(bounds, radius, card, px(0.0), transparent_black(), BorderStyle::Solid));
        });
        let mut columns = div().relative().w_full().flex().when(!self.across, |made| made.flex_col());
        let mut rest = Vec::new();
        for group in 0..self.spec.groups.len() {
            if self.spec.is_column(group) {
                columns = columns.child(self.a_tray(group, theme, window, cx));
            } else {
                rest.push(self.a_tray(group, theme, window, cx));
            }
        }
        div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .child(self.places.ground().absolute().inset_0())
            .child(back.absolute().inset_0())
            .child(columns)
            .children(rest)
            .into_any_element()
    }

    fn a_tray(&self, group: usize, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let column = &self.spec.groups[group];
        let tray = &self.spec.trays[group];
        let colors = theme.colors;
        let stands = tray.kind == TrayKind::Column && self.across;
        let stacked = stands || tray.kind == TrayKind::Store;
        let layout = Rc::clone(&self.layout);
        let drag = self.drag.as_ref();
        let aimed = drag.and_then(|drag| drag.gap).and_then(|gap| gap.group) == Some(group);
        let (wash, rim) = (theme.wash(Tone::Accent), colors.accent.opacity(0.55));
        let lit = aimed.then(|| {
            let round = theme.radius(Radius::Medium);
            let back = self.places.backs(Piece::Lit, move |bounds, window| {
                let round = round.to_pixels(window.rem_size());
                window.paint_quad(quad(bounds, round, wash, px(1.0), rim, BorderStyle::Solid));
            });
            back.absolute().inset(unit(4.0))
        });
        let line = colors.line;
        let edge = (group > 0).then(|| {
            let back = self.places.backs(Piece::Rule(group), move |bounds, window| rule(bounds, line, window)).absolute().top_0().left_0();
            if stands { back.bottom_0().w(px(1.0)) } else { back.right_0().h(px(1.0)) }
        });
        let mut pills = div().min_w_0().min_h(theme.control_height(Size::L)).flex().flex_wrap().items_center().gap(unit(APART));
        pills = if stacked { pills.w_full() } else { pills.flex_1() };
        let seen = self.seen(group);
        let hidden = self.spec.range(group).end - seen.end;
        let hole = drag.filter(|drag| match drag.gap.and_then(|gap| gap.group) {
            Some(aimed) => aimed == group,
            None => drag.origin.group == column.id,
        });
        let hole_at = hole.map(|drag| drag.gap.map_or(drag.from, |gap| gap.at));
        let mut drawn = 0;
        for at in seen.clone() {
            if hole_at == Some(at) {
                pills = pills.children(self.hole(theme));
                drawn += 1;
            }
            if drag.is_none_or(|drag| drag.from != at) {
                pills = pills.child(self.pill(group, at, theme, window, cx));
                drawn += 1;
            }
        }
        if hole_at.is_some_and(|at| at >= seen.end) {
            pills = pills.children(self.hole(theme));
            drawn += 1;
        }
        if hidden > 0 || (self.unfolded && tray.kind == TrayKind::Store && column.count > FOLDED + 1) {
            pills = pills.child(self.places.moves(Piece::More(group), self.fold(hidden, theme, cx)));
        }
        if drawn == 0 {
            pills = pills.child(self.nothing(group, theme, window, cx));
        }
        let head = self.places.moves(Piece::Head(group), self.head(group, stands, theme));
        div()
            .id(column.id.clone())
            .role(Role::Group)
            .aria_label(column.title.clone())
            .relative()
            .min_w_0()
            .flex()
            .map(|made| if stands { made.flex_1() } else { made.w_full() })
            .px(theme.space(Size::L))
            .map(|made| if stacked { made.flex_col().pt(unit(10.0)).pb(theme.space(Size::L)).gap(theme.space(Size::S)) } else { made.items_start().py(theme.space(Size::M)).gap(theme.space(Size::L)) })
            .child(watch_bounds(move |bounds, _| layout.lanes[group].set(bounds)))
            .children(edge)
            .children(lit)
            .child(head)
            .child(pills)
            .into_any_element()
    }

    fn head(&self, group: usize, stands: bool, theme: &Rc<Theme>) -> impl IntoElement + use<> {
        let column = &self.spec.groups[group];
        let count = self.count_now(group);
        let colors = theme.colors;
        let is_store = self.spec.trays[group].kind == TrayKind::Store;
        let marks = (self.spec.is_column(group) && self.spec.columns() > 1).then(|| {
            let count = self.spec.columns();
            div().flex_none().h(unit(12.0)).px(unit(3.0)).flex().items_center().gap(unit(2.0)).rounded_full().bg(colors.track)
                .children((0..count).map(move |at| div().h(unit(5.0)).w(unit(if at == group { 9.0 } else { 5.0 })).rounded_full().bg(if at == group { colors.accent } else { colors.faint })))
        });
        let tall = if stands || is_store { theme.control_height(Size::S) } else { theme.control_height(Size::L) };
        div()
            .id("heading")
            .role(Role::Heading)
            .aria_label(column.title.clone())
            .flex_none()
            .h(tall)
            .when(!(stands || is_store), |made| made.w(unit(100.0 * theme.font_scale)))
            .flex()
            .items_center()
            .gap(unit(7.0))
            .sized(theme, Size::S)
            .children(marks)
            .child(div().min_w_0().cut().font_weight(FontWeight::SEMIBOLD).child(column.title.clone()))
            .when(count > 0, |made| made.child(div().flex_none().text_color(colors.dim).child(count.to_string())))
    }

    fn count_now(&self, group: usize) -> usize {
        let count = self.spec.groups[group].count;
        let Some(drag) = &self.drag else { return count };
        let aimed = drag.gap.and_then(|gap| gap.group);
        let from = self.spec.range(group).contains(&drag.from);
        match (from, aimed) {
            (true, Some(to)) if to != group => count - 1,
            (false, Some(to)) if to == group => count + 1,
            _ => count,
        }
    }

    fn hole(&self, theme: &Theme) -> Option<AnyElement> {
        let wide = self.drag.as_ref()?.size.width;
        let hole = div()
            .flex_none()
            .w(wide)
            .h(theme.control_height(Size::L))
            .rounded_full()
            .border(px(1.5))
            .border_dashed()
            .border_color(theme.colors.line_strong);
        Some(self.places.moves(Piece::Hole, hole).into_any_element())
    }

    fn fold(&self, hidden: usize, theme: &Theme, cx: &Context<Self>) -> impl IntoElement + use<> {
        let label: SharedString = match (theme.lang, hidden) {
            (Lang::Zh, 0) => "收起".into(),
            (Lang::En, 0) => "Show fewer".into(),
            (Lang::Zh, count) => format!("还有 {count} 个").into(),
            (Lang::En, count) => format!("{count} more").into(),
        };
        let colors = theme.colors;
        div()
            .id("fold")
            .role(Role::Button)
            .aria_label(label.clone())
            .focusable()
            .tab_stop(lively(cx))
            .ring(theme)
            .h(theme.control_height(Size::L))
            .px(theme.space(Size::L))
            .flex()
            .items_center()
            .rounded_full()
            .cursor_pointer()
            .sized(theme, Size::S)
            .text_color(colors.dim)
            .hover(move |style| style.bg(colors.hover).text_color(colors.text))
            .capture_key_down(|event: &KeyDownEvent, window, cx| {
                if event.is_held && matches!(plain_key(event), Some("enter" | "space")) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .on_activate(cx.listener(|this, _, _, cx| {
                this.unfolded = !this.unfolded;
                cx.notify();
            }))
            .child(label)
    }

    fn nothing(&self, group: usize, theme: &Theme, window: &Window, cx: &Context<Self>) -> AnyElement {
        let column = &self.spec.groups[group];
        let cursor = Cursor::Empty(column.id.clone());
        let here = self.cursor.as_ref() == Some(&cursor);
        let label = self.spec.trays[group].empty.clone();
        let focused = here && by_keyboard(&self.handle, window);
        div()
            .id("empty")
            .role(Role::ListItem)
            .aria_label(format!("{} · {label}", column.title))
            .when(here && self.handle.is_focused(window), |made| made.aria_active_descendant())
            .relative()
            .h(theme.control_height(Size::L))
            .px(theme.space(Size::Xs))
            .flex()
            .items_center()
            .rounded(theme.radius(Radius::Small))
            .ring_when(focused, theme)
            .sized(theme, Size::S)
            .text_color(theme.colors.faint)
            .child(watch_bounds({
                let layout = Rc::clone(&self.layout);
                move |bounds, _| layout.empties[group].set(bounds)
            }))
            .child(label)
            .when(!self.spec.disabled, |made| made.on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| {
                this.cursor = Some(cursor.clone());
                window.focus(&this.handle, cx);
                cx.notify();
            })))
            .into_any_element()
    }

    fn quick_button(&self, id: &SharedString, name: &SharedString, quick: &Opt, adds: bool, theme: &Rc<Theme>, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = theme.colors;
        let label: SharedString = format!("{} · {name}", quick.label).into();
        let (id, act) = (id.clone(), quick.id.clone());
        let mark = Icon::new(quick.icon.clone().unwrap_or_else(|| "minus".into())).size(Size::Xs);
        div()
            .id("quick")
            .role(Role::Button)
            .aria_label(label)
            .flex_none()
            .size(unit(ROUND))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .map(|made| {
                if adds {
                    made.border(px(1.5)).border_color(colors.accent.opacity(0.6)).text_color(colors.accent)
                        .hover(move |style| style.bg(colors.accent).text_color(colors.on_accent))
                } else {
                    made.text_color(colors.dim).hover(move |style| style.bg(colors.press).text_color(colors.text))
                }
            })
            .active(|style| style.opacity(0.6))
            .tip(quick.label.clone(), theme)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_activate(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.act(id.clone(), act.clone(), window, cx);
            }))
            .child(mark)
    }

    pub(super) fn act(&mut self, id: SharedString, act: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if !self.spec.editable(&id) && (self.spec.disabled || !self.spec.loose.contains(&id)) {
            return;
        }
        self.cursor = Some(Cursor::Row(id.clone()));
        window.focus(&self.handle, cx);
        cx.notify();
        if let Some(choose) = self.spec.on_action.clone() {
            window.defer(cx, move |window, cx| choose((id, act), window, cx));
        }
    }

    fn pill(&self, group: usize, at: usize, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.spec.rows.find(at) else { return div().into_any_element() };
        let (id, lang, colors) = (row.id.clone(), theme.lang, theme.colors);
        let column = &self.spec.groups[group];
        let tray = &self.spec.trays[group];
        let about = self.spec.label(row);
        let here = self.cursor.as_ref() == Some(&Cursor::Row(id.clone()));
        let focused = here && by_keyboard(&self.handle, window) && self.drag.is_none();
        let disabled = !self.spec.editable(&id);
        let position = at - self.spec.range(group).start + 1;
        let where_now = match lang {
            Lang::Zh => format!("{about}，{}，第 {position} 项，共 {} 项", column.title, column.count),
            Lang::En => format!("{about}, {}, {position} of {}", column.title, column.count),
        };
        let note = self.spec.notes.get(&id).filter(|note| !note.is_empty()).cloned();
        let adds = tray.kind == TrayKind::Store && !disabled;
        let is_loose = !self.spec.disabled && tray.kind != TrayKind::Store && self.spec.loose.contains(&id);
        let lead = row.lead.as_ref().map(|draw| draw(window, cx));
        let quick = tray.quick.as_ref().filter(|_| (!disabled || is_loose) && self.spec.on_action.is_some()).map(|quick| self.quick_button(&id, &row.name(), quick, adds, theme, cx).into_any_element());
        let (first, last) = if adds { (quick, None) } else { (None, quick) };
        let flashed = self.glow_of(&Lit::Row(id.clone()), window, cx);
        let ring = (flashed > 0.0).then(|| {
            div().absolute().inset(px(-3.0)).rounded_full().border(px(2.0))
                .border_color(colors.accent.opacity(0.85 * flashed)).bg(theme.wash(Tone::Accent).opacity(flashed))
        });
        let mut pill = dressed(theme, first, lead, row.name(), note.clone())
            .id(SharedString::from(format!("pill-{id}")))
            .role(Role::ListItem)
            .aria_label(where_now)
            .aria_position_in_set(position)
            .aria_size_of_set(column.count)
            .aria_disabled(disabled)
            .when(here && self.handle.is_focused(window), |made| made.aria_active_descendant())
            .relative()
            .bg(theme.glass())
            .ring_when(focused, theme)
            .when(disabled && !is_loose, |made| made.pr(unit(12.0)))
            .when(disabled, |made| made.opacity(if theme.contrast { 1.0 } else if is_loose { LOOSE } else { FADED + 0.15 }).text_color(colors.dim))
            .children(last)
            .children(ring)
            .when(here && self.reveal, |made| made.child(reveal(self.spec.scroll.clone())));
        if self.drag.is_none() {
            pill = pill.tip(about.clone(), theme);
        }
        if !disabled {
            let this = cx.weak_entity();
            let moving = Moving(Carried { list: cx.entity_id(), id: id.clone(), name: row.name() });
            let (palette, lead, name) = (Rc::clone(theme), row.lead.clone(), row.name());
            let (picked, menu) = (id.clone(), id.clone());
            pill = pill
                .cursor_grab()
                .hover(move |style| style.bg(colors.hover))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| {
                    this.cursor = Some(Cursor::Row(picked.clone()));
                    window.focus(&this.handle, cx);
                    cx.notify();
                }))
                .on_mouse_down(MouseButton::Right, cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.open_menu(menu.clone(), lang, window, cx);
                }))
                .on_drag(moving, move |moving, _: Point<Pixels>, window, cx| {
                    let _ = this.update(cx, |this, cx| this.lift(moving, window, cx));
                    let (theme, lead, name, note) = (Rc::clone(&palette), lead.clone(), name.clone(), note.clone());
                    cx.new(|_| Lifted { theme, lead, name, note, adds })
                });
        }
        self.places.moves(Piece::Pill(id), pill).into_any_element()
    }
}
