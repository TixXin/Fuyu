use std::{collections::HashMap, rc::Rc};

use gpui::{
    AnyElement, App, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};

use super::{Control, Field, Form, Value, order::{Lifted, Shade}};
use crate::{
    Draw, Lang, Look, Size, Theme, Tone, Word, button::Button, control::{Cut, Lettered, Ring, plain_key},
    icon::Icon, popup::watch_bounds, theme::Radius, unit,
};

pub(super) fn normalize_records(spec: &mut super::FormSpec) {
    let mut counts: HashMap<SharedString, usize> = HashMap::new();
    for field in spec.sections.iter().flat_map(|s| &s.fields) {
        *counts.entry(field.key.clone()).or_default() += 1;
        for cell in field.cells() {
            *counts.entry(cell.key.clone()).or_default() += 1;
        }
    }
    for field in spec.sections.iter_mut().flat_map(|s| &mut s.fields) {
        let table = field.key.clone();
        let Control::Records { rows, .. } = &mut field.control else { continue };
        for row in rows {
            for cell in &mut row.cells {
                if !cell.key.contains(' ') || counts.get(&cell.key).copied().unwrap_or(0) > 1 {
                    cell.key = format!("record {table} {}:{} {}", row.id.len(), row.id, cell.key).into();
                }
            }
        }
    }
}

#[derive(Clone)]
pub struct Record {
    pub id: SharedString,
    pub name: SharedString,
    pub cells: Vec<Field>,
}

#[derive(Clone)]
pub enum RecordEdit {
    Add,
    Remove(SharedString),
    Move(SharedString, SharedString),
    Cell { id: SharedString, column: SharedString, value: Value },
    Reset,
}

pub enum FormAction {
    Record { key: SharedString, edit: RecordEdit },
    Secret { key: SharedString, replacement: Option<SharedString> },
    Browse { key: SharedString },
    Paths { key: SharedString, paths: Vec<SharedString> },
    Load { key: SharedString, request: Request },
    Run { key: SharedString },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub width: u32,
    pub height: u32,
    pub dark: bool,
    revision: u64,
    ticket: u64,
}

struct Loaded {
    request: Request,
    draw: Option<Draw>,
    pending: bool,
    leave: Option<Box<dyn FnOnce()>>,
}

const FRAME: u32 = 160;

impl Drop for Loaded {
    fn drop(&mut self) {
        if let Some(leave) = self.leave.take() { leave(); }
    }
}

#[derive(Default)]
pub(super) struct Blocks {
    loaded: HashMap<SharedString, Loaded>,
    collapsed: HashMap<SharedString, bool>,
    ticket: u64,
    moving: Option<(SharedString, SharedString, usize)>,
    landing: Option<Landing>,
}

struct Landing {
    key: SharedString,
    at: usize,
    count: usize,
}

impl Field {
    pub(super) fn cells(&self) -> impl Iterator<Item = &Field> {
        let rows = match &self.control {
            Control::Records { rows, .. } => rows.as_slice(),
            _ => &[],
        };
        rows.iter().flat_map(|row| &row.cells)
    }

    fn revision(&self) -> Option<u64> {
        if !self.blocked.is_empty() { return None; }
        match &self.control {
            Control::Embed { revision, .. } | Control::Refresh { revision, .. } => Some(*revision),
            _ => None,
        }
    }
}

impl Form {
    pub(super) fn prune_blocks(&mut self) {
        self.blocks.moving = None;
        let still = self.blocks.landing.as_ref().is_some_and(|landing| {
            matches!(self.field(&landing.key).map(|field| &field.control), Some(Control::Records { rows, .. }) if rows.len() != landing.count)
        });
        if !still {
            self.blocks.landing = None;
        }
        self.blocks.loaded.retain(|key, loaded| {
            self.spec.sections.iter().flat_map(|s| &s.fields).any(|f| {
                f.key == *key && f.revision() == Some(loaded.request.revision)
            })
        });
    }

    pub fn retry(&mut self, key: &str, cx: &mut Context<Self>) {
        self.blocks.loaded.remove(key);
        cx.notify();
    }

    pub fn finish_request(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(slot) = self.blocks.loaded.get_mut(key) {
            slot.pending = false;
            cx.notify();
        }
    }

    pub fn current(&self, key: &str, request: Request) -> bool {
        self.blocks.loaded.get(key).is_some_and(|slot| slot.request == request && slot.pending)
    }

    pub fn showing(&self, key: &str, request: Request) -> bool {
        self.blocks.loaded.get(key).is_some_and(|slot| slot.request == request && !slot.pending && slot.draw.is_some())
    }

