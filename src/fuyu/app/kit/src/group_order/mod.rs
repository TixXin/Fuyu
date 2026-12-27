mod drag;
mod landing;
mod menu;
mod paint;
mod roam;
mod trays;

use std::{collections::{HashMap, HashSet}, rc::Rc};

use gpui::{App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent, Keystroke, MouseButton, ParentElement, Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder};

use crate::{
    Choose, Draw, Lang, Opt, Size, Theme, Word,
    context_menu::{Menu, MenuPicked, asks_for_menu},
    list::{Group, ListDone, Row, rows::{Gap, Held, home, resettle, span}},
    places::Places,
    popup::{notify_later, watch_width},
    theme::lively,
    unit,
};

use drag::{Drag, Layout};
use landing::Flash;
use trays::Piece;
pub use landing::{Landing, Landings, OrderHint};
pub use trays::{Tray, TrayKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement {
    pub id: SharedString,
    pub group: SharedString,
    pub before: Option<SharedString>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrderEvent {
    Preview(Placement),
    Cancel(Placement),
    Confirm(Placement),
}

#[derive(Default)]
pub struct OrderSpec {
    pub name: SharedString,
    pub sources: HashMap<SharedString, SharedString>,
    pub notes: HashMap<SharedString, SharedString>,
    pub locked: HashSet<SharedString>,
    pub loose: HashSet<SharedString>,
    pub disabled: bool,
    pub empty_reason: SharedString,
    pub next: Option<Draw>,
    pub scroll: Option<ScrollHandle>,
    pub actions: Vec<Opt>,
    pub on_action: Option<Choose<(SharedString, SharedString)>>,
    groups: Vec<Group>,
    trays: Vec<Tray>,
    rows: Held,
    total: usize,
}

impl OrderSpec {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self { name: name.into(), ..Self::default() }
    }

    pub fn group(mut self, id: impl Into<SharedString>, title: impl Into<SharedString>, rows: Vec<Row>) -> Self {
        let count = rows.len();
        self.groups.push(Group { id: id.into(), title: title.into(), count, collapsed: false });
        self.rows.put(self.total, rows, self.total + count);
        self.total += count;
        self
    }

    fn range(&self, group: usize) -> std::ops::Range<usize> {
        span(&self.groups, self.total, Some(group))
    }

    fn editable(&self, id: &SharedString) -> bool {
        !self.disabled && !self.locked.contains(id) && self.rows.place(id).is_some()
    }

    fn same_order(&self, other: &Self) -> bool {
        self.groups.iter().map(|g| (&g.id, g.count)).eq(other.groups.iter().map(|g| (&g.id, g.count)))
            && (0..self.total).all(|at| self.rows.find(at).map(|row| &row.id) == other.rows.find(at).map(|row| &row.id))
    }

    fn label(&self, row: &Row) -> SharedString {
        let name = row.name();
        match self.sources.get(&row.id).filter(|source| !source.is_empty()) {
            Some(source) => format!("{name} · {source}").into(),
            None => name,
        }
    }

    fn position(&self, cursor: &Cursor) -> Option<(usize, usize)> {
        match cursor {
            Cursor::Empty(id) => self.groups.iter().position(|g| g.id == *id && g.count == 0).map(|g| (g, 0)),
            Cursor::Row(id) => {
                let at = self.rows.place(id)?;
                let group = home(&self.groups, self.total, at)?;
                Some((group, at - self.range(group).start))
            }
        }
    }

    fn cursor(&self, group: usize, offset: usize) -> Option<Cursor> {
        let target = self.groups.get(group)?;
        if target.count == 0 {
            return Some(Cursor::Empty(target.id.clone()));
        }
        let row = self.rows.find(self.range(group).start + offset.min(target.count - 1))?;
        Some(Cursor::Row(row.id.clone()))
    }

    fn gap(&self, id: &SharedString, key: &str) -> Option<Gap> {
        let at = self.rows.place(id)?;
        let group = home(&self.groups, self.total, at)?;
        let range = self.range(group);
        match key {
            "up" if at > range.start => Some(Gap { group: Some(group), at: at - 1 }),
            "down" if at + 1 < range.end => Some(Gap { group: Some(group), at: at + 2 }),
            "left" if group > 0 => Some(self.end(group - 1)),
            "right" if group + 1 < self.groups.len() => Some(self.end(group + 1)),
            _ => None,
        }
    }

    fn end(&self, group: usize) -> Gap {
        Gap { group: Some(group), at: self.range(group).end }
    }

    fn placement(&self, id: &SharedString, gap: Gap) -> Option<Placement> {
        let group = gap.group?;
        if self.trays.get(group).is_some_and(|tray| tray.kind != TrayKind::Column) {
            return Some(Placement { id: id.clone(), group: self.groups[group].id.clone(), before: None });
        }
        let at = gap.at + usize::from(self.rows.place(id)? == gap.at && self.range(group).contains(&gap.at));
        let before = if at < self.range(group).end { Some(self.rows.find(at)?.id.clone()) } else { None };
        Some(Placement { id: id.clone(), group: self.groups[group].id.clone(), before })
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Cursor {
    Row(SharedString),
    Empty(SharedString),
}

pub struct GroupOrder {
    spec: OrderSpec,
    handle: FocusHandle,
    cursor: Option<Cursor>,
    menu: Entity<Menu>,
    about: Option<SharedString>,
    drag: Option<Drag>,
    across: bool,
    compact: bool,
    layout: Rc<Layout>,
    places: Places<Piece>,
    unfolded: bool,
    reveal: bool,
    landings: Landings,
    aimed: Option<SharedString>,
    flashes: Vec<Flash>,
    turns: u64,
}

impl EventEmitter<OrderEvent> for GroupOrder {}

impl EventEmitter<OrderHint> for GroupOrder {}

impl Focusable for GroupOrder {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.handle.clone()
    }
}

impl GroupOrder {
    pub fn new(spec: OrderSpec, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let handle = cx.focus_handle();
        cx.on_blur(&handle, window, |this, window, cx| this.cancel(window, cx)).detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.cancel(window, cx);
            }
        }).detach();
        let menu = cx.new(Menu::new);
        cx.subscribe_in(&menu, window, |this, _, MenuPicked(key, _), window, cx| {
            this.picked(key, window, cx);
        }).detach();
        let cursor = spec.cursor(0, 0);
        Self {
            spec, handle, cursor, menu, about: None, drag: None, across: false, compact: false, layout: Rc::default(), places: Places::default(), unfolded: false, reveal: false,
            landings: Landings::default(), aimed: None, flashes: Vec::new(), turns: 0,
        }
    }

    pub fn respec(&mut self, spec: OrderSpec, window: &mut Window, cx: &mut Context<Self>) {
        let changed = !self.spec.same_order(&spec);
        if self.drag.as_ref().is_some_and(|drag| changed || !spec.editable(&drag.origin.id)) {
            self.cancel(window, cx);
        }
        if self.menu.read(cx).is_open() && let Some(id) = &self.about
            && (changed || !spec.editable(id) || self.spec.actions != spec.actions || self.spec.on_action.is_some() != spec.on_action.is_some())
        {
            self.menu.update(cx, |menu, cx| menu.close(window, cx));
            self.about = None;
        }
        if let Some(cursor) = &self.cursor && spec.position(cursor).is_none() {
            let (group, offset) = self.spec.position(cursor).unwrap_or_default();
            self.cursor = spec.cursor(group, offset);
        }
        if self.cursor.is_none() {
            self.cursor = spec.cursor(0, 0);
        }
        self.spec = spec;
        cx.notify();
    }

    fn confirm(&mut self, id: &SharedString, gap: Gap, cx: &mut Context<Self>) -> bool {
        if !self.spec.editable(id) {
            return false;
        }
        let Some(from) = self.spec.rows.place(id) else { return false };
        let Some((ListDone::Move { id, group, before }, _)) = resettle(&mut self.spec.rows, &mut self.spec.groups, self.spec.total, from, gap) else {
            return false;
        };
        self.cursor = Some(Cursor::Row(id.clone()));
        self.reveal = true;
        cx.emit(OrderEvent::Confirm(Placement { id, group, before }));
        cx.notify();
        true
    }

    fn browse(&self, key: &str) -> Option<Cursor> {
        let (group, offset) = self.spec.position(self.cursor.as_ref()?)?;
        let groups = &self.spec.groups;
        match key {
            _ if !self.spec.trays.is_empty() => self.roam(key),
            "home" => self.spec.cursor(0, 0),
            "end" => self.spec.cursor(groups.len() - 1, usize::MAX),
            "left" => self.spec.cursor(group.checked_sub(1)?, offset),
            "right" => self.spec.cursor(group + 1, offset),
            "up" if offset > 0 => self.spec.cursor(group, offset - 1),
            "down" if offset + 1 < groups[group].count => self.spec.cursor(group, offset + 1),
            "up" if !self.across => self.spec.cursor(group.checked_sub(1)?, usize::MAX),
            "down" if !self.across => self.spec.cursor(group + 1, 0),
            _ => None,
        }
    }

    fn key(&mut self, stroke: &Keystroke, lang: Lang, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.handle.is_focused(window) || self.spec.disabled || self.spec.total == 0 {
            return false;
        }
        let (held, key) = (stroke.modifiers, stroke.key.as_str());
        if held.platform || held.control || held.function {
            return false;
        }
        if self.drag.is_some() {
            if key == "escape" && !held.modified() {
                self.cancel(window, cx);
                return true;
            }
            return false;
        }
        if !held.modified() && matches!(key, "space" | "delete" | "backspace") && self.quick_key(key == "space", window, cx) {
            return true;
        }
        if (asks_for_menu(stroke) || (!held.modified() && matches!(key, "enter" | "space")))
            && let Some(Cursor::Row(id)) = self.cursor.clone()
        {
            return self.open_menu(id, lang, window, cx);
        }
        if held.shift {
            return false;
        }
        if held.alt {
            if let Some(Cursor::Row(id)) = self.cursor.clone() && let Some(gap) = self.next_gap(&id, key) {
                return self.confirm(&id, gap, cx);
            }
            return false;
        }
        if let Some(cursor) = self.browse(key) {
            self.cursor = Some(cursor);
            self.reveal = true;
            cx.notify();
            return true;
        }
        false
    }
}

