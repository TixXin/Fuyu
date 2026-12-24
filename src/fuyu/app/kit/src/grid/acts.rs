use std::time::Duration;

use gpui::{AppContext, Bounds, Context, Entity, Keystroke, Pixels, Point, SharedString, Subscription, Task, Window};

use crate::{context_menu::{Menu, MenuPicked, asks_for_menu}, list::{ListDone, pick::How}};

use super::{Grid, places::Spot};

#[derive(Default)]
pub(super) struct Acts {
    menu: Option<(Entity<Menu>, Subscription)>,
    about: Vec<SharedString>,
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
        let Some(row) = self.held.find(at) else {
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
                let heard = cx.subscribe(&menu, |this, _, MenuPicked(item), cx| cx.emit(ListDone::Menu { rows: this.acts.about.clone(), item: item.clone() }));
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
        let (Spot::Cell(at), Some(made)) = (self.at, self.ways.menu.clone()) else {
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
