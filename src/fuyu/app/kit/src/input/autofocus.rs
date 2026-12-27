use std::{cell::{Cell, RefCell}, collections::HashMap, rc::{Rc, Weak}};

use gpui::{App, Div, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement, Stateful, Styled, WeakFocusHandle, Window, WindowId, canvas, prelude::FluentBuilder};
use gpui_base::input::{InputBaseState, InputModeKind};

use crate::{shortcut::{self, EditorFocus, editor_focus}, theme};

#[derive(Clone, Default)]
pub struct Autofocus(Rc<RefCell<HashMap<WindowId, Page>>>);

struct Page {
    editor: Option<WeakFocusHandle>,
    request: Option<Rc<Request>>,
}

#[derive(Default)]
struct Request {
    queued: Cell<bool>,
}

impl Default for Page {
    fn default() -> Self {
        Self { editor: None, request: Some(Rc::default()) }
    }
}

fn still_focused(handle: &WeakFocusHandle, window: &Window) -> bool {
    handle.upgrade().is_some_and(|focus| focus.is_focused(window))
}

fn can_yield(window: &Window, cx: &App, same_editor: bool) -> bool {
    match editor_focus(window, cx) {
        EditorFocus::Floor => true,
        EditorFocus::Control => window.focused(cx).is_some_and(|handle| !handle.tab_stop),
        EditorFocus::Empty | EditorFocus::Filled => same_editor,
        EditorFocus::Arrows | EditorFocus::Composing => false,
    }
}

impl Page {
    fn observe(&mut self, field: FocusHandle, window: &Window, cx: &App) -> Option<Weak<Request>> {
        let same = self.editor.as_ref().is_some_and(|editor| still_focused(editor, window));
        if !same {
            self.editor = field.is_focused(window).then(|| field.downgrade());
        }
        let request = self.request.as_ref()?;
        if !can_yield(window, cx, same) {
            self.request = None;
            return None;
        }
        (!request.queued.get()).then(|| Rc::downgrade(request))
    }
}

impl Autofocus {
    pub fn request(&self) {
        for page in self.0.borrow_mut().values_mut() {
            page.request = Some(Rc::default());
        }
    }

    pub(crate) fn cancel(&self, window: &Window) {
        self.0.borrow_mut().entry(window.window_handle().window_id()).or_default().request = None;
    }

    pub(crate) fn track<M: InputModeKind>(&self, field: Stateful<Div>, state: &Entity<InputBaseState<M>>, wants: bool, window: &Window, cx: &App) -> Stateful<Div> {
        if shortcut::is_measuring(window, cx) {
            return field;
        }
        let mut pages = self.0.borrow_mut();
        let page = pages.entry(window.window_handle().window_id()).or_default();
        let Some(ticket) = page.observe(state.focus_handle(cx), window, cx) else { return field };
        let mouse = self.clone();
        let keys = self.clone();
        field
            .capture_any_mouse_down(move |_, window, _| mouse.cancel(window))
            .capture_key_down(move |_, window, _| keys.cancel(window))
            .when(wants, |field| field.child(when_visible(ticket, state, page.editor.is_some(), window, cx)))
    }
}

fn when_visible<M: InputModeKind>(ticket: Weak<Request>, state: &Entity<InputBaseState<M>>, same_editor: bool, window: &Window, cx: &App) -> impl IntoElement + use<M> {
    let state = state.downgrade();
    let before = window.focused(cx).map(|focus| focus.downgrade());
    let popups = theme::popups(cx).filter(|_| theme::layer(cx) == 0);
    canvas(|_, _, _| (), move |bounds, (), window, cx| {
        if !theme::lively(cx) || bounds.intersect(&window.content_mask().bounds).is_empty() {
            return;
        }
        let Some(request) = ticket.upgrade() else { return };
        if request.queued.replace(true) {
            return;
        }
        window.defer(cx, move |window, cx| {
            let unchanged = before.as_ref().map_or_else(|| shortcut::on_floor(window, cx), |focus| still_focused(focus, window));
            if ticket.upgrade().is_none() || !unchanged || popups.is_some_and(|stack| stack.is_open()) {
                return;
            }
            if !can_yield(window, cx, same_editor) {
                return;
            }
            let _ = state.update(cx, |state, cx| {
                let focus = state.focus_handle(cx);
                if state.is_editable() && focus.is_rendered(window) && !focus.is_focused(window) {
                    state.focus(window, cx);
                }
            });
        });
    }).absolute().inset_0()
}