    pub fn loaded(&mut self, key: &str, request: Request, draw: Option<Draw>, cx: &mut Context<Self>) {
        if let Some(slot) = self.blocks.loaded.get_mut(key) && slot.request == request {
            slot.pending = false;
            if draw.is_none() && let Some(leave) = slot.leave.take() { leave(); }
            slot.draw = draw;
            cx.notify();
        }
    }

    pub fn on_leave(&mut self, key: &str, request: Request, leave: impl FnOnce() + 'static) -> bool {
        if let Some(slot) = self.blocks.loaded.get_mut(key) && slot.request == request && slot.leave.is_none() {
            slot.leave = Some(Box::new(leave));
            return true;
        }
        false
    }

    pub fn redraw(&mut self, key: &SharedString, cx: &mut Context<Self>) {
        let Some(slot) = self.blocks.loaded.get_mut(key) else { return };
        self.blocks.ticket += 1;
        slot.request.ticket = self.blocks.ticket;
        slot.pending = true;
        Self::request(key.clone(), slot.request, cx);
    }

    fn load(&mut self, key: SharedString, width: u32, height: u32, dark: bool, cx: &mut Context<Self>) {
        let Some(revision) = self.field(&key).and_then(Field::revision) else { return };
        let mut request = Request { width, height, dark, revision, ticket: 0 };
        if let Some(slot) = self.blocks.loaded.get(&key) {
            request.ticket = slot.request.ticket;
            if slot.request == request { return; }
        }
        self.blocks.ticket += 1;
        request.ticket = self.blocks.ticket;
        self.blocks.loaded.insert(key.clone(), Loaded { request, draw: None, pending: true, leave: None });
        Self::request(key, request, cx);
    }

