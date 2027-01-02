mod spec;

use std::{cell::RefCell, collections::{HashMap, HashSet}, rc::Rc};

use gpui::{
    AnyElement, App, AppContext, Bounds, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Pixels, Render, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Subscription,
    Toggled, Window, div, prelude::FluentBuilder, px,
};

use crate::{reach::Reached, 
    context_menu::{Menu, MenuGroup, MenuItem, MenuPicked, MenuSpec},
    control::{Cut, Edged, FADED, Lettered, Ring, Tip, even_digits, plain_key},
    empty::{Empty, EmptyKind},
    icon::Icon,
    popup::{notify_later, watch_bounds, watch_width},
    roll::Roll,
    stack::bar,
    text::Text,
    theme::{Radius, Size, Theme, Tone, lively, unit},
    toggle::track,
    words::Word,
};

pub use spec::{Switch, SwitchEvent, SwitchRow, SwitchTableSpec, Way};
use spec::{counted, first, said, step};

const WAY: f32 = 104.0;
const NAME: f32 = 176.0;
const ROW: f32 = 40.0;
const HEAD: f32 = 34.0;
const REACH: f32 = 28.0;
const DASH: f32 = 10.0;
const INDENT: f32 = 30.0;
const LARGE: f32 = 1.1;
const MOVES: [&str; 8] = ["left", "right", "up", "down", "home", "end", "pageup", "pagedown"];

type Spot = (SharedString, usize);

pub struct SwitchTable {
    spec: SwitchTableSpec,
    at: Option<Spot>,
    handles: HashMap<Spot, FocusHandle>,
    places: Rc<RefCell<HashMap<Spot, Bounds<Pixels>>>>,
    menu: Entity<Menu>,
    menu_for: Option<(Spot, SharedString)>,
    room: Pixels,
    roll: Roll,
    _heard: Subscription,
}

impl EventEmitter<SwitchEvent> for SwitchTable {}

fn way_width(font_scale: f32) -> f32 {
    WAY * font_scale.max(1.0)
}

struct Drawn {
    theme: Rc<Theme>,
    current: Option<(usize, usize)>,
    lively: bool,
}

impl SwitchTable {
    pub fn new(spec: SwitchTableSpec, cx: &mut Context<Self>) -> Self {
        let menu = cx.new(Menu::new);
        let heard = cx.subscribe(&menu, |this, _, picked: &MenuPicked, cx| this.picked(picked, cx));
        let mut roll = Roll::default();
        roll.lay(spec.rows.len(), cx);
        Self { spec, at: None, handles: HashMap::new(), places: Rc::default(), menu, menu_for: None, room: px(0.0), roll, _heard: heard }
    }

    pub fn respec(&mut self, spec: SwitchTableSpec, cx: &mut Context<Self>) {
        let rows: HashSet<_> = spec.rows.iter().map(|row| row.id.clone()).collect();
        self.handles.retain(|(row, _), _| rows.contains(row));
        self.places.borrow_mut().retain(|(row, _), _| rows.contains(row));
        self.spec = spec;
        self.roll.lay(self.spec.rows.len(), cx);
        if self.menu.read(cx).is_open() && let Some(((row, column), name)) = self.menu_for.clone()
            && let Some(at) = self.spec.rows.iter().position(|one| one.id == row)
        {
            let choices = self.choices(at, column, name);
            self.menu.update(cx, |menu, cx| menu.respec(choices, cx));
        }
        cx.notify();
    }

    pub fn focus_first(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let start = self.index().or_else(|| first(&self.spec.rows, self.spec.ways.len()));
        if let Some(at) = start {
            self.go(at, window, cx);
        }
        start.is_some()
    }

    fn index(&self) -> Option<(usize, usize)> {
        let (row, column) = self.at.as_ref()?;
        let at = self.spec.rows.iter().position(|one| one.id == *row)?;
        self.spec.rows[at].spots(self.spec.ways.len()).contains(column).then_some((at, *column))
    }

