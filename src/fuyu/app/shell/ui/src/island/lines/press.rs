use std::{cell::Cell, rc::Rc};

use app_kit::input::{EditorFocus, editor_focus};
use app_shell_core::{
    arbiter::lane::Lane,
    open::session::OpenedBy,
    pages::layout::Dock,
    place::{Edge, Notch, Rect, starts_drag},
};
use gpui::{
    AnyWindowHandle, App, Bounds, ClickEvent, Context, Div, FocusHandle, InteractiveElement,
    KeyDownEvent, KeyboardButton, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, SharedString,
    Stateful, StatefulInteractiveElement, Subscription, Window,
};

use super::{Face, Island, LineEntry};
use crate::island::trail::Press;

#[derive(PartialEq)]
struct Target {
    key: SharedString,
    plugin: SharedString,
    revision: u64,
    page: Option<SharedString>,
    page_owner: Option<SharedString>,
    hidden: bool,
    window: AnyWindowHandle,
    face: Face,
    scale: f64,
    zoom: f64,
    area: Rect,
    edge: Option<Edge>,
    notch: Option<Notch>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Stamp {
    turn: u64,
    scale: f32,
}

#[derive(Clone, Copy)]
pub(super) struct LineHit {
    pub(super) stamp: Stamp,
    pub(super) bounds: Bounds<Pixels>,
}

struct Held {
    stamp: Stamp,
    source: Press,
    start: Option<Point<Pixels>>,
    focus: Option<FocusHandle>,
    watch: Vec<Subscription>,
}

#[derive(Default)]
pub(super) struct Input {
    turn: u64,
    shown: Option<Target>,
    pub(super) painted: Rc<Cell<Option<LineHit>>>,
    held: Option<Held>,
}

impl Input {
    fn retire(&mut self) {
        self.shown = None;
        self.held = None;
        self.painted.set(None);
    }
}

fn moved(start: Point<Pixels>, end: Point<Pixels>) -> bool {
    let spot = |p: Point<Pixels>| (f64::from(p.x), f64::from(p.y));
    starts_drag(spot(start), spot(end))
}

fn same(a: &LineEntry, b: &LineEntry) -> bool {
    a.key == b.key && a.plugin == b.plugin && a.revision == b.revision && a.page == b.page
}

impl Island {
    fn line_target(&self, cx: &App) -> Option<Target> {
        let window = self.window.get()?;
        let face = self.wanted_face();
        if self.picture.is_some()
            || !app_kit::lively(cx)
            || self.relay == Some(window)
            || self.is_hidden()
            || self.is_tucked()
            || !matches!(face, Face::Bar | Face::Peek)
            || self.flashing()
            || self.shows_column()
            || self.put.is_dragging()
            || self.resizing()
            || self.resize.menu
            || self.popups.is_open()
            || self.shown.asking.is_some()
            || self.said.is_some()
            || self.files.is_over()
            || self.away.carrying
            || cx.has_active_drag()
            || self.lines.retired
            || self.lines.opacity as f32 <= 0.0
            || self.lines.fade.is_some_and(|fade| fade.leaves)
        {
            return None;
        }
        let entry = self.lines.drawn.as_ref()?;
        let front = self.lines.preview.as_ref().or_else(|| self.lines.front())?;
        if !same(entry, front) {
            return None;
        }
        let mut revision = entry.revision;
        let mut page_owner = None;
        let mut hidden = false;
        if entry.key.starts_with("notice ") {
            self.lines.preview.as_ref()?;
            revision = self.desk.banners().shown().map_or(0, |banner| banner.revision);
        } else if let Some(page) = entry.page.as_ref() {
            hidden = self.settings.layout.is_hidden(page);
            if page.is_empty() || !self.book().is_enabled(page) || (hidden && entry.lane != Lane::NeedsYou) {
                return None;
            }
            page_owner = Some(self.entry(page)?.plugin.clone());
        }
        Some(Target {
            key: entry.key.clone(),
            plugin: entry.plugin.clone(),
            revision,
            page: entry.page.clone(),
            page_owner,
            hidden,
            window,
            face,
            scale: self.put.scale(),
            zoom: self.settings.collapsed_scale,
            area: self.put.window(),
            edge: self.put.stage().attached_edge,
            notch: self.lines.notch(),
        })
    }

    fn line_painted(&self, target: &Target) -> bool {
        let live = self.live.borrow();
        if self.lines.input.painted.get().is_none() || !live.bar {
            return false;
        }
        target.page_owner.is_none() || live.line.as_ref().is_some_and(|line| {
            line.key == target.key && line.plugin == target.plugin
                && Some(&line.page) == target.page.as_ref()
        })
    }

    pub(super) fn recheck_line(&mut self, cx: &App) {
        if let Some(shown) = &self.lines.input.shown
            && self.line_target(cx).as_ref() != Some(shown)
        {
            self.lines.input.retire();
        }
    }

    pub(super) fn prepare_line_input(&mut self, cx: &App) {
        let target = self.line_target(cx);
        let before = self.lines.input.shown.as_ref();
        if before != target.as_ref() || before.is_some_and(|shown| !self.line_painted(shown)) {
            let input = &mut self.lines.input;
            input.turn = input.turn.wrapping_add(1);
            input.shown = target;
            input.held = None;
        }
        self.lines.input.painted.set(None);
    }

