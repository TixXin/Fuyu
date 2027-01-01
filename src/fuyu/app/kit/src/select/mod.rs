mod session;

use std::rc::Rc;

use gpui::{AccessibleAction, App, AppContext, Bounds, Entity, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, MouseDownEvent, ParentElement, Pixels, RenderOnce, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder};
use gpui_base::input::{Enter, Escape, Input as Editor, InputEvent, InputState, MoveDown, MoveUp};

use crate::{reach::Reached, control::{Choose, Cut, Edged, FADED, Opt, Ring, by_keyboard, plain_key, ring_width, step_index}, empty::{Empty, EmptyKind}, icon::{Icon, IconSource}, input::dress, paste_hold::InTurn, popup::{Drawn, Options, mirror, notify_later, options, popup_in, room, watch_bounds}, shortcut::{PICKING, TYPING}, stage::{NextField, PreviousField}, theme::{lively, Radius, Size, Theme, unit}, words::Word};

pub use session::Selection;
use session::{Listener, Session, Tracking};
use crate::shortcut::picking;

#[derive(IntoElement)]
pub struct Select {
    id: gpui::ElementId,
    name: SharedString,
    options: Vec<Opt>,
    value: SharedString,
    placeholder: SharedString,
    search: bool,
    disabled: bool,
    small: Option<IconSource>,
    on_pick: Option<Listener>,
    on_query: Option<Asks>,
    matched: Option<(SharedString, Vec<SharedString>)>,
}

type Asks = Rc<dyn Fn(SharedString, &mut App)>;

struct Opened {
    open: bool,
    at: usize,
    target: Bounds<Pixels>,
    handle: FocusHandle,
    scroll: ScrollHandle,
    search: Option<Entity<InputState>>,
    _heard: Option<Tracking>,
}

pub(crate) fn matching(options: &[Opt], query: &str) -> Vec<Opt> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return options.to_vec();
    }
    let rank = |opt: &Opt| {
        let label = opt.label.to_lowercase();
        if label.starts_with(&query) {
            Some(0)
        } else if label.contains(&query) {
            Some(1)
        } else {
            [&opt.hint, &opt.id].iter().any(|text| text.to_lowercase().contains(&query)).then_some(2)
        }
    };
    let grouped = options.iter().any(|opt| !opt.group.is_empty());
    let mut found: Vec<_> = options.iter().filter_map(|opt| Some((rank(opt)?, opt.clone()))).collect();
    if !grouped {
        found.sort_by_key(|(rank, _)| *rank);
    }
    found.into_iter().map(|(_, opt)| opt).collect()
}

fn next_with(options: &[Opt], letter: &str, at: usize) -> Option<usize> {
    let letter = letter.to_lowercase();
    (1..=options.len()).map(|step| (at + step) % options.len()).find(|at| options[*at].label.to_lowercase().starts_with(&letter))
}

impl Select {
    pub fn new(id: impl Into<gpui::ElementId>, name: impl Into<SharedString>, options: impl IntoIterator<Item = Opt>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            options: options.into_iter().collect(),
            value: SharedString::default(),
            placeholder: SharedString::default(),
            search: false,
            disabled: false,
            small: None,
            on_pick: None,
            on_query: None,
            matched: None,
        }
    }

    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = value.into();
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn search(mut self, search: bool) -> Self {
        self.search = search;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn small(mut self, icon: impl Into<IconSource>) -> Self {
        self.small = Some(icon.into());
        self
    }

    pub fn on_query(mut self, asks: impl Fn(SharedString, &mut App) + 'static) -> Self {
        self.on_query = Some(Rc::new(asks));
        self
    }

    pub fn matched(mut self, query: SharedString, ids: Vec<SharedString>) -> Self {
        self.matched = Some((query, ids));
        self
    }

    pub fn on_pick(mut self, pick: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Listener::Change(Rc::new(pick)));
        self
    }

    pub fn on_selection(mut self, listen: impl Fn(Selection, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Listener::Selection(Rc::new(listen)));
        self
    }
}

