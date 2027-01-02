use std::time::Duration;

use gpui::{AppContext, Bounds, Context, Entity, Focusable, Keystroke, Pixels, Point, SharedString, Subscription, Task, Window};

use crate::{context_menu::{Menu, MenuPicked, asks_for_menu}, input::{Input, InputSent}, list::{ListDone, pick::How, row_acts::name_field}};

use super::{Grid, places::Spot};

struct Renaming {
    id: SharedString,
    input: Entity<Input>,
    old: SharedString,
    _heard: [Subscription; 2],
}

#[derive(Default)]
pub(super) struct Acts {
    menu: Option<(Entity<Menu>, Subscription)>,
    about: Vec<SharedString>,
    renaming: Option<Renaming>,
    peek: Peek,
}

#[derive(Default)]
enum Peek {
    #[default]
    Up,
    Down {
        _wait: Task<()>,
    },
    Showing(SharedString),
}

impl Grid {
    pub(super) fn about(&self, at: usize) -> Vec<SharedString> {
        let Some(row) = self.held.current(at) else {
            return Vec::new();
        };
        if self.ways.many && self.picks.ids.contains(&row.id) { self.picks.ids.clone() } else { vec![row.id.clone()] }
    }

    pub(super) fn menu(&self) -> Option<Entity<Menu>> {
        self.acts.menu.as_ref().map(|(menu, _)| menu.clone())
    }

    fn open_menu(&mut self, at: usize, place: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let about = self.about(at);
        let Some(made) = self.ways.menu.clone().filter(|_| !about.is_empty()) else {
            return;
        };
        self.at = Spot::Cell(at);
        let spec = made(&about, window, cx);
        self.acts.about = about;
        let menu = match &self.acts.menu {
            Some((menu, _)) => menu.clone(),
            None => {
                let menu = cx.new(Menu::new);
                let heard = cx.subscribe(&menu, |this, _, MenuPicked(item, _), cx| {
                    if this.acts.about.iter().all(|id| this.held.fresh_place(id).is_some()) {
                        cx.emit(ListDone::Menu { rows: this.acts.about.clone(), item: item.clone() });
                    }
                });
                self.acts.menu = Some((menu.clone(), heard));
                menu
            }
        };
        window.focus(&self.handle, cx);
        menu.update(cx, |menu, cx| menu.open(spec, place, window, cx));
        cx.notify();
    }

    pub(super) fn open_menu_at(&mut self, at: usize, point: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_menu(at, Bounds::new(point, gpui::Size::default()), window, cx);
    }

    pub(super) fn cell_key(&mut self, stroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Spot::Cell(at) = self.at else {
            return false;
        };
        if self.ways.renames && stroke.key == "f2" && !stroke.modifiers.modified() {
            if let Some(id) = self.held.current(at).map(|row| row.id.clone()) {
                self.rename(&id, window, cx);
            }
            return true;
        }
        let Some(made) = self.ways.menu.clone() else {
            return false;
        };
        if asks_for_menu(stroke) {
            if let Some(bounds) = self.cell_bounds(at) {
                self.open_menu(at, bounds, window, cx);
            }
            return true;
        }
        if !stroke.modifiers.modified() && self.ways.digits.is_some() && matches!(stroke.key.as_bytes(), [b'0'..=b'9']) {
            return false;
        }
        let about = self.about(at);
        if about.is_empty() {
            return false;
        }
        let Some(item) = made(&about, window, cx).meant(stroke) else {
            return false;
        };
        cx.emit(ListDone::Menu { rows: about, item });
        true
    }

    pub fn rename(&mut self, id: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if self.acts.renaming.as_ref().is_some_and(|renaming| renaming.id == *id) {
            return;
        }
        if self.held.place(id).and_then(|at| self.held.current(at)).is_none() {
            return;
        }
        self.renamed(true, window, cx);
        let Some(old) = self.held.place(id).and_then(|at| self.held.current(at)).map(crate::list::Row::name) else {
            return;
        };
        let input = name_field(&old, window, cx);
        let field = input.focus_handle(cx);
        let heard = [
            cx.subscribe_in(&input, window, |this, _, event: &InputSent, window, cx| {
                if matches!(event, InputSent::Entered(_)) {
                    this.renamed(true, window, cx);
                }
            }),
            cx.on_blur(&field, window, |this, window, cx| this.renamed(true, window, cx)),
        ];
        self.measure(id);
        self.acts.renaming = Some(Renaming { id: id.clone(), input, old, _heard: heard });
        cx.notify();
    }

    pub(super) fn renamed(&mut self, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(renaming) = self.acts.renaming.take() else {
            return;
        };
        if renaming.input.focus_handle(cx).is_focused(window) || crate::shortcut::on_floor(window, cx) {
            window.focus(&self.handle, cx);
        }
        self.measure(&renaming.id);
        let name = SharedString::from(renaming.input.read(cx).text(cx).trim().to_owned());
        if keep && !name.is_empty() && name != renaming.old {
            cx.emit(ListDone::Rename { id: renaming.id, name });
        }
        cx.notify();
    }

    pub(super) fn is_renaming(&self) -> bool {
        self.acts.renaming.is_some()
    }

    pub(super) fn field_of(&self, id: &SharedString) -> Option<Entity<Input>> {
        self.acts.renaming.as_ref().filter(|renaming| renaming.id == *id).map(|renaming| renaming.input.clone())
    }

    fn measure(&self, id: &SharedString) {
        if let Some(line) = self.held.place(id).and_then(|at| super::line_of(&self.lines, Spot::Cell(at))) {
            self.state.remeasure_items(line..line + 1);
        }
    }

    fn cell_bounds(&self, at: usize) -> Option<Bounds<Pixels>> {
        let line = super::line_of(&self.lines, Spot::Cell(at))?;
        let column = super::column_of(&self.lines, Spot::Cell(at))?;
        let mut bounds = self.state.bounds_for_item(line)?;
        bounds.size.width /= self.columns as f32;
        bounds.origin.x += bounds.size.width * column as f32;
        Some(bounds)
    }

    pub(super) fn space_down(&mut self, wait: Duration, cx: &mut Context<Self>) {
        if !matches!(self.acts.peek, Peek::Up) {
            return;
        }
        self.acts.peek = Peek::Down {
            _wait: cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |this, cx| {
                    let id = if let Spot::Cell(at) = this.at { this.held.find(at).map(|row| row.id.clone()) } else { None };
                    if let Some(id) = id {
                        this.acts.peek = Peek::Showing(id.clone());
                        cx.emit(ListDone::Peek { id, on: true });
                    }
                });
            }),
        };
    }

    pub(super) fn space_up(&mut self, cx: &mut Context<Self>) {
        match std::mem::take(&mut self.acts.peek) {
            Peek::Up => {}
            Peek::Down { .. } => self.act(self.at, if self.ways.many { How::Toggle } else { How::Plain }, cx),
            Peek::Showing(id) => cx.emit(ListDone::Peek { id, on: false }),
        }
    }

    pub(super) fn space_gone(&mut self, cx: &mut Context<Self>) {
        if let Peek::Showing(id) = std::mem::take(&mut self.acts.peek) {
            cx.emit(ListDone::Peek { id, on: false });
        }
    }
}
