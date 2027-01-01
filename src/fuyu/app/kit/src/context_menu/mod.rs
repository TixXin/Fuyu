mod keys;
mod spec;

use std::rc::Rc;

use gpui::{AnyElement, App, AppContext, Bounds, Context, ElementId, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent, Keystroke, MouseButton, MouseDownEvent, ParentElement, Pixels, Render, RenderOnce, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription, Toggled, Window, div, prelude::FluentBuilder};
use gpui_base::input::{Input as Editor, InputEvent, InputState};

use crate::{reach::Reached, button::Button, control::{Choose, Cut, FADED, Lettered, Outlined, Press, plain_key}, empty::{Empty, EmptyKind}, icon::{Icon, IconSource}, input::dress, paste_hold::InTurn, popup::{give_back, height, menu_room, popup, watch_bounds}, shortcut::TYPING, strip::{StripButton, SwapIcon}, theme::{Radius, Size, Theme, Tone, unit}, words::Word};

pub use spec::{MenuGroup, MenuItem, MenuShortcut, MenuSpec};
use keys::KeyPass;
use spec::{Binding, found};
use crate::shortcut::picking::{Picking, interactive};

#[derive(Clone, Debug, PartialEq)]
pub struct MenuPicked(pub SharedString, pub Option<bool>);

struct Open {
    picking: Rc<Picking>,
    spec: MenuSpec,
    original: Option<MenuSpec>,
    place: Bounds<Pixels>,
    path: Vec<SharedString>,
    at: Option<usize>,
    reselect: bool,
    reserved: Vec<Keystroke>,
    release_keys: Option<Subscription>,
    search: Option<Entity<InputState>>,
    before: Option<FocusHandle>,
    button: Option<Bounds<Pixels>>,
    _heard: Vec<Subscription>,
}

impl Open {
    fn shown(&self, cx: &App) -> Vec<(SharedString, MenuItem)> {
        let query = self.search.as_ref().map(|search| search.read(cx).value()).unwrap_or_default();
        self.spec.page(&self.path).map(|(groups, _)| found(groups, &query)).unwrap_or_default()
    }

    fn retain_path(&mut self, spec: &MenuSpec) -> bool {
        let mut before = self.spec.groups.as_slice();
        let mut after = spec.groups.as_slice();
        for (depth, id) in self.path.iter().enumerate() {
            let pair = spec::branch(before, id).zip(spec::branch(after, id));
            let Some((old, new)) = pair.filter(|(old, new)| old.label == new.label) else {
                self.path.truncate(depth);
                return false;
            };
            before = &old.inside;
            after = &new.inside;
        }
        true
    }
}

pub struct Menu {
    open: Option<Open>,
    handle: FocusHandle,
    scroll: ScrollHandle,
    revision: usize,
}

impl EventEmitter<MenuPicked> for Menu {}

impl Focusable for Menu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.handle.clone()
    }
}

