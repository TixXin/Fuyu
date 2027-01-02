mod acts;
mod bar;
mod cell;
mod choices;
mod files;
mod hand;
mod history;
mod host;
mod keys;
mod menu_source;
mod view;
#[path = "menu_focus.rs"]
mod visibility;
pub mod welcome;
mod words;

#[cfg(test)]
mod tests;

use std::{
    cell::Cell,
    collections::BTreeMap,
    rc::{Rc, Weak},
};

use app_kit::{
    Theme,
    context_menu::{Menu, MenuPicked},
};
use app_shell_core::{
    board::{
        glide::Glides,
        grid::{Grid, Room, SMALLEST},
        layout::Layout,
        plan::Plan,
        size::WidgetSize,
    },
    pages::wheel::Wheel,
};
use gpui::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, Focusable, Pixels, Point, SharedString,
    Size, Subscription, Window, size,
};

pub use host::{BoardDeed, BoardHost, HomeSettingsCheck, HomeSettingsVisit, Piece, WidgetKind, WidgetSource};
pub const EDIT_TOOLS: f32 = TOOLS as f32;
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

enum Mode {
    Island {
        menu: Entity<Menu>,
        bound: gpui::AnyWindowHandle,
        picked: Option<Subscription>,
        _left: Subscription,
    },
    Picture {
        _updates: Subscription,
    },
}

pub struct Board {
    arrival: Option<welcome::Arrival>,
    step: Option<welcome::Step>,
    restoration: Option<welcome::Restoration>,
    host: Rc<dyn BoardHost>,
    layout: Layout,
    layout_generation: u64,
    kinds: Vec<WidgetKind>,
    absent: Absent,
    menu_sources: menu_source::Sources,
    is_ready: bool,
    room: Room,
    above: f64,
    is_shown: bool,
    is_editing: bool,
    is_glance: bool,
    page: usize,
    down: f64,
    rests_until: f64,
    turned: usize,
    at: Option<String>,
    past: Vec<history::Step>,
    said: SharedString,
    focus: FocusHandle,
    mode: Mode,
    menu_for: Option<choices::Owner>,
    adding_menu: bool,
    add_button: Option<Bounds<Pixels>>,
    hand: Hand,
    home_motion: Weak<Cell<bool>>,
    glides: Glides,
    spots: BTreeMap<String, Spot>,
    drawn_at: (f64, f64),
    visibility: Option<visibility::Visibility>,
    painted: visibility::Cards,
    origin: Point<Pixels>,
    wheel: Wheel,
    showing: Vec<Piece>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Absent {
    pub names: BTreeMap<(String, String), SharedString>,
    pub unnamed: SharedString,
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
        let mode = Self::island(window, cx);
        let mut board = Self::make(host, layout.cleaned(), mode, cx);
        board.connect_restoration(window, cx);
        board
    }

    fn make(host: Rc<dyn BoardHost>, layout: Layout, mode: Mode, cx: &Context<Self>) -> Self {
        Self {
            arrival: None,
            step: None,
            restoration: None,
            host,
            layout,
            layout_generation: 0,
            kinds: Vec::new(),
            absent: Absent::default(),
            menu_sources: menu_source::Sources::default(),
            is_ready: false,
            room: Room::default(),
            above: 0.0,
            is_shown: matches!(mode, Mode::Island { .. }),
            is_editing: false,
            is_glance: false,
            page: 0,
            down: 0.0,
            rests_until: 0.0,
            turned: 0,
            at: None,
            past: Vec::new(),
            said: SharedString::default(),
            focus: cx.focus_handle(),
            mode,
            menu_for: None,
            adding_menu: false,
            add_button: None,
            hand: Hand::default(),
            home_motion: Weak::new(),
            glides: Glides::default(),
            spots: BTreeMap::new(),
            drawn_at: (0.0, 0.0),
            visibility: None,
            painted: visibility::Cards::default(),
            origin: Point::default(),
            wheel: Wheel::default(),
            showing: Vec::new(),
        }
    }

    fn island(window: &mut Window, cx: &mut Context<Self>) -> Mode {
        let left = cx.observe_window_activation(window, |board, window, cx| {
            if !window.is_window_active() {
                board.dismiss_menu(cx);
                board.edit(false, cx);
            }
        });
        Mode::Island {
            menu: cx.new(Menu::new),
            bound: window.window_handle(),
            picked: None,
            _left: left,
        }
    }

