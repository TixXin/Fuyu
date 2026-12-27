mod spec;

use std::rc::Rc;

use gpui::{AnyElement, App, AppContext, Bounds, Context, ElementId, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent, Keystroke, MouseButton, MouseDownEvent, ParentElement, Pixels, Render, RenderOnce, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription, Toggled, Window, div, prelude::FluentBuilder};
use gpui_base::input::{Enter, Escape, Input as Editor, InputEvent, InputState, MoveDown, MoveUp};

use crate::{button::Button, control::{Choose, FADED, Lettered, Outlined, Press}, empty::{Empty, EmptyKind}, icon::{Icon, IconSource}, input::dress, paste_hold::InTurn, popup::{give_back, height, menu_room, popup, watch_bounds}, shortcut::TYPING, strip::{StripButton, SwapIcon}, theme::{Radius, Size, Theme, Tone, unit}, words::Word};

pub use spec::{MenuGroup, MenuItem, MenuSpec};
use spec::found;

#[derive(Clone, Debug, PartialEq)]
pub struct MenuPicked(pub SharedString, pub Option<bool>);

struct Open {
    spec: MenuSpec,
    place: Bounds<Pixels>,
    path: Vec<SharedString>,
    at: Option<usize>,
    search: Option<Entity<InputState>>,
    before: Option<FocusHandle>,
    button: Option<Bounds<Pixels>>,
    _heard: Vec<Subscription>,
}

pub struct Menu {
    open: Option<Open>,
    handle: FocusHandle,
    scroll: ScrollHandle,
}

impl EventEmitter<MenuPicked> for Menu {}

impl Focusable for Menu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.handle.clone()
    }
}