impl Menu {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self { open: None, handle: cx.focus_handle(), scroll: ScrollHandle::new(), revision: 0 }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn open(&mut self, spec: MenuSpec, place: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if !interactive(window, cx) {
            return;
        }
        if spec.groups.iter().all(|group| group.items.is_empty()) {
            self.close(window, cx);
            return;
        }
        let before = self.take_open(window, cx).map_or_else(|| window.focused(cx), |open| open.before);
        let mut heard = Vec::new();
        let search = spec.search.then(|| cx.new(|cx| crate::input::search_state(window, cx)));
        if let Some(search) = &search {
            keys::bind_search(cx);
            heard.push(cx.subscribe(search, |this, source, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) && this.open.as_ref().and_then(|open| open.search.as_ref()) == Some(&source) {
                    this.new_rows(cx);
                    this.point(0, true, cx);
                }
            }));
            search.update(cx, |search, cx| search.focus(window, cx));
        } else {
            window.focus(&self.handle, cx);
        }
        let at = (search.is_some() || window.last_input_was_keyboard()).then_some(0);
        let mut reserved = Vec::new();
        spec.reserve_page_keys(&mut reserved);
        let picking = Self::begin(window, cx, &mut heard);
        self.open = Some(Open { picking, spec, original: None, place, path: Vec::new(), at, reselect: false, reserved, release_keys: None, search, before, button: None, _heard: heard });
        self.new_rows(cx);
    }

    pub fn toggle(&mut self, spec: MenuSpec, button: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_open() {
            self.close(window, cx);
            return;
        }
        self.open(spec, button, window, cx);
        if let Some(open) = &mut self.open {
            open.button = Some(button);
        }
    }

    pub fn respec(&mut self, spec: MenuSpec, cx: &mut Context<Self>) {
        let Some(open) = &mut self.open else {
            return;
        };
        if open.original.as_ref().unwrap_or(&open.spec) == &spec {
            return;
        }
        let selected = open.at.and_then(|at| open.shown(cx).into_iter().nth(at));
        let lost = !open.retain_path(&spec) || open.spec.name != spec.name;
        spec.reserve_page_keys(&mut open.reserved);
        open.spec = spec;
        open.original = None;
        let at = selected.as_ref().filter(|_| !lost).and_then(|old| open.shown(cx).iter().position(|row| row == old));
        open.at = at;
        open.reselect |= lost || selected.is_some() && at.is_none();
        self.new_rows(cx);
        if let Some(at) = at {
            self.scroll.scroll_to_item(at);
        }
    }

    fn new_rows(&mut self, cx: &mut Context<Self>) {
        self.scroll = ScrollHandle::new();
        self.revision = self.revision.wrapping_add(1);
        cx.notify();
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !interactive(window, cx) {
            return;
        }
        let Some(open) = self.take_open(window, cx) else {
            return;
        };
        drop(open.picking);
        let inside = self.handle.contains_focused(window, cx) || open.search.as_ref().is_some_and(|search| search.focus_handle(cx).is_focused(window));
        if inside {
            match open.before {
                Some(before) => give_back(before, window, cx),
                None => window.blur(cx),
            }
        }
        cx.notify();
    }

    fn shown(&self, cx: &App) -> Vec<(SharedString, MenuItem)> {
        self.open.as_ref().map(|open| open.shown(cx)).unwrap_or_default()
    }

    fn point(&mut self, at: usize, reveal: bool, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.open
            && (open.at != Some(at) || open.reselect)
        {
            open.at = Some(at);
            open.reselect = false;
            cx.notify();
        }
        if reveal {
            self.scroll.scroll_to_item(at);
        }
    }

    fn turn(&mut self, path: Vec<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.open else {
            return;
        };
        let back = open.path.get(path.len()).cloned();
        open.path = path;
        open.at = None;
        if let Some(search) = open.search.clone() {
            search.update(cx, |search, cx| search.set_value("", window, cx));
        }
        self.new_rows(cx);
        let at = back.and_then(|id| self.shown(cx).iter().position(|(_, item)| item.id == id)).unwrap_or(0);
        self.point(at, true, cx);
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(mut path) = self.open.as_ref().map(|open| open.path.clone()) else {
            return false;
        };
        let there = path.pop().is_some();
        if there {
            self.turn(path, window, cx);
        }
        there
    }

    fn pick(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, item)) = self.shown(cx).into_iter().nth(at) else {
            return;
        };
        if item.disabled || self.open.as_ref().is_none_or(|open| !open.spec.identifiable(&item)) {
            return;
        }
        if !item.inside.is_empty() {
            if let Some(path) = self.open.as_ref().and_then(|open| way(&open.spec.groups, &item.id)) {
                self.turn(path, window, cx);
            }
            return;
        }
        self.choose(item, Some(at), window, cx);
    }

    fn choose(&mut self, item: MenuItem, at: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.open else {
            return;
        };
        if item.danger && (open.reselect || !at.is_some_and(|at| keys::visible(&self.scroll, at))) {
            return;
        }
        let picked = MenuPicked(item.id, item.checked.map(|checked| !checked));
        if item.stays {
            if picked.1.is_some() {
                open.original.get_or_insert_with(|| open.spec.clone());
                if let Some(item) = enabled(&mut open.spec.groups, &picked.0) {
                    item.checked = picked.1;
                }
            }
            if let Some(at) = at {
                self.point(at, false, cx);
            }
            cx.notify();
        } else {
            self.close(window, cx);
        }
        cx.emit(picked);
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let shown = self.shown(cx);
        let count = shown.len();
        let Some(open) = self.open.as_ref().filter(|_| count > 0) else {
            return;
        };
        let start = open.at.map_or(if forward { count - 1 } else { 0 }, |at| at.min(count - 1));
        let next = (1..=count).map(|step| if forward { (start + step) % count } else { (start + count * 2 - step) % count }).find(|at| !shown[*at].1.disabled);
        if let Some(next) = next {
            self.point(next, true, cx);
        }
    }

    pub fn key(&mut self, stroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.handle_key(stroke, KeyPass::Down { repeated: false }, window, cx)
    }

    fn handle_key(&mut self, stroke: &Keystroke, pass: KeyPass, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(open) = &self.open else {
            return false;
        };
        let before_buttons = matches!(pass, KeyPass::BeforeButtons);
        let repeated = matches!(pass, KeyPass::Down { repeated: true });
        if before_buttons && !open.reserves(stroke) {
            return false;
        }
        if open.search.as_ref().is_some_and(|search| search.read(cx).is_composing()) {
            return false;
        }
        let searching = open.search.as_ref().is_some_and(|search| search.focus_handle(cx).is_focused(window));
        if !searching && !self.handle.is_focused(window) || searching && before_buttons && stroke.key_char.is_some() {
            return false;
        }
        let at = open.at;
        if !searching || !keys::editing(stroke) {
            match open.binding(stroke, cx) {
                Binding::Hit(item) if before_buttons && item.danger => return false,
                Binding::Hit(item) => {
                    if !repeated || !item.danger {
                        let at = if item.danger { open.shown(cx).iter().position(|(_, row)| row == item) } else { None };
                        self.choose(item.clone(), at, window, cx);
                    }
                    return true;
                }
                Binding::Blocked => return true,
                Binding::Miss => {}
            }
        }
        let held = stroke.modifiers;
        if before_buttons || held.control || held.alt || held.platform || held.function {
            return false;
        }
        match stroke.key.as_str() {
            "down" => self.step(true, cx),
            "up" => self.step(false, cx),
            "tab" => self.close(window, cx),
            "escape" => {
                if !self.back(window, cx) {
                    self.close(window, cx);
                }
            }
            "enter" | "space" if !searching || stroke.key == "enter" => {
                if let Some(at) = at.filter(|_| !repeated) {
                    self.pick(at, window, cx);
                }
            }
            _ if searching => return false,
            "left" | "backspace" => {
                self.back(window, cx);
            }
            "right" => {
                if let Some(at) = at.filter(|at| self.shown(cx).get(*at).is_some_and(|(_, item)| !item.inside.is_empty())) {
                    self.pick(at, window, cx);
                }
            }
            "home" | "end" => {
                if let Some(open) = &mut self.open {
                    open.at = None;
                }
                self.step(stroke.key == "home", cx);
            }
            letter if letter.chars().count() == 1 => {
                let shown = self.shown(cx);
                let start = at.unwrap_or(shown.len().saturating_sub(1));
                let next = (1..=shown.len()).map(|step| (start + step) % shown.len()).find(|at| !shown[*at].1.disabled && shown[*at].1.label.to_lowercase().starts_with(letter));
                if let Some(next) = next {
                    self.point(next, true, cx);
                }
            }
            _ => {}
        }
        true
    }

    fn row((at, count): (usize, usize), item: MenuItem, here: bool, columns: (bool, bool), theme: &Theme, cx: &Context<Self>, revision: usize) -> AnyElement {
        let colors = theme.colors;
        let folds = !item.inside.is_empty();
        let keys = item.keys();
        let words = if item.danger { theme.tone(Tone::Danger) } else { colors.text };
        div()
            .id(("item", at))
            .role(match (item.checked, item.stays) {
                (Some(_), true) => Role::MenuItemCheckBox,
                (Some(_), false) => Role::MenuItemRadio,
                _ => Role::MenuItem,
            })
            .aria_label(item.label.clone())
            .aria_position_in_set(at + 1)
            .aria_size_of_set(count)
            .aria_disabled(item.disabled)
            .when_some(item.checked, |made, checked| made.aria_toggled(Toggled::from(checked)))
            .when(folds, |made| made.aria_expanded(false))
            .when(!item.hint.is_empty(), |made| made.aria_description(item.hint.clone()))
            .when(!keys.is_empty(), |made| made.aria_keyshortcuts(keys.clone()))
            .when(here, |made| made.aria_active_descendant().bg(if item.danger { theme.wash(Tone::Danger) } else { colors.press }))
            .flex()
            .items_center()
            .gap(theme.space(Size::M))
            .px(theme.space(Size::M))
            .py(unit(5.0))
            .rounded(theme.radius(Radius::Small))
            .chosen(here, theme)
            .text_color(words)
            .when(columns.0, |made| made.child(div().w(theme.icon_size(Size::S)).flex_none().children(match (item.checked, item.stays) {
                (Some(true), true) => Some(("square-check", Tone::Accent)),
                (Some(false), true) => Some(("square", Tone::Dim)),
                (Some(true), false) => Some(("check", Tone::Accent)),
                _ => None,
            }.map(|(icon, tone)| Icon::new(icon).size(Size::S).paint(tone)).or_else(|| item.icon.clone().filter(|_| !columns.1).map(|icon| Icon::new(icon).size(Size::S))))))
            .when(columns.1, |made| made.child(div().w(theme.icon_size(Size::S)).flex_none().children(item.icon.map(|icon| Icon::new(icon).size(Size::S)))))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().cut().child(item.label))
                    .when(!item.hint.is_empty(), |made| made.child(div().sized(theme, Size::Xs).text_color(colors.dim).child(item.hint))),
            )
            .when(!item.note.is_empty(), |made| made.child(div().flex_none().pl(theme.space(Size::L)).sized(theme, Size::S).text_color(colors.dim).child(item.note)))
            .when(!keys.is_empty(), |made| made.child(div().flex_none().pl(theme.space(Size::L)).sized(theme, Size::S).text_color(colors.dim).child(keys)))
            .when(folds, |made| made.child(Icon::new("chevron-right").size(Size::S).paint(Tone::Dim)))
            .when(item.disabled, |made| made.opacity(FADED))
            .when(!item.disabled, |made| {
                made.cursor_pointer().on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if this.revision == revision {
                        this.point(at, false, cx);
                    }
                })).on_activate(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    if this.revision == revision {
                        this.point(at, false, cx);
                        this.pick(at, window, cx);
                    }
                }))
            })
            .into_any_element()
    }
}