    fn bind_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Mode::Island { menu, bound, .. } = &self.mode else {
            return;
        };
        self.menu_sources.paint();
        if *bound != window.window_handle() {
            self.glides.stop();
            self.spots.clear();
            self.hand.cancel_press();
            self.dismiss_menu(cx);
            self.mode = Self::island(window, cx);
            self.bind_restoration(window, cx);
        } else if !self.focus.is_rendered(window) {
            self.hand.cancel_press();
            self.dismiss_menu(cx);
        } else if let Some(owner) = &mut self.menu_for
            && menu.read(cx).is_open()
        {
            owner.rem = window.rem_size();
            self.check_menu(cx);
        }
        self.follow_review_focus(window, cx);
    }

    fn start_menu(
        &mut self,
        toggle: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Menu>> {
        let can_open = matches!(&self.mode, Mode::Island { bound, .. } if *bound == window.window_handle())
            && self.is_shown
            && self.focus.is_rendered(window);
        if !can_open {
            return None;
        }
        let was_carrying = self.hand.carry.is_some();
        if let Some(spot) = self.float()
            && let Some(carry) = &self.hand.carry
        {
            self.spots.insert(carry.id.clone(), spot);
        }
        self.hand = Hand::default();
        self.menu_for = None;
        self.adding_menu = false;
        self.menu_sources.adding = None;
        let was_open = if let Mode::Island { menu, picked, .. } = &mut self.mode {
            *picked = None;
            let open = menu.read(cx).is_open();
            if open {
                menu.update(cx, |menu, cx| menu.close(window, cx));
            }
            open
        } else {
            return None;
        };
        if was_carrying {
            self.settle(cx);
        } else {
            cx.notify();
        }
        if was_open && toggle {
            return None;
        }
        let Mode::Island { menu, picked, .. } = &mut self.mode else {
            return None;
        };
        *menu = cx.new(Menu::new);
        *picked = Some(cx.subscribe_in(menu, window, |board, source, MenuPicked(id, _), window, cx| {
            if board.menu() == Some(source) {
                board.picked(id, window, cx);
            }
        }));
        let menu = menu.clone();
        self.prepare_adding();
        Some(menu)
    }

    fn dismiss_menu(&mut self, cx: &mut Context<Self>) {
        let Mode::Island { menu, bound, picked, .. } = &mut self.mode else {
            return;
        };
        self.menu_for = None;
        self.adding_menu = false;
        self.menu_sources.adding = None;
        *picked = None;
        if menu.read(cx).is_open() {
            let old = std::mem::replace(menu, cx.new(Menu::new));
            let bound = *bound;
            cx.defer(move |cx| {
                drop(bound.update(cx, |_, window, cx| {
                    old.update(cx, |menu, cx| menu.close(window, cx));
                }));
            });
            cx.notify();
        }
    }

    pub(crate) fn is_picture(&self) -> bool {
        matches!(self.mode, Mode::Picture { .. })
    }

    fn menu(&self) -> Option<&Entity<Menu>> {
        match &self.mode {
            Mode::Island { menu, .. } => Some(menu),
            Mode::Picture { .. } => None,
        }
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    pub fn picture_of(real: &Entity<Self>, size: Size<f32>, window: &mut Window, cx: &mut App) -> Entity<Self> {
        let picture = window.use_keyed_state(("board-picture", real.entity_id()), cx, |_, cx| {
            let updates = cx.observe(real, |board: &mut Self, real, cx| {
                board.copy_contents(real.read(cx));
                board.settle(cx);
            });
            let real = real.read(cx);
            let mode = Mode::Picture { _updates: updates };
            let mut board = Self::make(Rc::clone(&real.host), Layout::default(), mode, cx);
            board.copy_contents(real);
            board
        });
        picture.update(cx, |board, cx| board.set_room(size, cx));
        picture
    }

    fn copy_contents(&mut self, real: &Self) {
        self.layout.clone_from(&real.layout);
        self.kinds.clone_from(&real.kinds);
        self.is_ready = real.is_ready;
        self.page = real.page;
        if let Some(here) = &real.arrival {
            self.on_welcome(|_| {});
            if let Some(copy) = &mut self.arrival {
                copy.welcome.clone_from(&here.welcome);
                copy.inventory = here.inventory;
                copy.chosen = here.chosen;
            }
        }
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

    pub fn set_layout(&mut self, mut layout: Layout, cx: &mut Context<Self>) {
        if self.is_picture() || layout == self.layout {
            return;
        }
        if history::settings_only(&self.layout, &layout) {
            self.layout.items = layout.cleaned().items;
            self.hand.refresh(&self.layout);
        } else {
            self.layout_generation = self.layout_generation.wrapping_add(1);
            self.hand = Hand::default();
            self.past.clear();
            self.said = SharedString::default();
            layout.made = layout.made.max(self.layout.made);
            layout = layout.cleaned();
            history::keep_latest(&self.layout, &mut layout);
            self.layout = layout;
        }
        self.settle(cx);
    }

    pub fn set_kinds(&mut self, kinds: Vec<WidgetKind>, cx: &mut Context<Self>) {
        self.receive_kinds(kinds, None, cx);
    }

    pub fn set_kinds_checked(
        &mut self,
        kinds: Vec<WidgetKind>,
        check: impl Fn(&str, &str, bool) -> WidgetSource + 'static,
        cx: &mut Context<Self>,
    ) {
        self.receive_kinds(kinds, Some(Rc::new(check)), cx);
    }

    pub fn set_room(&mut self, room: Size<f32>, cx: &mut Context<Self>) {
        let room = Room::new(f64::from(room.width), f64::from(room.height));
        if room != self.room {
            self.room = room;
            if self.is_editing && self.hand.carried().is_none() {
                self.follow(cx);
            } else {
                self.settle(cx);
            }
        }
    }

    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.is_picture() || shown == self.is_shown {
            return;
        }
        self.is_shown = shown;
        if !shown {
            self.close_review();
            self.dismiss_menu(cx);
            self.edit(false, cx);
            self.glides.stop();
            self.spots.clear();
        }
        self.settle(cx);
    }

    pub fn edit(&mut self, editing: bool, cx: &mut Context<Self>) {
        if !editing {
            self.hand.cancel_press();
        }
        if self.is_picture() || editing == self.is_editing || editing && !self.is_shown {
            return;
        }
        self.dismiss_menu(cx);
        self.is_editing = editing;
        if !editing {
            self.add_button = None;
        }
        self.close_review();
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
        if self.is_picture() {
            return;
        }
        if self.hand.carry.is_some() {
            self.carry_to(page, cx);
            return;
        }
        if page == self.page || page >= self.pages() {
            return;
        }
        self.show_page(page);
        self.at = self.first_here().filter(|_| self.is_editing);
        self.settle(cx);
    }

    fn show_page(&mut self, page: usize) {
        self.hand.cancel_press();
        self.turn_review_page();
        self.page = page;
        if let Some(carry) = &mut self.hand.carry {
            carry.pointer.1 -= self.down;
        }
        self.down = 0.0;
        self.turned += 1;
        self.glides.stop();
        self.spots.clear();
    }

    fn tell(&self, deed: BoardDeed, cx: &mut Context<Self>) {
        if self.is_picture() {
            return;
        }
        let host = Rc::clone(&self.host);
        cx.defer(move |cx| host.told(deed, cx));
    }

    pub(super) fn tell_change(&self, mut layout: Layout, cx: &mut Context<Self>) {
        if self.is_picture() {
            return;
        }
        let host = Rc::clone(&self.host);
        let board = cx.weak_entity();
        let generation = self.layout_generation;
        cx.defer(move |cx| {
            if let Some(board) = board.upgrade() {
                let current = board.read(cx);
                if current.layout_generation != generation {
                    return;
                }
                history::keep_latest(&current.layout, &mut layout);
            }
            host.told(BoardDeed::Changed(layout), cx);
        });
    }

    pub fn for_glance(&mut self) {
        self.is_glance = true;
    }

    fn stands_still(&self) -> bool {
        self.is_glance && !self.is_editing
    }

    pub(super) fn title(&self) -> Word {
        if self.is_glance { Word::Glance } else { Word::Board }
    }

    pub(super) fn board_room(&self) -> Room {
        if self.above > 0.0 {
            self.room.less(self.above)
        } else {
            self.room
        }
    }

    pub(super) fn set_origin(&mut self, origin: Point<Pixels>, cx: &mut Context<Self>) {
        if self.origin == origin {
            return;
        }
        let dx = f64::from(f32::from(origin.x - self.origin.x));
        let dy = f64::from(f32::from(origin.y - self.origin.y));
        self.origin = origin;
        if let Some(carry) = &mut self.hand.carry {
            carry.shift(-dx, -dy);
            self.carry_on(cx);
        }
    }

    fn whole_grid(&self) -> Grid {
        let base = self.board_room();
        let room = if self.is_glance && self.is_editing { base.less(TOOLS) } else { base };
        Grid::of(room, &self.layout)
    }

    fn below(&self) -> f64 {
        if self.is_editing {
            TOOLS
        } else if self.is_glance {
            0.0
        } else if Plan::of(&self.layout, self.whole_grid()).pages() > 1 {
            DOTS
        } else {
            0.0
        }
    }

    fn grid(&self) -> Grid {
        let whole = self.whole_grid();
        let squeezed = whole.within(self.board_room().less(self.below()));
        if squeezed.scale < SMALLEST {
            whole
        } else {
            squeezed
        }
    }

    fn view_height(&self) -> f64 {
        (self.board_room().height - self.below()).max(0.0)
    }

    fn deepest(&self) -> f64 {
        let grid = self.grid();
        let hidden = grid.height() * grid.scale - self.view_height();
        if hidden > 1.0 { hidden } else { 0.0 }
    }

    fn scroll_by(&mut self, by: f64, cx: &mut Context<Self>) -> bool {
        let to = (self.down + by).clamp(0.0, self.deepest());
        let moved = to - self.down;
        if moved.abs() < 0.5 {
            return false;
        }
        self.down = to;
        self.check_menu(cx);
        if let Some(carry) = &mut self.hand.carry {
            carry.pointer.1 += moved;
            self.carry_on(cx);
        }
        cx.notify();
        true
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        if let Some(index) = self.at.as_ref().and_then(|id| self.layout.index(id)) {
            let plan = self.plan();
            let page = plan.page_of(index);
            if page != self.page {
                self.show_page(page);
            }
            if self.is_editing {
                self.reveal(&plan, index, cx);
            }
        }
        self.settle(cx);
    }

    fn reveal(&mut self, plan: &Plan, index: usize, cx: &mut Context<Self>) {
        let (frame, scale) = (plan.frame(index), plan.grid.scale);
        let (top, bottom) = (frame.top * scale, (frame.top + frame.height) * scale);
        let over = (bottom - self.view_height() - self.down).max(0.0);
        let by = if top < self.down + over {
            top - self.down
        } else {
            over
        };
        self.scroll_by(by, cx);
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
        if let Some(kind) = self.kind_of(id) {
            return kind.title.clone();
        }
        let Some(item) = self.layout.item(id) else { return SharedString::default() };
        let known = self.absent.names.get(&(item.plugin.to_string(), item.widget.to_string()));
        known.cloned().unwrap_or_else(|| match &self.absent.unnamed {
            unnamed if unnamed.is_empty() => item.widget.to_string().into(),
            unnamed => unnamed.clone(),
        })
    }

    pub fn set_absent(&mut self, absent: Absent, cx: &mut Context<Self>) {
        if self.absent != absent {
            self.absent = absent;
            cx.notify();
        }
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
        let plan = self.plan();
        if self.hand.carried().is_none() {
            let last = plan.pages().saturating_sub(1);
            if self.page > last {
                self.show_page(last);
            }
        }
        let next_down = self.down.min(self.deepest());
        if let Some(carry) = &mut self.hand.carry {
            carry.pointer.1 -= self.down - next_down;
        }
        self.down = next_down;
        self.check_menu(cx);
        if self.is_picture() {
            cx.notify();
            return;
        }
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
        self.at = self.at.take().filter(|id| self.is_editing && seen.contains(id));
        let showing: Vec<_> = seen
            .iter()
            .filter(|_| {
                self.is_shown
                    && self.shows_board()
                    && self.room.width > 0.0
                    && self.room.height > 0.0
            })
            .filter_map(|id| self.piece(id))
            .collect();
        if showing != self.showing {
            let changed = showing.len() != self.showing.len()
                || showing.iter().any(|piece| !self.showing.contains(piece));
            self.showing.clone_from(&showing);
            if changed {
                self.tell(BoardDeed::Showing(showing), cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn follows_motion(&self, reduced: &Rc<Cell<bool>>) -> bool {
        self.home_motion.ptr_eq(&Rc::downgrade(reduced))
    }

    pub(crate) fn bind_motion(&mut self, reduced: &Rc<Cell<bool>>, cx: &mut Context<Self>) {
        let was_reduced = self.home_reduced();
        self.home_motion = Rc::downgrade(reduced);
        if was_reduced != reduced.get() {
            self.motion_changed(cx);
        }
    }

    pub(crate) fn motion_changed(&mut self, cx: &mut Context<Self>) {
        if self.home_reduced() {
            self.glides.stop();
        }
        cx.notify();
    }

    fn home_reduced(&self) -> bool {
        self.home_motion.upgrade().is_some_and(|reduced| reduced.get())
    }

    fn length(&self, cx: &App) -> f64 {
        if self.is_picture() || self.home_reduced() || cx.reduce_motion() {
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
