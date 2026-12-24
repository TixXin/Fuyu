mod acts;
mod bar;
mod cell;
mod choices;
mod hand;
mod host;
mod keys;
mod scaled;
mod view;
mod words;

#[cfg(test)]
mod tests;

use std::{collections::BTreeMap, rc::Rc};

use app_kit::{
    Theme,
    context_menu::{Menu, MenuPicked},
};
use app_shell_core::{
    board::{
        glide::Glides,
        grid::{Grid, Room},
        layout::Layout,
        plan::Plan,
        size::WidgetSize,
    },
    pages::wheel::Wheel,
};
use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, Pixels, Point, SharedString, Size,
    Subscription, Window, size,
};

pub use host::{BoardDeed, BoardHost, Piece, WidgetKind};
pub use words::Word;

use crate::host::Standing;
use hand::Hand;

const TOOLS: f64 = 36.0;
const DOTS: f64 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    page: usize,
    left: f64,
    top: f64,
}

pub struct Board {
    host: Rc<dyn BoardHost>,
    layout: Layout,
    kinds: Vec<WidgetKind>,
    is_ready: bool,
    room: Room,
    is_shown: bool,
    is_editing: bool,
    page: usize,
    turned: usize,
    at: Option<String>,
    past: Vec<Layout>,
    said: SharedString,
    focus: FocusHandle,
    menu: Entity<Menu>,
    menu_for: Option<String>,
    hand: Hand,
    glides: Glides,
    spots: BTreeMap<String, Spot>,
    drawn_at: (f64, f64),
    origin: Point<Pixels>,
    wheel: Wheel,
    showing: Vec<Piece>,
    _heard: [Subscription; 2],
}

impl Focusable for Board {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Board {
    pub fn new(
        host: Rc<dyn BoardHost>,
        layout: Layout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let menu = cx.new(Menu::new);
        let picked = cx.subscribe_in(&menu, window, |board, _, MenuPicked(id), window, cx| {
            board.picked(id, window, cx);
        });
        let left = cx.observe_window_activation(window, |board, window, cx| {
            if !window.is_window_active() {
                board.edit(false, cx);
            }
        });
        Self {
            host,
            layout: layout.cleaned(),
            kinds: Vec::new(),
            is_ready: false,
            room: Room::default(),
            is_shown: true,
            is_editing: false,
            page: 0,
            turned: 0,
            at: None,
            past: Vec::new(),
            said: SharedString::default(),
            focus: cx.focus_handle(),
            menu,
            menu_for: None,
            hand: Hand::default(),
            glides: Glides::default(),
            spots: BTreeMap::new(),
            drawn_at: (0.0, 0.0),
            origin: Point::default(),
            wheel: Wheel::default(),
            showing: Vec::new(),
            _heard: [picked, left],
        }
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    pub fn is_editing(&self) -> bool {
        self.is_editing
    }

    pub fn pages(&self) -> usize {
        self.plan().pages().max(1)
    }

    pub fn page(&self) -> usize {
        self.page
    }

    pub fn set_layout(&mut self, layout: Layout, cx: &mut Context<Self>) {
        let layout = layout.cleaned();
        if layout == self.layout {
            return;
        }
        self.hand = Hand::default();
        self.past.clear();
        self.layout = layout;
        self.settle(cx);
    }

    pub fn set_kinds(&mut self, kinds: Vec<WidgetKind>, cx: &mut Context<Self>) {
        self.is_ready = true;
        self.kinds = kinds;
        self.settle(cx);
    }

    pub fn set_room(&mut self, room: Size<f32>, cx: &mut Context<Self>) {
        let room = Room::new(f64::from(room.width), f64::from(room.height));
        if room != self.room {
            self.room = room;
            self.settle(cx);
        }
    }

    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if shown == self.is_shown {
            return;
        }
        self.is_shown = shown;
        if !shown {
            self.edit(false, cx);
            self.glides.stop();
            self.spots.clear();
        }
        self.settle(cx);
    }