fn way(groups: &[MenuGroup], id: &SharedString) -> Option<Vec<SharedString>> {
    for item in groups.iter().flat_map(|group| &group.items).filter(|item| !item.disabled && !item.inside.is_empty()) {
        if item.id == *id {
            return Some(vec![id.clone()]);
        }
        if let Some(mut rest) = way(&item.inside, id) {
            rest.insert(0, item.id.clone());
            return Some(rest);
        }
    }
    None
}

fn enabled<'a>(groups: &'a mut [MenuGroup], id: &SharedString) -> Option<&'a mut MenuItem> {
    for item in groups.iter_mut().flat_map(|group| &mut group.items).filter(|item| !item.disabled) {
        if item.inside.is_empty() {
            if item.id == *id {
                return Some(item);
            }
        } else if let Some(found) = enabled(&mut item.inside, id) {
            return Some(found);
        }
    }
    None
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !interactive(window, cx) { return div(); }
        self.reserve_shortcuts(window, cx);
        let Some(open) = &self.open else {
            return div();
        };
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let menu = cx.weak_entity();
        let dismiss = open.picking.current();
        let top = crate::theme::popup_layer(cx, move |window, cx| {
            if dismiss() {
                drop(menu.update(cx, |menu, cx| menu.close(window, cx)));
            }
        });
        let (place, at, search) = (open.place, open.at, open.search.clone());
        let name = open.spec.name.clone();
        let parent = open.spec.page(&open.path).and_then(|(_, parent)| parent.map(|item| item.label.clone()));
        let shown = self.shown(cx);
        let count = shown.len();
        let any = |has: fn(&MenuItem) -> bool| shown.iter().any(|(_, item)| has(item));
        let columns = (any(|item| item.checked.is_some() || item.icon.is_some()), any(|item| item.checked.is_some() && item.icon.is_some()));
        let field = search.as_ref().map(|search| {
            dress(search, &theme, &Word::Search.shared(theme.lang), &Word::Search.shared(theme.lang), false, cx);
            div()
                .flex()
                .items_center()
                .gap(theme.space(Size::S))
                .h(theme.control_height(Size::L))
                .px(theme.space(Size::L))
                .border_b_1()
                .border_color(colors.line)
                .child(Icon::new("search").size(Size::S).paint(Tone::Dim))
                .child(div().flex_1().min_w_0().when(!search.read(cx).is_composing(), |field| field.key_context(keys::SEARCH)).pasted_in_turn().child(Editor::new(search)))
        });
        let above = field.is_some();
        let back = open.picking.current();
        let heading = parent.map(|title| {
            div()
                .id("back")
                .role(Role::Button)
                .aria_label(format!("{} {title}", Word::Back.text(theme.lang)))
                .flex()
                .items_center()
                .gap(theme.space(Size::S))
                .h(theme.control_height(Size::M))
                .px(theme.space(Size::M))
                .border_b_1()
                .border_color(colors.line)
                .text_color(colors.dim)
                .cursor_pointer()
                .hover(move |style| style.text_color(colors.text))
                .child(Icon::new("chevron-left").size(Size::S))
                .child(div().min_w_0().cut().child(title))
                .on_activate(cx.listener(move |this, _, window, cx| {
                    if back() { this.back(window, cx); }
                }))
        });
        let taken = [above.then(|| theme.control_height(Size::L)), heading.is_some().then(|| theme.control_height(Size::M))].into_iter().flatten().map(|height| height.to_pixels(window.rem_size())).fold(gpui::px(0.0), |sum, one| sum + one);
        let tallest = if open.button.is_some() { menu_room(place, window, cx) } else { height(window, cx) } - taken;
        let body = if shown.is_empty() {
            Empty::new("none", EmptyKind::NoMatch, "").into_any_element()
        } else {
            let mut last: Option<SharedString> = None;
            let mut rows = Vec::with_capacity(count);
            let starts: Vec<bool> = starts(open, &shown, search.as_ref().is_some_and(|search| !search.read(cx).value().is_empty()));
            for (place, (title, item)) in shown.into_iter().enumerate() {
                let new = last.as_ref() != Some(&title) || starts[place];
                let line = new && place > 0;
                let words = (new && !title.is_empty()).then(|| div().px(theme.space(Size::M)).pt(theme.space(Size::Xs)).pb(unit(2.0)).sized(&theme, Size::Xs).text_color(colors.faint).child(title.clone()));
                last = Some(title);
                rows.push(div().flex().flex_col().when(line, |made| made.child(div().h(unit(1.0)).my(unit(4.0)).bg(colors.line))).children(words).child(Self::row((place, count), item, at == Some(place), columns, &theme, cx, self.revision)));
            }
            div().id(("items", self.revision)).role(Role::Menu).aria_label(name).aria_size_of_set(count).p(unit(4.0)).max_h(tallest.max(gpui::px(0.0))).overflow_y_scroll().track_scroll(&self.scroll).children(rows).into_any_element()
        };
        let (outside, down, protect) = (open.picking.current(), open.picking.current(), open.picking.current());
        let sheet = div()
            .id("menu")
            .key_context(TYPING)
            .track_focus(&self.handle)
            .min_w(unit(180.0).to_pixels(window.rem_size()).min(crate::popup::inner_width(window, cx)))
            .flex()
            .flex_col()
            .children(field)
            .children(heading)
            .child(body)
            .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                if outside() && top() && this.open.as_ref().is_some_and(|open| open.button.is_none_or(|button| !button.contains(&event.position))) {
                    this.close(window, cx);
                }
            }))
            .capture_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if down() && !event.prefer_character_input && this.handle_key(&event.keystroke, KeyPass::Down { repeated: event.is_held }, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if protect() && let Some(open) = &this.open && keys::protect(open, event, window, cx) {
                    cx.stop_propagation();
                }
            }));
        div().child(popup(&theme, place, 360.0, sheet, window, cx))
    }
}

