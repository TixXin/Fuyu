pub(crate) mod carry;
mod card;
mod drop_target;
mod fed;
mod glide;
pub(crate) mod pick;
mod reveal;
pub(crate) mod row_acts;
pub(crate) mod rows;
pub(crate) mod visibility;

use std::{collections::{HashMap, HashSet}, ops::Range, rc::Rc};

use gpui::{AnyElement, App, ClickEvent, Context, Div, DragMoveEvent, EventEmitter, ExternalDragPayload, ExternalPaths, FileDragPaths, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke, ListAlignment, ListState, MouseButton, MouseDownEvent, ParentElement, Render, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px};

use gpui_base::input::Escape;

use crate::{reach::Reached, badge::{Badge, BadgeKind}, button::Button, control::{Cut, Draw, Edged, FADED, Lettered, Outlined, Ring, clock}, drag_out::hand_over, fit::{Tall, fitted}, empty::bone, glass::{SLAB_RADIUS, slab}, icon::Icon, stack::bar, text::{Span, Text}, theme::{glassy, lively, Radius, Size, Theme, Tone, over, unit}, words::Word};

use carry::{Carried, Carry, Ghost, stroke};
use fed::Fed;
use glide::{Glide, Rest};
use pick::{How, Picks, Tap};
use reveal::Reveal;
pub use row_acts::{RowFiles, RowMenu};
use row_acts::Acts;
use rows::{Held, Item, items};
pub use visibility::{TailChanged, TailSnapshot, TailVisibility};
use visibility::{TailView, Watch};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub id: SharedString,
    pub title: SharedString,
    pub count: usize,
    pub collapsed: bool,
}

#[derive(Clone, Default)]
pub struct Row {
    pub id: SharedString,
    pub lead: Option<Draw>,
    pub title: Vec<Span>,
    pub meta: Vec<Draw>,
    pub extra: Option<Draw>,
    pub trail: Vec<Draw>,
    pub below: Vec<Draw>,
    pub card: Option<Tone>,
    pub keeps: Option<usize>,
    pub buttons: Vec<Draw>,
    pub presses: bool,
    pub doubles: bool,
    pub inside: Option<Draw>,
}

impl Row {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self { id: id.into(), title: vec![Span::new(title)], ..Self::default() }
    }

    pub(crate) fn name(&self) -> SharedString {
        self.title.iter().map(|span| span.text.as_ref()).collect::<String>().into()
    }
}

#[derive(Clone, Default)]
pub struct ListSpec {
    pub name: SharedString,
    pub total: usize,
    pub groups: Vec<Group>,
    pub picks: bool,
    pub tallest: Option<f32>,
    pub empty: Option<Draw>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ListEvent {
    Need(Range<usize>),
    Press { id: SharedString, at: usize },
    Pick { id: SharedString, at: usize },
    Fold { group: SharedString, open: bool },
    Open { id: SharedString, open: bool },
}

#[derive(Clone, Default)]
pub struct Ways {
    pub many: bool,
    pub sorts: bool,
    pub digits: Option<usize>,
    pub renames: bool,
    pub peeks: bool,
    pub menu: Option<RowMenu>,
    pub files: Option<RowFiles>,
    pub crosses: bool,
    pub takes: bool,
    pub file_target_revision: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum ListDone {
    Picks(Vec<SharedString>),
    Move { id: SharedString, group: SharedString, before: Option<SharedString> },
    Menu { rows: Vec<SharedString>, item: SharedString },
    Rename { id: SharedString, name: SharedString },
    Peek { id: SharedString, on: bool },
    Double(SharedString),
    Files(Vec<std::path::PathBuf>),
    FilesOn { id: SharedString, revision: u64, paths: Vec<std::path::PathBuf> },
    Dragged(Vec<SharedString>),
}

pub struct List {
    spec: ListSpec,
    ways: Ways,
    badges: HashMap<SharedString, SharedString>,
    items: Vec<Item>,
    held: Held,
    tail: Watch,
    closed: HashSet<SharedString>,
    opened: HashSet<SharedString>,
    picked: Option<SharedString>,
    picks: Picks,
    carry: Option<Carry>,
    acts: Acts,
    glide: Glide,
    rest: Rest,
    at: usize,
    state: ListState,
    reveal: Option<Reveal>,
    tall: Tall,
    handle: FocusHandle,
    keyboard: bool,
    claims: bool,
    asking: bool,
    fed: Option<Fed>,
}

impl EventEmitter<ListEvent> for List {}

impl EventEmitter<ListDone> for List {}

impl Focusable for List {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.handle.clone()
    }
}

const SPARE: f32 = 300.0;
const CARD_APART: f32 = 6.0;
const SLAB_APART: f32 = 8.0;
const ACTIONS_WIDE: f32 = 56.0;

impl List {
    pub fn new(spec: ListSpec, cx: &mut Context<Self>) -> Self {
        let closed = spec.groups.iter().filter(|group| group.collapsed).map(|group| group.id.clone()).collect();
        let items = items(spec.total, &spec.groups, &closed);
        let state = ListState::new(items.len(), ListAlignment::Top, px(SPARE));
        state.set_scroll_handler(cx.listener(|this, _, _, _| this.reveal = None));
        Self { tail: Watch::new(spec.total), spec, ways: Ways::default(), badges: HashMap::new(), items, held: Held::default(), closed, opened: HashSet::new(), picked: None, picks: Picks::default(), carry: None, acts: Acts::default(), glide: Glide::default(), rest: Rest::default(), at: 0, state, reveal: None, tall: Tall::default(), handle: cx.focus_handle(), keyboard: false, claims: false, asking: false, fed: None }
    }

