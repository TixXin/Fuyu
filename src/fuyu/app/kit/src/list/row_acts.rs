use std::{path::PathBuf, rc::Rc, time::Duration};

use gpui::{App, AppContext, Bounds, Context, Entity, Focusable, Keystroke, Pixels, Point, SharedString, Subscription, Task, Window};

use crate::{context_menu::{Menu, MenuPicked, MenuSpec, asks_for_menu}, input::{Input, InputSent, InputSpec, SendWhen}, theme::Theme, words::Word};

use super::{List, ListDone, pick::How, rows::Item};

pub type RowMenu = Rc<dyn Fn(&[SharedString], &mut Window, &mut App) -> MenuSpec>;
pub type RowFiles = Rc<dyn Fn(&[SharedString], &mut Window, &mut App) -> Vec<(PathBuf, bool)>>;

pub(super) struct Renaming {
    pub id: SharedString,
    pub input: Entity<Input>,
    old: SharedString,
    _heard: [Subscription; 2],
}

pub(crate) fn name_field(old: &SharedString, window: &mut Window, cx: &mut App) -> Entity<Input> {
    let name = SharedString::from(format!("{} {old}", Word::Rename.text(Theme::of(cx).lang)));
    let input = cx.new(|cx| Input::new(InputSpec { name, value: old.clone(), send: SendWhen::Enter, ..InputSpec::default() }, window, cx));
    input.update(cx, |input, cx| input.take_all(window, cx));
    input
}

#[derive(Default)]
pub(super) struct Acts {
    menu: Option<(Entity<Menu>, Subscription)>,
    about: Vec<SharedString>,
    pub renaming: Option<Renaming>,
    pub peek: Peek,
}

#[derive(Default)]
pub(super) enum Peek {
    #[default]
    Up,
    Down { _wait: Task<()> },
    Showing(SharedString),
    Kept(SharedString),
    Spent,
}

impl List {
    pub(super) fn about(&self, at: usize) -> Vec<SharedString> {
        let Some(row) = self.held.current(at) else {
            return Vec::new();
        };
        if self.ways.many && self.picks.ids.contains(&row.id) { self.picks.ids.clone() } else { vec![row.id.clone()] }
    }

    pub(super) fn menu(&self) -> Option<Entity<Menu>> {
        self.acts.menu.as_ref().map(|(menu, _)| menu.clone())
    }

    pub(super) fn open_menu(&mut self, item: usize, place: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(made), Some(Item::Row(at))) = (self.ways.menu.clone(), self.items.get(item).copied()) else {
            return;
        };
        let about = self.about(at);
        if about.is_empty() {
            return;
        }
        self.at = item;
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
        window.focus(&self.home().clone(), cx);
        menu.update(cx, |menu, cx| menu.open(spec, place, window, cx));
        cx.notify();
    }

    pub(super) fn open_menu_at(&mut self, item: usize, point: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_menu(item, Bounds::new(point, gpui::Size::default()), window, cx);
    }

    pub(super) fn row_key(&mut self, stroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(Item::Row(at)) = self.items.get(self.at).copied() else {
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
            if let Some(bounds) = self.state.bounds_for_item(self.at) {
                self.open_menu(self.at, bounds, window, cx);
            }
            return true;
        }
        if !stroke.modifiers.modified() && stroke.key.chars().count() == 1 && self.ways.digits.is_some() && stroke.key.chars().all(|key| key.is_ascii_digit()) {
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
        let Some(at) = self.held.place(id) else {
            return;
        };
        let Some(old) = self.held.current(at).map(super::Row::name) else {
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
        self.acts.renaming = Some(Renaming { id: id.clone(), input, old, _heard: heard });
        self.measure(at);
        cx.notify();
    }

    pub(super) fn renamed(&mut self, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(renaming) = self.acts.renaming.take() else {
            return;
        };
        if renaming.input.focus_handle(cx).is_focused(window) || crate::shortcut::on_floor(window, cx) {
            window.focus(&self.home().clone(), cx);
        }
        if let Some(at) = self.held.place(&renaming.id) {
            self.measure(at);
        }
        let name = SharedString::from(renaming.input.read(cx).text(cx).trim().to_owned());
        if keep && !name.is_empty() && name != renaming.old {
            cx.emit(ListDone::Rename { id: renaming.id, name });
        }
        cx.notify();
    }

    fn measure(&self, row: usize) {
        if let Some(item) = self.items.iter().position(|item| *item == Item::Row(row)) {
            self.state.remeasure_items(item..item + 1);
        }
    }

    pub(super) fn id_here(&self) -> Option<SharedString> {
        let Some(Item::Row(at)) = self.items.get(self.at).copied() else {
            return None;
        };
        self.held.current(at).map(|row| row.id.clone())
    }

    pub(super) fn space_down(&mut self, wait: Duration, cx: &mut Context<Self>) {
        if !matches!(self.acts.peek, Peek::Up) {
            return;
        }
        self.acts.peek = Peek::Down { _wait: cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(id) = this.id_here() {
                    this.acts.peek = Peek::Showing(id.clone());
                    cx.emit(ListDone::Peek { id, on: true });
                }
            });
        }) };
    }

    pub(super) fn space_up(&mut self, cx: &mut Context<Self>) {
        match std::mem::take(&mut self.acts.peek) {
            Peek::Up | Peek::Spent => {}
            Peek::Down { .. } => self.act(self.at, if self.ways.many { How::Toggle } else { How::Plain }, cx),
            Peek::Showing(id) | Peek::Kept(id) => cx.emit(ListDone::Peek { id, on: false }),
        }
    }

    pub(super) fn space_gone(&mut self, cx: &mut Context<Self>) {
        if let Peek::Showing(id) | Peek::Kept(id) = std::mem::take(&mut self.acts.peek) {
            cx.emit(ListDone::Peek { id, on: false });
        }
    }
}