    fn entrance(&self, window: &Window) -> Option<(usize, usize)> {
        let top = self.roll.place().0;
        let ways = self.spec.ways.len();
        let is_held = self.at.as_ref().and_then(|spot| self.handles.get(spot)).is_some_and(|handle| handle.is_focused(window));
        let in_sight = || self.spec.rows.get(top..).and_then(|rows| first(rows, ways)).map(|(row, column)| (top + row, column));
        self.index().filter(|(row, _)| is_held || self.roll.shows(*row)).or_else(in_sight).or_else(|| first(&self.spec.rows, ways))
    }

    fn handle(&mut self, spot: Spot, cx: &mut App) -> FocusHandle {
        self.handles.entry(spot).or_insert_with(|| cx.focus_handle()).clone()
    }

    fn go(&mut self, (row, column): (usize, usize), window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.spec.rows.get(row).map(|one| one.id.clone()) else { return };
        let handle = self.handle((id.clone(), column), cx);
        self.at = Some((id, column));
        self.roll.reveal(row);
        window.focus(&handle, cx);
        cx.notify();
    }

    fn press(&mut self, id: &SharedString, column: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.spec.rows.iter().position(|one| one.id == *id) else { return };
        self.at = Some((id.clone(), column));
        let line = &self.spec.rows[row];
        let Some(way) = column.checked_sub(1) else {
            if line.opens {
                cx.emit(SwitchEvent::Open(id.clone()));
            }
            return;
        };
        match line.switches(way) {
            [] => {}
            [one] if one.is_blocked() => {}
            [one] => {
                let (switch, on) = (one.id.clone(), !one.on);
                self.turn(row, way, &switch, on, cx);
            }
            _ => self.open_menu(row, column, window, cx),
        }
    }

    fn turn(&mut self, row: usize, way: usize, switch: &SharedString, on: bool, cx: &mut Context<Self>) {
        let way_id = self.spec.ways.get(way).map(|one| one.id.clone()).unwrap_or_default();
        let Some(line) = self.spec.rows.get_mut(row) else { return };
        let Some(one) = line.cells.get_mut(way).and_then(|cell| cell.iter_mut().find(|one| one.id == *switch)) else { return };
        if one.on == on || on && one.is_blocked() {
            return;
        }
        one.on = on;
        cx.emit(SwitchEvent::Turn { row: line.id.clone(), way: way_id, switch: switch.clone(), on });
        cx.notify();
    }

    fn open_menu(&mut self, row: usize, column: usize, window: &mut Window, cx: &mut Context<Self>) {
        let lang = Theme::of(cx).lang;
        let line = &self.spec.rows[row];
        let spot = (line.id.clone(), column);
        let Some(place) = self.places.borrow().get(&spot).copied() else { return };
        let name = said(&self.spec, line, column - 1, lang);
        let spec = self.choices(row, column, name.clone());
        self.menu_for = Some((spot, name));
        self.menu.update(cx, |menu, cx| menu.toggle(spec, place, window, cx));
        cx.notify();
    }

    fn choices(&self, row: usize, column: usize, name: SharedString) -> MenuSpec {
        let items = self.spec.rows[row].switches(column - 1).iter().map(|one| {
            MenuItem::new(one.id.clone(), one.title.clone()).checked(one.on).stays().disabled(one.is_blocked() && !one.on).hint(one.blocked.clone())
        });
        MenuSpec::new(name, vec![MenuGroup::new(items.collect())])
    }