    fn valid_line(&self, stamp: Stamp, window: &Window, cx: &App) -> Option<&Target> {
        let input = &self.lines.input;
        let target = input.shown.as_ref()?;
        (input.turn == stamp.turn && stamp.scale == window.scale_factor()
            && target.window == window.window_handle() && target.face == self.face
            && self.line_painted(target) && self.line_target(cx).as_ref() == Some(target))
            .then_some(target)
    }

    pub(in crate::island) fn peek_line_at(&self, at: Point<Pixels>, window: &Window, cx: &App) -> bool {
        self.lines.notch().is_none()
            && self.lines.input.painted.get().is_some_and(|hit| {
                hit.bounds.contains(&at) && self.valid_line(hit.stamp, window, cx).is_some()
            })
    }

    pub(in crate::island) fn cancel_line(&mut self) {
        self.lines.input.held = None;
    }

    pub(in crate::island) fn line_moved(&mut self, event: &MouseMoveEvent) {
        if let Some(start) = self.lines.input.held.as_ref().and_then(|held| held.start)
            && (event.pressed_button != Some(MouseButton::Left) || moved(start, event.position))
        {
            self.cancel_line();
        }
    }

    fn hold_line(
        &mut self,
        stamp: Stamp,
        source: Press,
        start: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_line();
        if source == Press::Mouse {
            self.peek.item_spots.borrow_mut().input.mouse = true;
        }
        if self.valid_line(stamp, window, cx).is_none() {
            return;
        }
        let watch = vec![
            cx.observe_window_activation(window, |island, window, _| {
                if !window.is_window_active() {
                    island.cancel_line();
                }
            }),
            cx.observe_window_visibility(window, |island, visibility, _, _| {
                if !visibility.is_visible() {
                    island.cancel_line();
                }
            }),
            cx.observe_window_display(window, |island, _, _| island.cancel_line()),
        ];
        self.lines.input.held = Some(Held { stamp, source, start, focus: None, watch });
        if source != Press::Mouse {
            self.watch_line_focus(window, cx);
        }
    }

    pub(in crate::island) fn watch_line_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(held) = &mut self.lines.input.held
            && let Some(focus) = window.focused(cx)
        {
            held.watch.push(cx.on_blur(&focus, window, |island, _, _| island.cancel_line()));
            held.focus = Some(focus);
        }
    }

    fn release_line(&mut self, stamp: Stamp, click: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(held) = self.lines.input.held.take() else { return };
        let source = match click {
            ClickEvent::Mouse(mouse) if mouse.up.button == MouseButton::Left => Press::Mouse,
            ClickEvent::Keyboard(key) => match key.button {
                KeyboardButton::Enter => Press::Enter,
                KeyboardButton::Space => Press::Space,
            },
            _ => return,
        };
        if held.stamp == stamp && held.source == source && !self.was_dragged(click)
            && held.focus.is_none_or(|focus| focus.is_focused(window))
            && !held.start.zip(click.mouse_position()).is_some_and(|(start, end)| moved(start, end))
        {
            self.activate_line(stamp, window, cx);
        }
    }

    fn activate_line(&mut self, stamp: Stamp, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.valid_line(stamp, window, cx) else { return };
        let key = target.key.clone();
        let page = target.page.clone();
        self.cancel_line();
        if key.starts_with("notice ") {
            return self.press_cover(&key, window, cx);
        }
        self.host.line_pressed(&key, cx);
        if let Some(page) = page {
            if self.settings.layout.dock(&page, self.sides) == Dock::Top {
                self.open_at(Some(&page), OpenedBy::Click, window, cx);
            } else {
                self.host.opens_beside(&page, true, cx);
            }
        }
    }

    pub(super) fn line_stamp(&self, window: &Window) -> Stamp {
        Stamp { turn: self.lines.input.turn, scale: window.scale_factor() }
    }

    pub(super) fn line_button(
        &self,
        row: Div,
        entry: &LineEntry,
        stamp: Stamp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let input = &self.lines.input;
        let key = SharedString::from(format!("line {}", entry.key));
        let focus = window.use_keyed_state(key, cx, |_, cx| cx.focus_handle().tab_index(0));
        let focus = focus.read(cx).clone().tab_stop(input.shown.is_some());
        let island = cx.weak_entity();
        row.id(("line", stamp.turn))
            .track_focus(&focus)
            .aria_disabled(input.shown.is_none())
            .on_mouse_down(MouseButton::Left, cx.listener(move |island, event: &MouseDownEvent, window, cx| {
                island.hold_line(stamp, Press::Mouse, Some(event.position), window, cx);
            }))
            .capture_key_down(cx.listener(move |island, event: &KeyDownEvent, window, cx| {
                if event.is_held || event.keystroke.modifiers.modified() || !focus.is_focused(window) {
                    return;
                }
                let source = match event.keystroke.key.as_str() {
                    "enter" => Press::Enter,
                    "space" => Press::Space,
                    _ => return,
                };
                if matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control) {
                    island.hold_line(stamp, source, None, window, cx);
                }
            }))
            .capture_key_up(cx.listener(|island, _, window, cx| {
                if island.lines.input.held.as_ref().is_some_and(|held| held.source != Press::Mouse) {
                    cx.defer_in(window, |island, _, _| island.cancel_line());
                }
            }))
            .on_click(cx.listener(move |island, click, window, cx| {
                cx.stop_propagation();
                island.release_line(stamp, click, window, cx);
            }))
            .on_a11y_action(gpui::accesskit::Action::Click, move |_, window, cx| {
                drop(island.update(cx, |island, cx| island.activate_line(stamp, window, cx)));
            })
    }
}