fn starts(open: &Open, shown: &[(SharedString, MenuItem)], searching: bool) -> Vec<bool> {
    let firsts: Vec<&SharedString> = if searching { Vec::new() } else { open.spec.page(&open.path).map(|(groups, _)| groups.iter().filter_map(|group| group.items.first()).map(|item| &item.id).collect()).unwrap_or_default() };
    shown.iter().map(|(_, item)| firsts.contains(&&item.id)).collect()
}

pub type MenuOf = Rc<dyn Fn(&mut Window, &mut App) -> MenuSpec>;

struct Kept {
    menu: Entity<Menu>,
    target: Bounds<Pixels>,
    pick: Option<Choose<MenuPicked>>,
}

fn kept(id: &ElementId, pick: Option<Choose<MenuPicked>>, window: &mut Window, cx: &mut App) -> Entity<Kept> {
    let state = window.use_keyed_state((id.clone(), "menu"), cx, |window, cx| {
        let menu = cx.new(Menu::new);
        cx.subscribe_in(&menu, window, |kept: &mut Kept, _, picked: &MenuPicked, window, cx| {
            if let Some(pick) = kept.pick.clone() {
                let picked = picked.clone();
                window.defer(cx, move |window, cx| pick(picked, window, cx));
            }
        })
        .detach();
        Kept { menu, target: Bounds::default(), pick: None }
    });
    state.update(cx, |state, _| state.pick = pick);
    state
}