    fn picked(&mut self, picked: &MenuPicked, cx: &mut Context<Self>) {
        let (Some(((id, column), _)), Some(on)) = (self.menu_for.clone(), picked.1) else { return };
        let Some(row) = self.spec.rows.iter().position(|one| one.id == id) else { return };
        if let Some(way) = column.checked_sub(1) {
            self.turn(row, way, &picked.0, on, cx);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(at), Some(key)) = (self.index(), plain_key(event)) else { return };
        let focused = self.at.as_ref().and_then(|spot| self.handles.get(spot)).is_some_and(|handle| handle.is_focused(window));
        if !focused || event.keystroke.modifiers.shift {
            return;
        }
        if !MOVES.contains(&key) {
            return;
        }
        if let Some(next) = step(&self.spec.rows, self.spec.ways.len(), at, key) {
            self.go(next, window, cx);
        }
        cx.stop_propagation();
    }

    fn spot(&mut self, at: usize, column: usize, drawn: &Drawn, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = self.spec.rows[at].id.clone();
        let handle = self.handle((id.clone(), column), cx);
        let stop = drawn.current == Some((at, column));
        div()
            .id(SharedString::from(format!("{id}#{column}")))
            .ring(&drawn.theme)
            .when(drawn.lively, |made| {
                made.track_focus(&handle.tab_stop(stop))
                    .cursor_pointer()
                    .capture_key_down(|event: &KeyDownEvent, window, cx| {
                        if event.is_held && matches!(plain_key(event), Some("enter" | "space")) {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    })
                    .on_activate(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        cx.stop_propagation();
                        this.press(&id, column, window, cx);
                    }))
            })
    }

    fn name(&mut self, at: usize, drawn: &Drawn, cx: &mut Context<Self>) -> AnyElement {
        let theme = &drawn.theme;
        let line = &self.spec.rows[at];
        let (title, note, opens) = (line.title.clone(), line.note.clone(), line.opens);
        let icon = line.icon.clone().map(|icon| Icon::new(icon).size(Size::M).paint(Tone::Dim));
        let words = div()
            .min_w_0()
            .flex()
            .flex_col()
            .child(Text::plain("title", title.clone()).lines(1))
            .when(!note.is_empty(), |made| made.child(Text::plain("note", note).size(Size::S).paint(Tone::Dim).lines(1)));
        let group = SharedString::from(format!("name-{at}"));
        let more = div().flex_none().opacity(0.0).group_hover(group.clone(), |style| style.opacity(1.0)).child(Icon::new("chevron-right").size(Size::Xs).paint(Tone::Dim));
        let inside = div().min_w_0().flex().items_center().gap(theme.space(Size::M)).children(icon).child(words);
        if !opens {
            return div().min_w_0().px(theme.space(Size::Xs)).child(inside).into_any_element();
        }
        let tell = self.spec.opens.clone();
        self.spot(at, 0, drawn, cx)
            .group(group)
            .role(Role::Link)
            .aria_label(title)
            .when(!tell.is_empty(), |made| made.aria_description(tell))
            .min_w_0()
            .max_w_full()
            .flex()
            .items_center()
            .gap(theme.space(Size::Xs))
            .px(theme.space(Size::Xs))
            .py(theme.space(Size::Xs))
            .rounded(theme.radius(Radius::Small))
            .child(inside)
            .child(more)
            .into_any_element()
    }

    fn switch(&mut self, at: usize, way: usize, short: bool, drawn: &Drawn, cx: &mut Context<Self>) -> AnyElement {
        let theme = &drawn.theme;
        let colors = theme.colors;
        let line = &self.spec.rows[at];
        let label = said(&self.spec, line, way, theme.lang);
        let (id, switches) = (line.id.clone(), line.switches(way).to_vec());
        let words = self.spec.ways[way].short.clone();
        let spot = self.spot(at, way + 1, drawn, cx).aria_label(label).relative().flex().items_center().rounded_full();
        if let [one] = switches.as_slice() {
            let blocked = one.is_blocked() && !one.on;
            let tip: SharedString = if one.blocked.is_empty() { one.title.clone() } else { format!("{}\n{}", one.title, one.blocked).into() };
            return spot
                .role(Role::Switch)
                .aria_toggled(Toggled::from(one.on))
                .aria_disabled(blocked)
                .tip(tip, theme)
                .gap(theme.space(Size::Xs))
                .when(short, |made| made.h(theme.control_height(Size::S)).pl(theme.space(Size::Xs)).pr(theme.space(Size::M)).edged(colors.line).hover(move |style| style.bg(colors.hover)))
                .when(!short, |made| made.h(unit(REACH)).px(unit(5.0)).hover(move |style| style.bg(colors.hover)))
                .child(track(one.on, true, theme).when(blocked, |made| made.opacity(FADED)))
                .when(short, |made| made.child(div().sized(theme, Size::S).text_color(if one.on { colors.text } else { colors.dim }).child(words)))
                .into_any_element();
        }
        let (on, all) = counted(&switches);
        let open = self.menu.read(cx).is_open() && self.menu_for.as_ref().is_some_and(|((row, column), _)| *row == id && *column == way + 1);
        let places = Rc::clone(&self.places);
        let key = (id, way + 1);
        let lit = on > 0;
        spot.role(Role::Button)
            .aria_expanded(open)
            .h(theme.control_height(Size::S))
            .px(theme.space(Size::M))
            .gap(theme.space(Size::Xs))
            .bg(if lit { theme.wash(Tone::Accent) } else { colors.hover })
            .text_color(if lit { colors.accent } else { colors.dim })
            .hover(move |style| style.edged(colors.edge_over))
            .sized(theme, Size::S)
            .font_weight(FontWeight::MEDIUM)
            .font_features(even_digits())
            .when(short, |made| made.child(div().text_color(if lit { colors.text } else { colors.dim }).child(format!("{words} ·"))))
            .child(theme.lang.placed_of(on, all))
            .child(Icon::new("chevron-down").size(Size::Xs).paint(if lit { Tone::Accent } else { Tone::Dim }))
            .child(watch_bounds(move |bounds, _| {
                places.borrow_mut().insert(key, bounds);
            }))
            .into_any_element()
    }

    fn cell(&mut self, at: usize, way: usize, drawn: &Drawn, cx: &mut Context<Self>) -> AnyElement {
        let theme = &drawn.theme;
        let line = &self.spec.rows[at];
        let place = div().id(("cell", way)).role(Role::GridCell).w(unit(way_width(theme.font_scale))).flex_none().flex().justify_center().items_center();
        if line.switches(way).is_empty() {
            let label = said(&self.spec, line, way, theme.lang);
            let dash = div().w(unit(DASH)).h(unit(2.0)).rounded_full().bg(theme.colors.line_strong);
            return place.aria_label(label).child(dash).into_any_element();
        }
        place.child(self.switch(at, way, false, drawn, cx)).into_any_element()
    }

    fn row(&mut self, at: usize, narrow: bool, drawn: &Drawn, cx: &mut Context<Self>) -> AnyElement {
        let theme = &drawn.theme;
        let colors = theme.colors;
        let (ways, count) = (self.spec.ways.len(), self.spec.rows.len());
        let title = self.spec.rows[at].title.clone();
        let name = self.name(at, drawn, cx);
        let made = div()
            .id(("row", at))
            .role(Role::Row)
            .aria_label(title)
            .aria_position_in_set(at + 1)
            .aria_size_of_set(count)
            .w_full()
            .px(theme.space(Size::S))
            .rounded(theme.radius(Radius::Medium))
            .hover(move |style| style.bg(colors.hover));
        if narrow {
            let filled: Vec<_> = (0..ways).filter(|way| !self.spec.rows[at].switches(*way).is_empty()).collect();
            let chips: Vec<_> = filled.into_iter().map(|way| self.switch(at, way, true, drawn, cx)).collect();
            return made
                .flex()
                .flex_col()
                .gap(theme.space(Size::Xs))
                .py(theme.space(Size::S))
                .child(name)
                .child(div().flex().flex_wrap().gap(theme.space(Size::S)).pl(unit(INDENT)).children(chips))
                .into_any_element();
        }
        let cells: Vec<_> = (0..ways).map(|way| self.cell(at, way, drawn, cx)).collect();
        made.flex().items_center().min_h(unit(ROW)).py(theme.space(Size::Xs)).child(div().flex_1().min_w_0().flex().child(name)).children(cells).into_any_element()
    }

    fn head(&self, theme: &Rc<Theme>) -> impl IntoElement + use<> {
        let colors = theme.colors;
        let ways: Vec<_> = self.spec.ways.iter().enumerate().map(|(at, way)| {
            let words = if theme.font_scale > LARGE { &way.short } else { &way.title };
            div()
                .id(("way", at))
                .role(Role::ColumnHeader)
                .aria_label(way.title.clone())
                .w(unit(way_width(theme.font_scale)))
                .flex_none()
                .flex()
                .justify_center()
                .items_center()
                .gap(theme.space(Size::Xs))
                .tip(way.title.clone(), theme)
                .child(Icon::new(way.icon.clone()).size(Size::Xs).paint(Tone::Dim))
                .child(div().min_w_0().cut().child(words.clone()))
        }).collect();
        let name = div().id("who").role(Role::ColumnHeader).aria_label(self.spec.head.clone()).flex_1().min_w_0().pl(theme.space(Size::Xs)).cut().child(self.spec.head.clone());
        div()
            .id("head")
            .role(Role::Row)
            .flex_none()
            .w_full()
            .h(unit(HEAD))
            .px(theme.space(Size::S))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(colors.line)
            .sized(theme, Size::S)
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.dim)
            .child(name)
            .children(ways)
    }

    fn narrow(&self, scale: f32, font_scale: f32) -> bool {
        let least = NAME + WAY * self.spec.ways.len() as f32;
        f32::from(self.room) / scale < least * font_scale.max(1.0)
    }
}