    pub fn respec(&mut self, spec: ListSpec, cx: &mut Context<Self>) {
        self.tail.restart(spec.total);
        self.check_source(&spec);
        if let Some(fed) = &mut self.fed {
            fed.waiting = false;
        }
        self.picks.cancel();
        if self.hold_spec(&spec, cx) {
            self.held.stale(self.spec.total);
            self.tail.postponed(cx);
        } else {
            self.take_spec(spec, cx);
        }
    }

    fn take_spec(&mut self, spec: ListSpec, cx: &mut Context<Self>) {
        self.remember();
        for group in &spec.groups {
            let before = self.spec.groups.iter().find(|old| old.id == group.id);
            if before.is_none_or(|old| old.collapsed != group.collapsed) {
                if group.collapsed { self.closed.insert(group.id.clone()) } else { self.closed.remove(&group.id) };
            }
        }
        if spec.total != self.spec.total || spec.groups != self.spec.groups {
            self.carry = None;
        }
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

    pub fn set_badges(&mut self, badges: HashMap<SharedString, SharedString>, cx: &mut Context<Self>) {
        if self.badges != badges {
            self.badges = badges;
            cx.notify();
        }
    }

    fn take_rows(&mut self, from: usize, rows: Vec<Row>, cx: &mut Context<Self>) {
        self.remember();
        let end = from + rows.len();
        if !self.held.same(from, &rows) {
            self.carry = None;
        }
        self.held.put(from, rows, self.spec.total);
        let place = |at: usize| {
            if self.spec.groups.is_empty() {
                at.min(self.items.len())
            } else {
                self.items.iter().position(|item| matches!(item, Item::Row(row) if *row >= at)).unwrap_or(self.items.len())
            }
        };
        self.state.remeasure_items(place(from)..place(end));
        self.settle(cx);
        self.bind_row();
        self.finish_picks(cx);
        cx.notify();
    }

    pub fn pick(&mut self, id: Option<SharedString>, cx: &mut Context<Self>) {
        self.picked = id;
        cx.notify();
    }

    pub fn picked(&self) -> Option<&SharedString> {
        self.picked.as_ref()
    }

    pub fn show(&mut self, row: usize, cx: &mut Context<Self>) {
        self.reveal = None;
        if let Some(at) = self.items.iter().position(|item| *item == Item::Row(row)) {
            self.locate(at, false);
            self.stand(at);
            cx.notify();
        }
    }

    pub fn top(&self) -> usize {
        let first = self.state.logical_scroll_top().item_ix;
        self.items.iter().skip(first).find_map(|item| if let Item::Row(row) = item { Some(*row) } else { None }).unwrap_or(self.spec.total)
    }

    fn arrange(&mut self, cx: &mut Context<Self>) {
        self.tail.invalidate();
        let new = items(self.spec.total, &self.spec.groups, &self.closed);
        let same = self.items.iter().zip(&new).take_while(|(old, new)| old == new).count();
        let rest = self.items[same..].iter().rev().zip(new[same..].iter().rev()).take_while(|(old, new)| old == new).count();
        self.state.splice(same..self.items.len() - rest, new.len() - rest - same);
        self.items = new;
        let old = self.at;
        self.at = old.min(self.items.len().saturating_sub(1));
        self.follow_place(old);
        cx.notify();
    }

    fn fold(&mut self, group: usize, cx: &mut Context<Self>) {
        let Some(id) = self.spec.groups.get(group).map(|group| group.id.clone()) else {
            return;
        };
        self.reveal = None;
        let open = self.closed.remove(&id);
        if !open {
            self.closed.insert(id.clone());
        }
        cx.emit(ListEvent::Fold { group: id, open });
        self.arrange(cx);
    }

    fn unfold_row(&mut self, item: usize, open: bool, cx: &mut Context<Self>) {
        let Some(Item::Row(at)) = self.items.get(item) else {
            return;
        };
        let Some(id) = self.held.current(*at).filter(|row| row.inside.is_some()).map(|row| row.id.clone()) else {
            return;
        };
        let changed = if open { self.opened.insert(id.clone()) } else { self.opened.remove(&id) };
        if changed {
            self.tail.invalidate();
            self.state.remeasure_items(item..item + 1);
            cx.emit(ListEvent::Open { id, open });
            cx.notify();
        }
    }

    fn clicked(&self, id: &SharedString, window: &Window, cx: &mut App) -> Option<usize> {
        let item = self.held.fresh_place(id).and_then(|at| self.items.iter().position(|item| *item == Item::Row(at)));
        if item.is_none() {
            row_gone(window, cx);
        }
        item
    }

    fn digit(&mut self, digit: usize, cx: &mut Context<Self>) -> bool {
        let Some(row) = self.ways.digits.map(|first| first + digit - 1).filter(|row| self.held.find(*row).is_some()) else {
            return false;
        };
        if self.held.current(row).is_some()
            && let Some(item) = self.items.iter().position(|item| *item == Item::Row(row))
        {
            self.act(item, How::Plain, cx);
        }
        true
    }

    fn act(&mut self, item: usize, how: How, cx: &mut Context<Self>) {
        self.at = item;
        self.glide.moved = true;
        if how != How::Reach {
            self.stand(item);
        }
        match self.items.get(item).copied() {
            Some(Item::Head(group)) => self.fold(group, cx),
            Some(Item::Row(at)) => {
                let Some(row) = self.held.current(at) else {
                    return;
                };
                let (id, presses, folds) = (row.id.clone(), row.presses, row.inside.is_some());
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
                } else if folds {
                    let open = !self.opened.contains(&id);
                    self.unfold_row(item, open, cx);
                }
            }
            None => {}
        }
        cx.notify();
    }