#[derive(Clone)]
struct Hand {
    state: Entity<Opened>,
    options: Rc<Vec<Opt>>,
    shown: Rc<Vec<Opt>>,
    value: SharedString,
    search: bool,
    on_pick: Option<Listener>,
    on_query: Option<Asks>,
}

impl Hand {
    fn open(&self, window: &mut Window, cx: &mut App) {
        if !picking::interactive(window, cx) {
            return;
        }
        if let Some(cancel) = self.state.read(cx).pending_cancel() {
            cancel(Selection::Cancelled, window, cx);
        }
        if self.state.read(cx).open {
            return;
        }
        let search = self.search.then(|| cx.new(|cx| crate::input::search_state(window, cx)));
        let heard = search.as_ref().map(|search| {
            let (state, asks) = (self.state.downgrade(), self.on_query.clone());
            cx.subscribe(search, move |search, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) && state.upgrade().is_some_and(|state| state.read(cx).search.as_ref() == Some(&search)) {
                    if let Some(asks) = &asks && !search.read(cx).is_composing() {
                        let typed = search.read(cx).value();
                        asks(typed, cx);
                    }
                    let _ = state.update(cx, |state, cx| {
                        if state.search.as_ref() != Some(&search) {
                            return;
                        }
                        state.at = 0;
                        state.scroll.scroll_to_item(0);
                        cx.notify();
                    });
                }
            })
        });
        if let Some(search) = &search {
            search.update(cx, |search, cx| search.focus(window, cx));
        } else {
            let handle = self.state.read(cx).handle.clone();
            window.focus(&handle, cx);
        }
        let at = self.options.iter().position(|opt| opt.id == self.value).unwrap_or(0);
        self.state.update(cx, |state, cx| {
            state.open = true;
            state.at = at;
            state.scroll = ScrollHandle::new();
            state.scroll.scroll_to_item(at);
            state.search = search;
            state._heard = Some(Tracking::Active(Session::new(self, heard, &state.handle, window, cx)));
            cx.notify();
        });
        if let Some(Listener::Selection(listen)) = &self.on_pick {
            listen(Selection::Opened, window, cx);
        }
    }

    fn close(&self, window: &mut Window, cx: &mut App) {
        Opened::finish(&self.state, None, window, cx);
    }

    fn point(&self, at: usize, reveal: bool, cx: &mut App) {
        self.state.update(cx, |state, cx| {
            if state.at != at {
                state.at = at;
                cx.notify();
            }
            if reveal {
                state.scroll.scroll_to_item(at);
            }
        });
    }

    fn pick(&self, at: usize, window: &mut Window, cx: &mut App) {
        let picked = self.shown.get(at).map(|opt| (self, opt.id.clone()));
        Opened::finish(&self.state, picked, window, cx);
    }

    fn key(&self, key: &str, window: &mut Window, cx: &mut App) -> bool {
        let (open, at) = {
            let state = self.state.read(cx);
            if state.search.as_ref().is_some_and(|search| search.read(cx).is_composing()) {
                return false;
            }
            (state.open, state.at)
        };
        if !open {
            if matches!(key, "enter" | "space" | "down" | "up") {
                self.open(window, cx);
                return true;
            }
            return false;
        }
        match key {
            "escape" => self.close(window, cx),
            "enter" | "space" => self.pick(at, window, cx),
            _ => {
                let next = step_index(key, at, self.shown.len()).or_else(|| (key.chars().count() == 1).then(|| next_with(&self.shown, key, at)).flatten());
                let Some(next) = next else {
                    return false;
                };
                self.point(next, true, cx);
            }
        }
        true
    }
}

fn image(state: &Entity<Opened>, shown: &Rc<Vec<Opt>>, picked: &SharedString, tallest: Pixels) -> Drawn {
    let (state, shown, picked, echo) = (state.downgrade(), Rc::clone(shown), picked.clone(), ScrollHandle::new());
    Rc::new(move |_, cx| {
        let Some(state) = state.upgrade() else { return div().into_any_element() };
        let state = state.read(cx);
        echo.set_offset(state.scroll.offset());
        let nothing = || -> Choose<usize> { Rc::new(|_, _, _| {}) };
        options(&Theme::of(cx), Options { shown: shown.to_vec(), picked: picked.clone(), at: state.at.min(shown.len() - 1), scroll: echo.clone(), tallest, on_pick: nothing(), on_point: nothing() })
    })
}

impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let state = window.use_keyed_state((self.id.clone(), "open"), cx, |_, cx| Opened {
            open: false,
            at: 0,
            target: Bounds::default(),
            handle: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            search: None,
            _heard: None,
        });
        let interactive = picking::interactive(window, cx);
        if interactive && self.disabled && state.read(cx).open {
            state.update(cx, |state, cx| state.cancel(window, cx));
        }
        let current = state.read(cx).current();
        let (open, at, target, handle, scroll, search) = {
            let state = state.read(cx);
            (interactive && state.open, state.at, state.target, state.handle.clone(), state.scroll.clone(), state.search.clone())
        };
        let picked = self.options.iter().find(|opt| opt.id == self.value).cloned();
        let query = search.as_ref().map(|search| search.read(cx).value()).unwrap_or_default();
        let mut found = matching(&self.options, &query);
        if let Some((asked, ids)) = &self.matched && query.trim() == asked.as_ref() {
            let more: Vec<_> = self.options.iter()
                .filter(|opt| ids.contains(&opt.id) && !found.iter().any(|seen| seen.id == opt.id))
                .cloned()
                .collect();
            found.extend(more);
        }
        let shown = Rc::new(found);
        let hand = Hand { state: state.clone(), options: Rc::new(self.options), shown: Rc::clone(&shown), value: self.value.clone(), search: self.search, on_pick: self.on_pick, on_query: self.on_query };
        let off = self.disabled;
        let ringed = by_keyboard(&handle, window) || open;
        let placeholder = if self.placeholder.is_empty() { Word::Choose.shared(theme.lang) } else { self.placeholder };
        let said = picked.as_ref().map_or_else(|| placeholder.clone(), |opt| opt.label.clone());

        let menu = open.then(|| {
            let (over, out) = (hand.clone(), hand.clone());
            let close = state.downgrade();
            let (dismiss, outside) = (current.clone(), current.clone());
            let top = crate::theme::popup_layer(cx, move |window, cx| {
                if dismiss() && let Some(state) = close.upgrade() {
                    Opened::finish(&state, None, window, cx);
                }
            });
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
                    .child(Icon::new("search").size(Size::S).paint(crate::Tone::Dim))
                    .child(div().flex_1().min_w_0().pasted_in_turn().child(Editor::new(search)))
            });
            let tallest = room(target, window, cx) - if search.is_some() { theme.control_height(Size::L).to_pixels(window.rem_size()) } else { gpui::px(0.0) };
            let body = if shown.is_empty() {
                Empty::new("none", EmptyKind::NoMatch, "").into_any_element()
            } else {
                let pick = hand.clone();
                let scroll = scroll.clone();
                let (choose, point) = (current.clone(), current.clone());
                options(
                    &theme,
                    Options {
                        shown: shown.to_vec(),
                        picked: self.value.clone(),
                        at: at.min(shown.len() - 1),
                        scroll,
                        tallest,
                        on_pick: Rc::new(move |at, window, cx| {
                            if choose() { pick.pick(at, window, cx); }
                        }),
                        on_point: Rc::new(move |at, _, cx| {
                            if point() { over.point(at, false, cx); }
                        }),
                    },
                )
            };
            let mirror = if search.is_some() || shown.is_empty() { None } else { mirror(&theme, &state, image(&state, &shown, &self.value, tallest), window, cx) };
            popup_in(
                &theme,
                target,
                360.0,
                div().flex().flex_col().children(field).child(body).on_mouse_down_out(move |event: &MouseDownEvent, window, cx| {
                    if outside() && top() && !target.contains(&event.position) {
                        out.close(window, cx);
                    }
                }),
                mirror,
                window,
                cx,
            )
        });

        let watched = state.clone();
        let edge = ring_width(&theme).to_pixels(window.rem_size());
        let small = self.small.is_some();
        let press = hand.clone();
        let live = current.clone();
        let toggle = move |window: &mut Window, cx: &mut App| {
            if !open {
                press.open(window, cx);
            } else if live() {
                press.close(window, cx);
            }
        };
        let click = toggle.clone();
        let trigger = div()
            .id("trigger")
            .relative()
            .flex()
            .items_center()
            .h(theme.control_height(Size::M))
            .rounded(theme.radius(Radius::Medium))
            .when(!small, |made| made.edged(colors.edge))
            .ring_when(ringed, &theme)
            .child(watch_bounds(move |bounds, cx| {
                let bounds = bounds.dilate(edge);
                watched.update(cx, |state, cx| {
                    if state.target != bounds {
                        state.target = bounds;
                        if state.open {
                            notify_later(cx);
                        }
                    }
                });
            }))
            .map(|made| match self.small {
                Some(icon) => made.w(theme.control_height(Size::M)).justify_center().text_color(colors.dim).child(Icon::new(icon).size(Size::S)),
                None => made
                    .w_full()
                    .justify_between()
                    .gap(theme.space(Size::S))
                    .px(theme.space(Size::M))
                    .bg(colors.hover)
                    .children(picked.as_ref().and_then(|opt| opt.icon.clone()).map(|icon| Icon::new(icon).size(Size::S)))
                    .child(div().flex_1().min_w_0().cut().when(picked.is_none(), |made| made.text_color(colors.faint)).child(said.clone()))
                    .child(Icon::new("chevrons-up-down").size(Size::Xs).paint(crate::Tone::Dim)),
            })
            .when(interactive && !off, |made| {
                made.cursor_pointer().hover(move |style| style.bg(colors.press).edged(colors.edge_over)).on_activate(move |_, window, cx| {
                    cx.stop_propagation();
                    click(window, cx);
                })
            });

        let whole = div()
            .id(self.id)
            .role(Role::ComboBox)
            .aria_label(self.name)
            .aria_value(said)
            .aria_expanded(open)
            .aria_disabled(off)
            .map(|made| if small { made.flex_none() } else { made.w_full().min_w(unit(72.0)) })
            .child(trigger)
            .children(menu)
            .when(off, |made| made.opacity(FADED));
        if off || !interactive {
            return whole;
        }
        let (up, down, enter, escape, next, previous) = (hand.clone(), hand.clone(), hand.clone(), hand.clone(), hand.clone(), hand.clone());
        let leave = |hand: Hand| {
            let current = current.clone();
            move |window: &mut Window, cx: &mut App| {
                if current() && hand.state.read(cx).open {
                    hand.close(window, cx);
                }
                cx.propagate();
            }
        };
        let (next, previous) = (leave(next), leave(previous));
        let act = |hand: Hand, key: &'static str| {
            let current = current.clone();
            move |window: &mut Window, cx: &mut App| {
                if current() && hand.state.read(cx).open && hand.key(key, window, cx) {
                    cx.stop_propagation();
                }
            }
        };
        let (up, down, enter, escape) = (act(up, "up"), act(down, "down"), act(enter, "enter"), act(escape, "escape"));
        whole
            .key_context(if open { TYPING } else { PICKING })
            .track_focus(&handle.clone().tab_stop(lively(cx)))
            .capture_action(move |_: &MoveUp, window, cx| up(window, cx))
            .capture_action(move |_: &MoveDown, window, cx| down(window, cx))
            .capture_action(move |_: &Enter, window, cx| enter(window, cx))
            .capture_action(move |_: &Escape, window, cx| escape(window, cx))
            .on_action(move |_: &NextField, window, cx| next(window, cx))
            .on_action(move |_: &PreviousField, window, cx| previous(window, cx))
            .on_a11y_action(AccessibleAction::Click, move |_, window, cx| toggle(window, cx))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if current() && handle.is_focused(window)
                    && let Some(key) = plain_key(event)
                    && hand.key(key, window, cx)
                {
                    cx.stop_propagation();
                }
            })
    }
}

#[cfg(test)]
mod tests;