impl Render for GroupOrder {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let lang = theme.lang;
        let mut root = div().id(("group-order", cx.entity_id())).relative().w_full().min_w_0().flex_none();
        if self.spec.total == 0 {
            let reason = if self.spec.empty_reason.is_empty() { Word::Nothing.shared(lang) } else { self.spec.empty_reason.clone() };
            let next = self.spec.next.as_ref().filter(|_| !self.spec.disabled).map(|draw| draw(window, cx));
            return root.flex().flex_col().items_center().gap(theme.space(Size::M)).py(theme.space(Size::Xl))
                .child(div().id("reason").role(Role::Status).aria_label(reason.clone()).text_color(theme.colors.dim).child(reason))
                .children(next);
        }
        if self.drag.is_some() {
            if cx.has_active_drag() && self.handle.is_focused(window) {
                cx.defer_in(window, Self::follow);
            } else {
                self.cancel(window, cx);
            }
        }
        self.settle_flashes(window, cx);
        self.layout = Rc::new(Layout::new(&self.spec));
        let in_trays = !self.spec.trays.is_empty();
        let count = if in_trays { self.spec.columns() } else { self.spec.groups.len() } as f32;
        let least = if in_trays { 158.0 } else { 180.0 } * theme.font_scale;
        let limit = unit(count * least + (count - 1.0) * 16.0);
        let this = cx.weak_entity();
        let width = watch_width(move |width, window, cx| {
            let across = width >= limit.to_pixels(window.rem_size());
            let compact = width < unit(least).to_pixels(window.rem_size());
            let _ = this.update(cx, |this, cx| {
                if (this.across, this.compact) != (across, compact) {
                    this.across = across;
                    this.compact = compact;
                    this.places.rest();
                    notify_later(cx);
                }
            });
        });
        root = root.role(Role::List)
            .aria_label(self.spec.name.clone())
            .aria_disabled(self.spec.disabled)
            .when(!self.spec.disabled, |made| made.track_focus(&self.handle.clone().tab_index(0).tab_stop(lively(cx))))
            .flex().gap(theme.space(Size::Xl))
            .when(!self.across, |made| made.flex_col())
            .child(width)
            .child(self.watch(cx))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if this.key(&event.keystroke, lang, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_drag_move(cx.listener(Self::drag_over))
            .capture_any_mouse_up(cx.listener(|this, event: &gpui::MouseUpEvent, window, cx| {
                if event.button != MouseButton::Left {
                    this.cancel(window, cx);
                }
            }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, window, cx| this.drop_out(window, cx)))
            .on_drop(cx.listener(Self::drop_here));
        if in_trays {
            root = root.child(self.trays(&theme, window, cx));
        } else {
            for group in 0..self.spec.groups.len() {
                root = root.child(self.lane(group, &theme, window, cx));
            }
        }
        self.reveal = false;
        root.child(div().absolute().size_0().child(self.menu.clone()))
    }
}

#[cfg(test)]
mod tests;