    pub fn steer(&mut self, stroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.row_key(stroke, window, cx) {
            return true;
        }
        let held = stroke.modifiers;
        let key = stroke.key.as_str();
        if held.secondary(cx) && !held.shift && !held.alt && key == "a" && self.ways.many {
            self.choose_all(cx);
            return true;
        }
        if held.alt && !held.control && !held.platform && self.ways.sorts && matches!(key, "up" | "down") {
            self.nudge(key == "down", cx);
            return true;
        }
        if held.control || held.alt || held.platform || held.function {
            return false;
        }
        if let Some(digit) = key.parse::<usize>().ok().filter(|digit| (1..=9).contains(digit) && !held.shift) {
            return self.digit(digit, cx);
        }
        let Some(last) = self.items.len().checked_sub(1) else {
            return false;
        };
        let here = self.items[self.at.min(last)];
        let next = match key {
            "down" => (self.at + 1).min(last),
            "up" => self.at.saturating_sub(1),
            "pagedown" => (self.at + 10).min(last),
            "pageup" => self.at.saturating_sub(10),
            "home" => 0,
            "end" => last,
            "escape" => return self.choose_none(cx),
            "space" if self.ways.peeks => {
                self.space_down(Theme::of(cx).motion.hold, cx);
                return true;
            }
            "space" if self.ways.many && matches!(here, Item::Row(_)) => {
                self.act(self.at, How::Toggle, cx);
                return true;
            }
            "enter" | "space" => {
                if key != "enter" || !self.open_here(cx) {
                    self.act(self.at, How::Plain, cx);
                }
                return true;
            }
            "right" | "left" => {
                let open = key == "right";
                match here {
                    Item::Head(group) if self.closed.contains(&self.spec.groups[group].id) == open => self.fold(group, cx),
                    Item::Head(_) => {}
                    Item::Row(_) => self.unfold_row(self.at, open, cx),
                }
                return true;
            }
            _ => return false,
        };
        self.locate(next, true);
        if !held.shift {
            self.stand(next);
        } else if self.ways.many && let Item::Row(row) = self.items[next] {
            self.choose_one(row, How::Reach, cx);
        }
        cx.notify();
        true
    }