    pub fn edit(&mut self, editing: bool, cx: &mut Context<Self>) {
        if editing == self.is_editing || editing && !self.is_shown {
            return;
        }
        self.is_editing = editing;
        self.hand = Hand::default();
        self.past.clear();
        self.said = SharedString::default();
        self.at = None;
        if editing {
            self.at = self.first_here();
        }
        self.tell(BoardDeed::Editing(editing), cx);
        self.settle(cx);
    }

    pub fn turn_to(&mut self, page: usize, cx: &mut Context<Self>) {
        if page == self.page || page >= self.pages() {
            return;
        }
        self.show_page(page);
        self.at = self.first_here().filter(|_| self.is_editing);
        self.settle(cx);
    }

    fn show_page(&mut self, page: usize) {
        self.page = page;
        self.turned += 1;
        self.glides.stop();
        self.spots.clear();
    }

    fn tell(&self, deed: BoardDeed, cx: &mut Context<Self>) {
        let host = Rc::clone(&self.host);
        cx.defer(move |cx| host.told(deed, cx));
    }

    fn whole_grid(&self) -> Grid {
        Grid::of(self.room, &self.layout)
    }

    fn below(&self) -> f64 {
        if self.is_editing {
            TOOLS
        } else if Plan::of(&self.layout, self.whole_grid()).pages() > 1 {
            DOTS
        } else {
            0.0
        }
    }

    fn grid(&self) -> Grid {
        self.whole_grid().within(self.room.less(self.below()))
    }

    fn plan(&self) -> Plan {
        Plan::of(&self.layout, self.grid())
    }

    fn first_here(&self) -> Option<String> {
        let first = self.plan().on_page(self.page).next()?;
        Some(self.layout.items[first].id.clone())
    }

    fn kind(&self, plugin: &str, widget: &str) -> Option<&WidgetKind> {
        self.kinds
            .iter()
            .find(|kind| kind.plugin == plugin && kind.widget == widget)
    }

    fn kind_of(&self, id: &str) -> Option<&WidgetKind> {
        let item = self.layout.item(id)?;
        self.kind(&item.plugin, &item.widget)
    }

    fn name_of(&self, id: &str) -> SharedString {
        let name = self.kind_of(id).map(|kind| kind.title.clone());
        name.or_else(|| Some(self.layout.item(id)?.widget.clone().into()))
            .unwrap_or_default()
    }

    fn piece(&self, id: &str) -> Option<Piece> {
        let item = self.layout.item(id)?;
        let is_ready = |kind: &&WidgetKind| kind.standing == Standing::Ready;
        let kind = self.kind(&item.plugin, &item.widget).filter(is_ready)?;
        let (width, height) = item.size.content();
        Some(Piece {
            id: item.id.clone().into(),
            plugin: kind.plugin.clone(),
            widget: kind.widget.clone(),
            widget_size: item.size,
            room: size(width as f32, height as f32),
            scale: self.grid().scale as f32,
        })
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        if self.hand.carried().is_none() {
            let last = self.pages() - 1;
            if self.page > last {
                self.show_page(last);
            }
        }
        let is_here = |id: &String| self.layout.index(id).is_some();
        self.at = self.at.take().filter(|_| self.is_editing).filter(is_here);
        let plan = self.plan();
        let mut seen: Vec<_> = plan
            .on_page(self.page)
            .map(|at| self.layout.items[at].id.clone())
            .collect();
        if let Some(carried) = self
            .hand
            .carried()
            .filter(|id| !seen.iter().any(|seen| seen == id))
        {
            seen.push(carried.to_owned());
        }
        let showing: Vec<_> = seen
            .iter()
            .filter(|_| self.is_shown && self.room.width > 0.0 && self.room.height > 0.0)
            .filter_map(|id| self.piece(id))
            .collect();
        if showing != self.showing {
            self.showing.clone_from(&showing);
            self.tell(BoardDeed::Showing(showing), cx);
        }
        cx.notify();
    }

    fn length(&self, cx: &App) -> f64 {
        if cx.reduce_motion() {
            return 0.0;
        }
        Theme::of(cx).motion.medium.as_secs_f64() * 1000.0
    }

    fn sizes_of(&self, id: &str) -> Vec<WidgetSize> {
        self.kind_of(id)
            .map(|kind| kind.offered().to_vec())
            .unwrap_or_default()
    }
}