fn spot(kept: &Entity<Kept>) -> impl IntoElement {
    let watched = kept.downgrade();
    watch_bounds(move |bounds, cx| {
        let _ = watched.update(cx, |kept, _| kept.target = bounds);
    })
}

pub(crate) fn asks_for_menu(stroke: &Keystroke) -> bool {
    let held = stroke.modifiers;
    let bare = !held.control && !held.alt && !held.platform;
    bare && (stroke.key == "f10" && held.shift || matches!(stroke.key.as_str(), "menu" | "contextmenu" | "apps"))
}

#[derive(IntoElement)]
pub struct ContextMenu {
    id: ElementId,
    menu: MenuOf,
    child: AnyElement,
    on_pick: Option<Choose<MenuPicked>>,
}

impl ContextMenu {
    pub fn new(id: impl Into<ElementId>, menu: impl Fn(&mut Window, &mut App) -> MenuSpec + 'static, child: impl IntoElement) -> Self {
        Self { id: id.into(), menu: Rc::new(menu), child: child.into_any_element(), on_pick: None }
    }

    pub fn on_pick(mut self, pick: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(move |picked, window, cx| pick(picked.0, window, cx)));
        self
    }
}

impl RenderOnce for ContextMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if !interactive(window, cx) {
            return div().id(self.id).relative().min_w_0().child(self.child);
        }
        let state = kept(&self.id, self.on_pick, window, cx);
        let menu = state.read(cx).menu.clone();
        if menu.read(cx).is_open() {
            let spec = (self.menu)(window, cx);
            menu.update(cx, |menu, cx| menu.respec(spec, cx));
        }
        let (by_mouse, by_key) = ((menu.clone(), Rc::clone(&self.menu)), (menu.clone(), self.menu, state.clone()));
        div()
            .id(self.id)
            .relative()
            .min_w_0()
            .child(spot(&state))
            .child(self.child)
            .child(menu)
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                cx.stop_propagation();
                let spec = (by_mouse.1)(window, cx);
                by_mouse.0.update(cx, |menu, cx| menu.open(spec, Bounds::new(event.position, gpui::Size::default()), window, cx));
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let (menu, made, state) = &by_key;
                use crate::input::{EditorFocus, editor_focus};
                if menu.read(cx).is_open() || event.prefer_character_input {
                    return;
                }
                let focus = editor_focus(window, cx);
                let stroke = &event.keystroke;
                if focus == EditorFocus::Composing {
                    return;
                }
                if asks_for_menu(stroke) {
                    cx.stop_propagation();
                    let target = state.read(cx).target;
                    let spec = made(window, cx);
                    menu.update(cx, |menu, cx| menu.open(spec, target, window, cx));
                    return;
                }
                let editing = !matches!(focus, EditorFocus::Floor | EditorFocus::Control);
                if editing && keys::editing(stroke) {
                    return;
                }
                let spec = made(window, cx);
                match spec.binding(stroke, cfg!(target_os = "macos"), &spec.groups) {
                    Binding::Hit(item) => {
                        cx.stop_propagation();
                        if !item.danger || !event.is_held && !editing {
                            let picked = MenuPicked(item.id.clone(), item.checked.map(|checked| !checked));
                            menu.update(cx, |_, cx| cx.emit(picked));
                        }
                    }
                    Binding::Blocked => cx.stop_propagation(),
                    Binding::Miss => {}
                }
            })
    }
}