    fn badge(&self, group: &SharedString, count: usize) -> SharedString {
        self.badges.get(group).cloned().unwrap_or_else(|| count.to_string().into())
    }

    fn heading(&self, item: usize, group: usize, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let Group { id, title, count, .. } = self.spec.groups[group].clone();
        heading(&id, title, self.badge(&id, count), !self.closed.contains(&id), theme)
            .when(self.claims && item == self.at, |made| made.aria_active_descendant())
            .ring_when(self.keyboard && item == self.at, theme)
            .when(self.lands_on(group), |made| made.bg(theme.wash(Tone::Accent)).chosen(true, theme))
            .on_activate(cx.listener(move |this, _, _, cx| {
                if let Some(group) = this.spec.groups.iter().position(|group| group.id == id)
                    && let Some(item) = this.items.iter().position(|item| *item == Item::Head(group))
                {
                    this.act(item, How::Plain, cx);
                }
            }))
            .into_any_element()
    }

    fn row(&mut self, item: usize, at: usize, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme.colors;
        let total = self.spec.total;
        let Some(row) = self.held.row(at).cloned() else {
            return div()
                .w_full()
                .flex()
                .flex_col()
                .gap(theme.space(Size::S))
                .p(theme.space(Size::M))
                .child(bone(theme, [0.62, 0.48, 0.70][at % 3], 11.0))
                .child(bone(theme, [0.38, 0.56, 0.44][at % 3], 9.0))
                .into_any_element();
        };
        let here = item == self.at;
        let glass = glassy(cx) && !theme.contrast;
        let card = row.card.filter(|tone| glass || *tone != Tone::Dim);
        let over_slab = card.filter(|_| glass).map(|tone| slab(theme, tone, true));
        let id = row.id.clone();
        let picked = if self.ways.many { self.picks.ids.contains(&row.id) } else { self.picked.as_ref() == Some(&row.id) };
        let open = self.opened.contains(&row.id);
        let folds = row.inside.is_some();
        let doubles = row.doubles;
        let acts = row.presses || doubles || folds || self.spec.picks || self.ways.many;
        let name = row.name();
        let renaming = self.acts.renaming.as_ref().filter(|renaming| renaming.id == row.id).map(|renaming| renaming.input.clone());
        let off = self.off_by(&row.id, cx);
        let mut draw = |one: &Draw| one(window, cx);
        let lead = row.lead.as_ref().map(&mut draw);
        let meta: Vec<_> = row.meta.iter().map(&mut draw).collect();
        let extra = row.extra.as_ref().map(&mut draw);
        let trail: Vec<_> = row.trail.iter().map(&mut draw).collect();
        let below: Vec<_> = row.below.iter().map(&mut draw).collect();
        let buttons: Vec<_> = row.buttons.iter().map(&mut draw).collect();
        let inside = row.inside.as_ref().filter(|_| open).map(&mut draw);
        let ground = over(colors.hover, over(colors.card, colors.base));
        let shown = here && self.keyboard;
        let led = shown && !theme.contrast && self.is_fed(window);
        let tick = self.ways.many.then(|| self.tick(row.id.clone(), picked, &name, theme, cx));
        let digit = self.ways.digits.and_then(|first| at.checked_sub(first)).filter(|step| *step < 9).map(|step| Badge::new(BadgeKind::Key((step + 1).to_string().into())));
        let line_at = self.line(at);
        let faded = self.carried(at);

        let more = self.ways.menu.is_some().then(|| {
            let this = cx.entity().downgrade();
            let id = row.id.clone();
            Button::icon_only("row-more", "ellipsis", format!("{} {name}", Word::Others.text(theme.lang))).size(Size::Xs).on_press(move |window, cx| {
                let point = window.mouse_position();
                let _ = this.update(cx, |this, cx| {
                    if let Some(item) = this.clicked(&id, window, cx) {
                        this.open_menu_at(item, point, window, cx);
                    }
                });
            })
        });

        let hover = (!buttons.is_empty() || more.is_some()).then(|| {
            let made = div()
                .absolute()
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .child(match row.keeps {
                    Some(_) => div().flex().items_center().gap(unit(2.0)).children(more).children(buttons),
                    None => div().flex().items_center().gap(unit(2.0)).p(unit(2.0)).rounded(theme.around(Radius::Medium, unit(2.0))).bg(ground).children(buttons).children(more),
                });
            let made = if row.keeps.is_some() { made.right_0() } else if digit.is_some() { made.right_full().mr(theme.space(Size::S)) } else { made.right(if folds { theme.space(Size::M) + theme.control_height(Size::Xs) } else { theme.space(Size::S) }) };
            if shown { made } else { made.invisible().group_hover("row", |style| style.visible()) }
        });
        let (over_trail, over_digit, over_row) = match (row.keeps, digit.is_some()) {
            (Some(_), _) => (hover, None, None),
            (None, true) => (None, hover, None),
            (None, false) => (None, None, hover),
        };

        let fold = folds.then(|| {
            let button = self.fold_button(&row.id, open, &name, theme, cx);
            div().flex_none().h(theme.line_height(Size::S)).flex().items_center().child(button)
        });
        let (beside_words, at_end) = if row.keeps.is_some() { (fold, None) } else { (None, fold) };
        let (beside_title, beside_extra) = if extra.is_some() { (None, beside_words) } else { (beside_words, None) };
        let with_fold = |words: AnyElement, fold: Option<Div>| match fold {
            Some(fold) => div().min_w_0().flex().items_center().gap(theme.space(Size::S)).child(div().min_w_0().child(words)).child(fold).into_any_element(),
            None => words,
        };
        let middle = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(unit(2.0))
            .child(match renaming.clone() {
                Some(input) => input.into_any_element(),
                None => with_fold(Text::new("title", row.title.clone()).lines(1).into_any_element(), beside_title),
            })
            .when(!meta.is_empty(), |made| made.child(div().min_w_0().flex().flex_wrap().items_center().gap(theme.space(Size::S)).sized(theme, Size::S).text_color(colors.dim).children(meta)))
            .children(extra.map(|extra| with_fold(div().min_w_0().child(extra).into_any_element(), beside_extra)));
        let rem = window.rem_size();
        let padding = theme.space(Size::M).to_pixels(rem);
        let vertical = self.spec.tallest.map_or(padding, |limit| {
            let line = (theme.line_height(Size::M) + unit(2.0)).to_pixels(rem);
            let edge = crate::control::ring_width(theme).to_pixels(rem);
            ((unit(limit).to_pixels(rem) - line) / 2.0 - edge).clamp(px(0.0), padding)
        });
        let line = div()
            .group("row")
            .relative()
            .w_full()
            .flex()
            .items_center()
            .gap(theme.space(Size::M))
            .px(theme.space(Size::M))
            .py(vertical)
            .children(tick)
            .children(lead.map(|lead| div().flex_none().child(lead)))
            .child(middle)
            .when(!trail.is_empty() || !below.is_empty() || digit.is_some() || over_trail.is_some(), |made| {
                let across = || div().flex().items_center().justify_end().gap(theme.space(Size::S));
                let (upper, lower) = (theme.line_height(Size::M), theme.line_height(Size::S));
                let least = if below.is_empty() { theme.control_height(Size::Xs) } else { upper };
                let first = match row.keeps {
                    None => across().children(trail),
                    Some(keeps) => {
                        let mut kept = trail;
                        let yields = kept.split_off(keeps.min(kept.len()));
                        let room = across().min_w(unit(ACTIONS_WIDE)).min_h(least).children(yields);
                        let room = if shown { room.invisible() } else { room.group_hover("row", |style| style.invisible()) };
                        across().children(kept).child(div().relative().child(room).children(over_trail))
                    }
                };
                let beside = if below.is_empty() { first } else { div().flex().flex_col().gap(unit(2.0)).child(first.h(upper)).child(across().h(lower).children(below)) };
                let digit = digit.map(|digit| div().relative().self_stretch().flex().items_center().child(digit).children(over_digit));
                made.child(across().flex_none().whitespace_nowrap().sized(theme, Size::S).text_color(colors.dim).child(beside).children(digit))
            })
            .children(at_end)
            .children(over_row);
        let made = div()
            .id(SharedString::from(format!("row-{}", row.id)))
            .role(Role::ListItem)
            .aria_label(name.clone())
            .aria_position_in_set(at + 1)
            .aria_size_of_set(total)
            .when(self.spec.picks || self.ways.many, |made| made.aria_selected(picked))
            .when(folds, |made| made.aria_expanded(open))
            .when(here && self.claims, |made| made.aria_active_descendant())
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .map(|made| match card {
                Some(_) if glass => made.rounded(unit(SLAB_RADIUS)),
                Some(_) => made.rounded(theme.radius(Radius::Large)),
                None => made.rounded(theme.radius(Radius::Medium)),
            })
            .when(faded, |made| made.opacity(FADED))
            .when(off != px(0.0), |made| made.top(off))
            .when_some(self.ways.file_target(&self.held, at, &row.id), |made, target| {
                made.on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
                    if this.ways.takes {
                        let visible = this.items.get(item) == Some(&Item::Row(at));
                        cx.emit(target.dropped(&this.ways, &this.held, visible, paths));
                    }
                }))
            })
            .when(renaming.is_none() && (self.ways.sorts || self.ways.files.is_some()), |made| {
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
            .on_hover(cx.listener(move |this, on: &bool, _, _| this.pointed(&id, *on)))
            .when(self.ways.menu.is_some(), |made| {
                let id = row.id.clone();
                made.on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if let Some(item) = this.clicked(&id, window, cx) {
                        this.open_menu_at(item, event.position, window, cx);
                    }
                }))
            })
            .children(line_at.map(|line| stroke(&line, theme)))
            .when_some(card, |made, tone| card::dressed(made, tone, glass, theme))
            .ring_when(shown && !led, theme)
            .when(picked, |made| made.bg(theme.wash(Tone::Accent)))
            .when(led && !picked && card.is_none(), |made| made.bg(colors.hover))
            .chosen(picked || led, theme)
            .child(line)
            .children(inside.map(|inside| div().w_full().px(theme.space(Size::M)).pb(theme.space(Size::M)).child(inside)))
            .when(acts && renaming.is_none(), |made| {
                let id = row.id;
                made.cursor_pointer().when(!picked, |made| made.hover(move |style| match (card, over_slab) { (_, Some(slab)) => style.bg(slab), (Some(_), None) => style.border_color(colors.edge_over), (None, None) => style.bg(colors.hover).edged(colors.edge_over) })).on_activate(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    if let Some(item) = this.clicked(&id, window, cx) {
                        let how = How::from(event.modifiers(), cx);
                        match this.picks.tap(&id, event.click_count()) {
                            Tap::Double if doubles && how == How::Plain => cx.emit(ListDone::Double(id.clone())),
                            Tap::Spare if doubles && how == How::Plain => {}
                            _ => this.act(item, how, cx),
                        }
                    }
                }))
            });
        if card.is_some() { div().w_full().py(unit(if glass { SLAB_APART } else { CARD_APART } / 2.0)).child(made).into_any_element() } else { made.into_any_element() }
    }

    fn ask_later(&mut self, cx: &mut Context<Self>) {
        if self.fed.as_ref().is_some_and(|fed| fed.waiting) || self.rest.rows.is_some() {
            return;
        }
        if self.held.lacks() && !std::mem::replace(&mut self.asking, true) {
            let this = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = this.update(cx, |this, cx| this.ask(cx));
            });
        }
    }

    fn ask(&mut self, cx: &mut Context<Self>) {
        self.asking = false;
        if self.fed.as_ref().is_some_and(|fed| fed.waiting) {
            return;
        }
        for range in self.held.wanted(self.spec.total) {
            cx.emit(ListEvent::Need(range));
        }
    }
}