impl Menu {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self { open: None, handle: cx.focus_handle(), scroll: ScrollHandle::new() }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn open(&mut self, spec: MenuSpec, place: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if spec.groups.iter().all(|group| group.items.is_empty()) {
            return;
        }
        let before = self.open.take().map_or_else(|| window.focused(cx), |open| open.before);
        let mut heard = vec![cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.close(window, cx);
            }
        })];
        let search = spec.search.then(|| cx.new(|cx| crate::input::search_state(window, cx)));
        if let Some(search) = &search {
            heard.push(cx.subscribe(search, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.point(0, true, cx);
                }
            }));
            search.update(cx, |search, cx| search.focus(window, cx));
        } else {
            window.focus(&self.handle, cx);
        }
        self.scroll = ScrollHandle::new();
        let at = (search.is_some() || window.last_input_was_keyboard()).then_some(0);
        self.open = Some(Open { spec, place, path: Vec::new(), at, search, before, button: None, _heard: heard });
        cx.notify();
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
        if let Some(open) = self.open.as_mut().filter(|open| open.spec != spec) {
            while !open.path.is_empty() && spec.page(&open.path).is_none() {
                open.path.pop();
            }
            open.spec = spec;
            cx.notify();
        }
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.open.take() else {
            return;
        };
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
        let Some(open) = &self.open else {
            return Vec::new();
        };
        let query = open.search.as_ref().map(|search| search.read(cx).value()).unwrap_or_default();
        open.spec.page(&open.path).map(|(groups, _)| found(groups, &query)).unwrap_or_default()
    }

    fn point(&mut self, at: usize, reveal: bool, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.open
            && open.at != Some(at)
        {
            open.at = Some(at);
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
        self.scroll = ScrollHandle::new();
        if let Some(search) = open.search.clone() {
            search.update(cx, |search, cx| search.set_value("", window, cx));
        }
        let at = back.and_then(|id| self.shown(cx).iter().position(|(_, item)| item.id == id)).unwrap_or(0);
        self.point(at, true, cx);
        cx.notify();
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
        if item.disabled {
            return;
        }
        if !item.inside.is_empty() {
            if let Some(path) = self.open.as_ref().and_then(|open| way(&open.spec.groups, &item.id)) {
                self.turn(path, window, cx);
            }
            return;
        }
        self.choose(item.id, Some(at), window, cx);
    }

    fn choose(&mut self, id: SharedString, at: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.open.as_mut().and_then(|open| enabled(&mut open.spec.groups, &id)) else {
            return;
        };
        item.checked = item.checked.map(|checked| !checked);
        let picked = MenuPicked(id, item.checked);
        if item.stays {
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
        let Some(open) = &self.open else {
            return false;
        };
        if open.search.as_ref().is_some_and(|search| search.read(cx).is_composing()) {
            return false;
        }
        let searching = open.search.is_some();
        let at = open.at;
        if let Some(id) = open.spec.meant(stroke).filter(|_| !searching || stroke.modifiers.control || stroke.modifiers.platform || stroke.modifiers.alt) {
            self.choose(id, None, window, cx);
            return true;
        }
        let held = stroke.modifiers;
        if held.control || held.alt || held.platform || held.function {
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
            "enter" => {
                if let Some(at) = at {
                    self.pick(at, window, cx);
                }
            }
            _ if searching => return false,
            "space" => {
                if let Some(at) = at {
                    self.pick(at, window, cx);
                }
            }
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

    fn row(at: usize, count: usize, item: MenuItem, here: bool, columns: (bool, bool), theme: &Theme, cx: &Context<Self>) -> AnyElement {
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
            .when(columns.0, |made| made.child(div().w(theme.icon_size(Size::S)).flex_none().when(item.checked == Some(true), |made| made.child(Icon::new("check").size(Size::S).paint(Tone::Accent)))))
            .when(columns.1, |made| made.child(div().w(theme.icon_size(Size::S)).flex_none().children(item.icon.map(|icon| Icon::new(icon).size(Size::S)))))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().truncate().child(item.label))
                    .when(!item.hint.is_empty(), |made| made.child(div().sized(theme, Size::Xs).text_color(colors.dim).child(item.hint))),
            )
            .when(!item.note.is_empty(), |made| made.child(div().flex_none().pl(theme.space(Size::L)).sized(theme, Size::S).text_color(colors.dim).child(item.note)))
            .when(!keys.is_empty(), |made| made.child(div().flex_none().pl(theme.space(Size::L)).sized(theme, Size::S).text_color(colors.dim).child(keys)))
            .when(folds, |made| made.child(Icon::new("chevron-right").size(Size::S).paint(Tone::Dim)))
            .when(item.disabled, |made| made.opacity(FADED))
            .when(!item.disabled, |made| {
                made.cursor_pointer().on_mouse_move(cx.listener(move |this, _, _, cx| this.point(at, false, cx))).on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.pick(at, window, cx);
                }))
            })
            .into_any_element()
    }
}