#[derive(IntoElement)]
pub struct MenuButton {
    id: ElementId,
    name: SharedString,
    label: SharedString,
    icon: IconSource,
    size: Size,
    in_the_strip: bool,
    tip: SharedString,
    swap: Option<(IconSource, bool)>,
    menu: MenuOf,
    on_press: Option<Press>,
    on_pick: Option<Choose<MenuPicked>>,
}

impl MenuButton {
    pub fn new(id: impl Into<ElementId>, menu: impl Fn(&mut Window, &mut App) -> MenuSpec + 'static) -> Self {
        Self { id: id.into(), name: SharedString::default(), label: SharedString::default(), icon: "ellipsis".into(), size: Size::M, in_the_strip: false, tip: SharedString::default(), swap: None, menu: Rc::new(menu), on_press: None, on_pick: None }
    }

    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    pub fn icon(mut self, icon: impl Into<IconSource>) -> Self {
        self.icon = icon.into();
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn in_the_strip(mut self) -> Self {
        self.in_the_strip = true;
        self
    }

    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = tip.into();
        self
    }

    pub fn swaps(mut self, other: impl Into<IconSource>, shown: bool) -> Self {
        self.swap = Some((other.into(), shown));
        self
    }

    pub fn on_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(press));
        self
    }

    pub fn on_pick(mut self, pick: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(move |picked, window, cx| pick(picked.0, window, cx)));
        self
    }

    pub fn on_choice(mut self, pick: impl Fn(MenuPicked, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(pick));
        self
    }
}