pub(crate) fn row_gone(window: &Window, cx: &mut App) {
    let handle = window.window_handle();
    let toast = crate::toast::Toast::new("row-gone", Word::RowGone.shared(Theme::of(cx).lang));
    cx.defer(move |cx| {
        toast.show_over(handle, cx);
    });
}

pub(crate) fn heading(group: &SharedString, title: SharedString, badge: SharedString, open: bool, theme: &Theme) -> Stateful<Div> {
    let colors = theme.colors;
    div()
        .id(SharedString::from(format!("head-{group}")))
        .role(Role::Button)
        .aria_label(title.clone())
        .aria_expanded(open)
        .w_full()
        .flex()
        .items_center()
        .gap(theme.space(Size::S))
        .px(theme.space(Size::S))
        .py(theme.space(Size::Xs))
        .rounded(theme.radius(Radius::Small))
        .sized(theme, Size::S)
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors.dim)
        .cursor_pointer()
        .hover(move |style| style.text_color(colors.text).edged(colors.edge_over))
        .child(Icon::new(if open { "chevron-down" } else { "chevron-right" }).size(Size::Xs).paint(Tone::Dim))
        .child(div().min_w_0().cut().child(title))
        .when(!badge.is_empty(), |made| made.child(Badge::text(badge)))
}