impl Render for SwitchTable {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        if let Some(spot) = self.handles.iter().find(|(_, handle)| handle.is_focused(window)).map(|(spot, _)| spot.clone()) {
            self.at = Some(spot);
        }
        let current = self.entrance(window);
        let scale = f32::from(window.rem_size()) / 16.0;
        let room = self.room;
        let narrow = self.narrow(scale, theme.font_scale);
        let drawn = Drawn { theme: Rc::clone(&theme), current, lively: lively(cx) };
        let count = self.spec.rows.len();
        let content = if count == 0 {
            match &self.spec.empty {
                Some(empty) => empty(window, cx),
                None => Empty::new("empty", EmptyKind::Nothing, Word::Nothing.shared(theme.lang)).into_any_element(),
            }
        } else {
            let this = cx.entity().downgrade();
            let rows = self.roll.rows(move |at, _, cx| this.update(cx, |this, cx| this.row(at, narrow, &drawn, cx)).unwrap_or_else(|_| div().into_any_element()));
            let list = div().id("rows").size_full().child(rows.pt(theme.space(Size::Xs)).pb(theme.space(Size::L)));
            div().relative().flex_1().min_h_0().child(list).child(bar(&theme, &self.roll.state, cx)).into_any_element()
        };
        let head = (count > 0 && !narrow).then(|| self.head(&theme));
        let this = cx.entity().downgrade();
        div()
            .id(("switch-table", cx.entity_id()))
            .role(Role::Grid)
            .aria_label(self.spec.name.clone())
            .aria_size_of_set(count)
            .relative()
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .child(watch_width(move |width, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    if this.room != width {
                        this.room = width;
                        notify_later(cx);
                    }
                });
            }))
            .when(room > px(0.0), |made| made.children(head).child(content))
            .child(self.menu.clone())
            .on_key_down(cx.listener(Self::key))
    }
}

#[cfg(test)]
mod tests;