fn strip_icon(icon: IconSource, swap: Option<(IconSource, bool)>) -> impl Fn(f32) -> AnyElement {
    move |scale| match swap.clone() {
        Some((other, second)) => SwapIcon { icons: [icon.clone(), other], second, scale }.into_any_element(),
        None => Icon::new(icon.clone()).size(Size::M).scale(scale).paint(Tone::Dim).into_any_element(),
    }
}

impl RenderOnce for MenuButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let name = if self.name.is_empty() { Word::Others.shared(theme.lang) } else { self.name };
        if !interactive(window, cx) && self.in_the_strip {
            let button = StripButton::new("more", name, strip_icon(self.icon, self.swap));
            return div().id(self.id).relative().flex_none().w_full().child(button);
        }
        if !interactive(window, cx) {
            let button = if self.label.is_empty() { Button::icon_only("more", self.icon, name) } else { Button::new("more", self.label).icon(self.icon) };
            return div().id(self.id).relative().flex_none().child(button.size(self.size));
        }
        let state = kept(&self.id, self.on_pick, window, cx);
        let menu = state.read(cx).menu.clone();
        let current = menu.read(cx).open.as_ref().map(|open| open.picking.current());
        let open = current.is_some();
        if open {
            let spec = (self.menu)(window, cx);
            menu.update(cx, |menu, cx| menu.respec(spec, cx));
        }
        let (made, on, shown) = (self.menu, state.clone(), menu.clone());
        let press = move |window: &mut Window, cx: &mut App| {
            if open != shown.read(cx).is_open() || current.as_ref().is_some_and(|live| !live()) {
                return;
            }
            let spec = made(window, cx);
            let target = on.read(cx).target;
            shown.update(cx, |menu, cx| menu.toggle(spec, target, window, cx));
        };
        let icon = self.icon;
        let by_key = (self.on_press.is_some() && !open).then(|| press.clone());
        let button = if self.in_the_strip {
            let drawn = strip_icon(icon, self.swap);
            let tip = if self.tip.is_empty() { name.clone() } else { self.tip };
            let button = StripButton::new("more", name, drawn).tip(if open { SharedString::default() } else { tip });
            let button = match self.on_press {
                Some(main) => button.on_press(move |window, cx| main(window, cx)).on_second_press(press),
                None => button.expanded(open).on_press(press),
            };
            button.into_any_element()
        } else {
            let button = if self.label.is_empty() { Button::icon_only("more", icon, name) } else { Button::new("more", self.label).icon(icon) };
            button.size(self.size).expanded(open).on_press(press).into_any_element()
        };
        div().id(self.id).relative().flex_none().when(self.in_the_strip, Styled::w_full).child(spot(&state)).child(menu).child(button)
            .when_some(by_key, |made, press| made.on_key_down(move |event: &KeyDownEvent, window, cx| {
                if plain_key(event) == Some("down") {
                    cx.stop_propagation();
                    press(window, cx);
                }
            }))
    }
}

#[cfg(test)]
mod tests;