pub(crate) fn takes_files(made: Stateful<Div>, theme: &Theme, take: impl Fn(&ExternalPaths, &mut Window, &mut App) + 'static) -> Stateful<Div> {
    let over = theme.colors.accent;
    made.border(unit(1.5)).border_color(gpui::transparent_black()).rounded(theme.radius(Radius::Medium)).drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(over)).on_drop(take)
}

pub(crate) fn outside(there: Vec<(std::path::PathBuf, bool)>) -> Option<ExternalDragPayload> {
    (!there.is_empty()).then(|| ExternalDragPayload::Files(FileDragPaths::new(there)))
}

impl Render for List {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let fed = self.is_fed(window);
        let inner = fed || self.handle.contains_focused(window, cx);
        if fed {
            self.off_heads();
        }
        let reveal = self.follow(window, cx);
        self.carry_on(window, cx);
        self.glide_on(window, cx);
        if !inner {
            self.space_gone(cx);
        }
        self.keyboard = fed || inner && window.last_input_was_keyboard();
        self.claims = fed || self.handle.is_focused(window);
        let (sample, finish) = self.tail.sample(self.source(), &self.state, cx);
        let whole = div().id(("list", cx.entity_id())).role(Role::List).aria_label(self.spec.name.clone()).aria_size_of_set(self.spec.total).relative().w_full().min_w_0().when(self.ways.takes, |made| takes_files(made, &theme, cx.listener(|_, paths: &ExternalPaths, _, cx| cx.emit(ListDone::Files(paths.paths().to_vec())))));
        if self.spec.total == 0 && self.spec.groups.is_empty() {
            self.tall.set(None);
            return self.empty_view(whole, &theme, window, cx).child(finish);
        }
        let this = cx.entity().downgrade();
        let given = Rc::clone(&theme);
        let rows = gpui::list(self.state.clone(), move |item, window, cx| {
            this.update(cx, |this, cx| {
                let made = match this.items.get(item).copied() {
                    Some(Item::Head(group)) => this.heading(item, group, &given, cx),
                    Some(Item::Row(at)) => sample.mark(at, this.row(item, at, &given, window, cx)),
                    None => div().into_any_element(),
                };
                this.ask_later(cx);
                div().w_full().pb(unit(2.0)).child(made).into_any_element()
            })
            .unwrap_or_else(|_| div().into_any_element())
        });
        whole
            .map(|made| match self.spec.tallest {
                None => made.h_full().child(rows.size_full()),
                Some(tallest) => made.child(fitted(&self.state, rows, tallest, &self.tall)),
            })
            .child(finish)
            .children(reveal)
            .child(bar(&theme, &self.state, cx))
            .children(self.menu())
            .on_hover(cx.listener(|this, inside: &bool, _, cx| this.pointer(*inside, cx)))
            .capture_any_mouse_down(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.reveal = None;
                this.rest.acted = Some(clock(cx));
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                if this.acts.renaming.is_some() {
                    cx.stop_propagation();
                    this.renamed(false, window, cx);
                }
            }))
            .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                if event.keystroke.key == "space" {
                    this.space_up(cx);
                }
            }))
            .when(self.ways.sorts, |made| {
                made.on_drag_move(cx.listener(|this, event: &DragMoveEvent<Carried>, _, cx| this.carry_over(event, cx))).on_drop(cx.listener(|this, carried: &Carried, window, cx| this.carry_down(carried, window.mouse_position(), cx)))
            })
            .when(self.fed.is_none(), |made| made.track_focus(&self.handle.clone().tab_stop(lively(cx))))
            .when(self.fed.is_some(), |made| made.on_any_mouse_down(cx.listener(|this, _: &MouseDownEvent, window, cx| this.keep_box(window, cx))))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.handle.is_focused(window) && this.steer(&event.keystroke, window, cx) {
                    this.rest.acted = Some(clock(cx));
                    cx.stop_propagation();
                }
            }))
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod fed_tests;