    fn request(key: SharedString, request: Request, cx: &mut Context<Self>) {
        cx.emit(FormAction::Load { key: key.clone(), request });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(10)).await;
            let _ = this.update(cx, |this, cx| {
                if this.current(&key, request) { this.loaded(&key, request, None, cx); }
            });
        }).detach();
    }

    pub(super) fn load_data(&mut self, field: &Field, cx: &mut Context<Self>) -> bool {
        self.load(field.key.clone(), 0, 0, false, cx);
        self.blocks.loaded.get(&field.key).is_some_and(|slot| slot.pending)
    }

    pub(super) fn retry_button(&self, field: &Field, theme: &Theme, cx: &Context<Self>) -> Button {
        let (this, key) = (cx.entity().downgrade(), field.key.clone());
        let label = match (&field.control, theme.lang) {
            (Control::Refresh { .. }, Lang::Zh) => "刷新",
            (Control::Refresh { .. }, Lang::En) => "Refresh",
            (_, Lang::Zh) => "重试",
            (_, Lang::En) => "Retry",
        };
        Button::new("retry", label)
            .when(matches!(field.control, Control::Refresh { .. }), |button| button.name(field.title.clone()))
            .disabled(!field.blocked.is_empty())
            .on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| this.retry(&key, cx));
            })
    }

    pub(super) fn embed(&self, field: &Field, height: Option<u32>, fallback: &SharedString, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (this, key) = (cx.entity().downgrade(), field.key.clone());
        let theme = Theme::of(cx);
        let dark = theme.look == Look::Dark;
        let slot = self.blocks.loaded.get(&key);
        let draw = slot.and_then(|slot| slot.draw.clone());
        let loading = field.blocked.is_empty() && slot.is_none_or(|slot| slot.pending);
        let grows = height.is_none() && draw.is_some();
        let contents = match draw {
            Some(draw) => draw(window, cx),
            None if loading => {
                let word = Word::Loading.shared(theme.lang);
                div().id("loading").role(Role::Status).aria_label(word.clone()).w_full().flex().items_center()
                    .text_color(theme.colors.dim).child(word).into_any_element()
            }
            None => div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::S))
                .child(div().flex_1().min_w_0().text_color(theme.colors.dim).child(fallback.clone()))
                .child(self.retry_button(field, &theme, cx).disabled(!field.blocked.is_empty()))
                .into_any_element(),
        };
        div().id("view").w_full().relative()
            .when(!grows, |view| view.h(unit(height.unwrap_or(FRAME) as f32)))
            .when(height.is_some(), |view| view.overflow_y_scroll())
            .child(contents)
            .child(watch_bounds(move |bounds, cx| {
                let width: f32 = bounds.size.width.into();
                let shown: f32 = bounds.size.height.into();
                let frame = height.map_or(FRAME, |_| shown.round() as u32);
                if width > 0.0 && frame > 0 {
                    let _ = this.update(cx, |this, cx| this.load(key, width.round() as u32, frame, dark, cx));
                }
            }))
            .into_any_element()
    }

    pub(super) fn group(&self, field: &Field, collapsed: bool, cx: &Context<Self>) -> AnyElement {
        let (this, key) = (cx.entity().downgrade(), field.key.clone());
        let closed = self.blocks.collapsed.get(&key).copied().unwrap_or(collapsed);
        Button::new("group", field.title.clone()).icon(if closed { "chevron-right" } else { "chevron-down" })
            .on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.blocks.collapsed.insert(key.clone(), !closed);
                    cx.notify();
                });
            }).into_any_element()
    }

    pub(super) fn visible_rows(&mut self, at: usize, indices: Vec<usize>, filtering: bool) -> Vec<Field> {
        let fields = &self.spec.sections[at].fields;
        let mut hidden = false;
        let mut visible = Vec::new();
        for i in indices {
            let field = &fields[i];
            if let Control::Group { collapsed } = field.control {
                let closed = self.blocks.collapsed.entry(field.key.clone()).or_insert(collapsed);
                if let Some(point) = &self.pointed && fields[i+1..].iter()
                    .take_while(|f| !matches!(f.control, Control::Group { .. }))
                    .any(|f| f.key == point.key) {
                    *closed = false;
                }
                hidden = *closed && !filtering;
            } else if hidden {
                self.blocks.loaded.remove(&field.key);
                continue;
            }
            visible.push(field.clone());
        }
        visible
    }

    pub fn cell_edit(&self, key: &str, value: &Value) -> Option<(SharedString, RecordEdit)> {
        for field in self.spec.sections.iter().flat_map(|s| &s.fields) {
            let Control::Records { rows, .. } = &field.control else { continue };
            for row in rows {
                if let Some(cell) = row.cells.iter().find(|cell| cell.key == key) {
                    let prefix = format!("record {} {}:{} ", field.key, row.id.len(), row.id);
                    let column = cell.key.strip_prefix(&prefix)
                        .or_else(|| cell.key.rsplit_once(' ').map(|(_, col)| col))
                        .unwrap_or(cell.key.as_str())
                        .to_owned()
                        .into();
                    return Some((field.key.clone(), RecordEdit::Cell { id: row.id.clone(), column, value: value.clone() }));
                }
            }
        }
        None
    }

    fn move_key(&mut self, lifted: &Lifted, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(field) = self.field(&lifted.key).filter(|f| f.blocked.is_empty()) else { return false };
        let Control::Records { rows, sortable: true, .. } = &field.control else { return false };
        let Some(from) = rows.iter().position(|row| row.id == lifted.id) else { return false };
        let moving = self.blocks.moving.as_ref().filter(|(list, row, _)| *list == lifted.key && *row == lifted.id);
        let next = match (moving, key) {
            (None, "space") => Some(from),
            (Some((_, _, at)), "up") => Some(at.saturating_sub(1)),
            (Some((_, _, at)), "down") => Some((at + 1).min(rows.len() - 1)),
            (Some(_), "escape") => None,
            (Some((_, _, to)), "space" | "enter") => {
                if from != *to && let Some(target) = rows.get(*to) {
                    cx.emit(FormAction::Record {
                        key: lifted.key.clone(),
                        edit: RecordEdit::Move(lifted.id.clone(), target.id.clone()),
                    });
                }
                None
            }
            _ => return false,
        };
        self.blocks.moving = next.map(|at| (lifted.key.clone(), lifted.id.clone(), at));
        cx.notify();
        true
    }

    fn grip(&self, field: &Field, row: &Record, theme: &Rc<Theme>, cx: &Context<Self>) -> AnyElement {
        let lifted = Lifted { form: cx.entity_id(), key: field.key.clone(), id: row.id.clone() };
        let (keys, name, shade) = (lifted.clone(), row.name.clone(), theme.clone());
        let this = cx.entity().downgrade();
        let label = match theme.lang { Lang::Zh => "空格拿起，上下移动，再按空格放下", Lang::En => "Space to pick up or drop, arrows to move" };
        let target = self.blocks.moving.as_ref().filter(|(list, id, _)| *list == field.key && *id == row.id);
        div().id("sort").role(Role::Button).aria_label(format!("{name} · {label}"))
            .tab_index(0).ring(theme).flex().items_center().p(theme.space(Size::Xs))
            .child(Icon::new("grip-vertical").size(Size::S).paint(Tone::Dim))
            .when_some(target, |made, (_, _, to)| made.child((to + 1).to_string()))
            .on_drag(lifted, move |_, _, _, cx| cx.new(|_| Shade(name.clone(), shade.clone())))
            .on_key_down(move |event, _, cx| {
                if let Some(key) = plain_key(event)
                    && this.update(cx, |this, cx| this.move_key(&keys, key, cx)).unwrap_or_default() {
                    cx.stop_propagation();
                }
            }).into_any_element()
    }

    fn land(&mut self, field: &Field, rows: &[Record], window: &mut Window, cx: &mut Context<Self>) {
        let Some(landing) = self.blocks.landing.take_if(|landing| landing.key == field.key && landing.count != rows.len()) else { return };
        let Some(row) = rows.get(landing.at.min(rows.len().saturating_sub(1))) else { return };
        let Some((input, _)) = row.cells.iter().find_map(|cell| self.inputs.get(&cell.key)) else { return };
        let input = input.clone();
        window.defer(cx, move |window, cx| input.update(cx, |input, cx| input.focus(window, cx)));
    }

    pub(super) fn records(&mut self, field: &Field, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Control::Records { rows, min, max, sortable, .. } = &field.control else { unreachable!() };
        let off = !field.blocked.is_empty();
        let this = cx.entity().downgrade();
        let (key, count) = (field.key.clone(), rows.len());
        let send = move |edit, at: Option<usize>, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                this.blocks.landing = at.map(|at| Landing { key: key.clone(), at, count });
                cx.emit(FormAction::Record { key: key.clone(), edit });
            });
        };
        let mut list = div().id("records").role(Role::List).aria_label(field.title.clone()).aria_size_of_set(rows.len()).flex().flex_col().gap(theme.space(Size::S));
        for (at, row) in rows.iter().enumerate() {
            let button = |id: &'static str, word: Word, icon: &'static str, edit: RecordEdit, disabled: bool| {
                let send = send.clone();
                Button::icon_only(id, icon, format!("{} {}", word.text(theme.lang), row.name))
                    .size(Size::Xs).disabled(off || disabled).on_press(move |window, cx| {
                        let leaves = matches!(edit, RecordEdit::Remove(_)) && window.last_input_was_keyboard();
                        send(edit.clone(), leaves.then_some(at), cx);
                    })
            };
            let step = |to: usize| RecordEdit::Move(row.id.clone(), rows.get(to).unwrap_or(row).id.clone());
            let grip = (*sortable && !off && rows.len() > 1).then(|| self.grip(field, row, theme, cx));
            let head = div().w_full().flex().items_center().gap(unit(2.0)).pl(theme.space(Size::M)).pr(unit(5.0)).py(unit(5.0)).children(grip)
                .child(div().flex_1().min_w_0().sized(theme, Size::S).text_color(theme.colors.dim).cut().child(row.name.clone()))
                .when(*sortable, |made| made
                    .child(button("up", Word::MoveUp, "chevron-up", step(at.saturating_sub(1)), at == 0))
                    .child(button("down", Word::MoveDown, "chevron-down", step(at+1), at+1 == rows.len())))
                .child(button("remove", Word::Remove, "x", RecordEdit::Remove(row.id.clone()), rows.len() <= *min));
            let cells: Vec<_> = row.cells.iter().map(|cell| self.row(cell, false, theme, window, cx)).collect();
            let (form, key, target) = (cx.entity_id(), field.key.clone(), row.id.clone());
            let (drop_at, change, accent) = (target.clone(), send.clone(), theme.colors.accent);
            let item = div().id(row.id.clone()).role(Role::ListItem).aria_label(row.name.clone())
                .aria_position_in_set(at + 1).aria_size_of_set(rows.len())
                .w_full().flex().flex_col().rounded(theme.radius(Radius::Medium)).border_1().border_color(theme.colors.line)
                .when(*sortable && !off, |made| made
                    .can_drop(move |dragged, _, _| dragged.downcast_ref::<Lifted>()
                        .is_some_and(|lifted| lifted.form == form && lifted.key == key && lifted.id != target))
                    .drag_over::<Lifted>(move |style, _, _, _| style.border_t_1().border_color(accent))
                    .on_drop(move |lifted: &Lifted, _, cx| change(RecordEdit::Move(lifted.id.clone(), drop_at.clone()), None, cx)))
                .child(head).children(cells);
            list = list.child(item);
        }
        let add = Word::Add.shared(theme.lang);
        list = list.child(Button::new("add", add.clone()).name(format!("{add} {}", field.title)).icon("plus").size(Size::S)
            .disabled(off || rows.len() >= *max).on_press(move |_, cx| send(RecordEdit::Add, Some(count), cx)));
        self.land(field, rows, window, cx);
        list.into_any_element()
    }
}