fn way(groups: &[MenuGroup], id: &SharedString) -> Option<Vec<SharedString>> {
    for item in groups.iter().flat_map(|group| &group.items).filter(|item| !item.inside.is_empty()) {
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
        let Some(open) = &self.open else {
            return div();
        };
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let menu = cx.weak_entity();
        let top = crate::theme::popup_layer(cx, move |window, cx| {
            drop(menu.update(cx, |menu, cx| menu.close(window, cx)));
        });
        let (place, at, search) = (open.place, open.at, open.search.clone());
        let name = open.spec.name.clone();
        let parent = open.spec.page(&open.path).and_then(|(_, parent)| parent.map(|item| item.label.clone()));
        let shown = self.shown(cx);
        let count = shown.len();
        let columns = (shown.iter().any(|(_, item)| item.checked.is_some()), shown.iter().any(|(_, item)| item.icon.is_some()));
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
                .child(div().flex_1().min_w_0().pasted_in_turn().child(Editor::new(search)))
        });
        let above = field.is_some();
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
                .child(div().min_w_0().truncate().child(title))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.back(window, cx);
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
                rows.push(div().flex().flex_col().when(line, |made| made.child(div().h(unit(1.0)).my(unit(4.0)).bg(colors.line))).children(words).child(Self::row(place, count, item, at == Some(place), columns, &theme, cx)));
            }
            div().id("items").role(Role::Menu).aria_label(name).aria_size_of_set(count).p(unit(4.0)).max_h(tallest.max(gpui::px(0.0))).overflow_y_scroll().track_scroll(&self.scroll).children(rows).into_any_element()
        };
        let act = |key: &'static str| {
            let this = cx.entity().downgrade();
            move |window: &mut Window, cx: &mut App| {
                let Ok(stroke) = Keystroke::parse(key) else {
                    return;
                };
                let _ = this.update(cx, |this, cx| {
                    if this.key(&stroke, window, cx) {
                        cx.stop_propagation();
                    }
                });
            }
        };
        let (up, down, enter, escape) = (act("up"), act("down"), act("enter"), act("escape"));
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
                if top() && this.open.as_ref().is_none_or(|open| open.button.is_none_or(|button| !button.contains(&event.position))) {
                    this.close(window, cx);
                }
            }))
            .capture_action(move |_: &MoveUp, window, cx| up(window, cx))
            .capture_action(move |_: &MoveDown, window, cx| down(window, cx))
            .capture_action(move |_: &Enter, window, cx| enter(window, cx))
            .capture_action(move |_: &Escape, window, cx| escape(window, cx))
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.key(&event.keystroke, window, cx) {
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
        if !crate::theme::lively(cx) {
            return div().id(self.id).relative().min_w_0().child(self.child);
        }
        let state = kept(&self.id, self.on_pick, window, cx);
        let menu = state.read(cx).menu.clone();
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
                if menu.read(cx).is_open() || crate::input::editor_focus(window, cx) == crate::input::EditorFocus::Composing {
                    return;
                }
                let mut spec = made(window, cx);
                if asks_for_menu(&event.keystroke) {
                    cx.stop_propagation();
                    let target = state.read(cx).target;
                    menu.update(cx, |menu, cx| menu.open(spec, target, window, cx));
                } else if let Some(id) = spec.meant(&event.keystroke)
                    && let Some(item) = enabled(&mut spec.groups, &id)
                {
                    cx.stop_propagation();
                    menu.update(cx, |_, cx| cx.emit(MenuPicked(id, item.checked.map(|checked| !checked))));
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

impl RenderOnce for MenuButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let name = if self.name.is_empty() { Word::Others.shared(theme.lang) } else { self.name };
        if !crate::theme::lively(cx) {
            let button = if self.label.is_empty() { Button::icon_only("more", self.icon, name) } else { Button::new("more", self.label).icon(self.icon) };
            return div().id(self.id).relative().flex_none().child(button.size(self.size));
        }
        let state = kept(&self.id, self.on_pick, window, cx);
        let menu = state.read(cx).menu.clone();
        let open = menu.read(cx).is_open();
        if open && self.in_the_strip {
            let spec = (self.menu)(window, cx);
            menu.update(cx, |menu, cx| menu.respec(spec, cx));
        }
        let (made, on, shown) = (self.menu, state.clone(), menu.clone());
        let press = move |window: &mut Window, cx: &mut App| {
            let spec = made(window, cx);
            let target = on.read(cx).target;
            shown.update(cx, |menu, cx| menu.toggle(spec, target, window, cx));
        };
        let icon = self.icon;
        let button = if self.in_the_strip {
            let swap = self.swap;
            let drawn = move |scale| match swap.clone() {
                Some((other, second)) => SwapIcon { icons: [icon.clone(), other], second, scale }.into_any_element(),
                None => Icon::new(icon.clone()).size(Size::M).scale(scale).paint(Tone::Dim).into_any_element(),
            };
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
    }
}

#[cfg(test)]
mod tests;
