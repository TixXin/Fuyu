use std::{cell::Cell, rc::Rc};

use app_kit::input::{EditorFocus, editor_focus};
use gpui::{
    AnyElement, App, Bounds, Context, Div, FocusHandle, InteractiveElement, IntoElement, MouseDownEvent,
    ParentElement, Pixels, Point, ScrollEvent, SharedString, Stateful, Styled, Subscription, WeakFocusHandle,
    Window, canvas, point, px,
};

use super::{FreshSettings, RESOLVE, pages};

#[derive(Default)]
pub(super) struct Attention {
    pointer: Rc<Cell<u64>>,
    requested: Option<Intent>,
    landing: Option<Rc<Landing>>,
    issues: Vec<Issue>,
}

pub(super) struct Issue {
    key: SharedString,
    pub(super) revision: u64,
    pub(super) expanded: bool,
}

struct Intent {
    key: SharedString,
    change: u64,
    reading: u64,
    offset: Point<Pixels>,
    pointer: u64,
    origin: Option<WeakFocusHandle>,
    active: bool,
    interrupted: Rc<Cell<bool>>,
    _keys: Subscription,
    _activation: Subscription,
}

struct Landing {
    intent: Intent,
    revision: u64,
    handle: FocusHandle,
}

impl Intent {
    fn new(
        view: &FreshSettings, key: &SharedString, window: &mut Window, cx: &mut Context<FreshSettings>,
    ) -> Self {
        let interrupted = Rc::new(Cell::new(false));
        let keys = interrupted.clone();
        let activation = interrupted.clone();
        let owner = window.window_handle();
        Self {
            key: key.clone(),
            change: view.changes,
            reading: view.reading.get(),
            offset: view.scroll.offset(),
            pointer: view.notices.focus.pointer.get(),
            origin: window.focused(cx).map(|focus| focus.downgrade()),
            active: window.is_window_active(),
            interrupted,
            _keys: cx.intercept_keystrokes(move |_, window, _| {
                if window.window_handle() == owner {
                    keys.set(true);
                }
            }),
            _activation: cx.observe_window_activation(window, move |_, _, _| activation.set(true)),
        }
    }

    fn current(&self, view: &FreshSettings, window: &Window, cx: &App) -> bool {
        if self.interrupted.get() || self.pointer != view.notices.focus.pointer.get()
            || self.change != view.changes || self.reading != view.reading.get()
            || self.offset != view.scroll.offset() || self.active != window.is_window_active()
            || !pages::is_notices(&view.at) || view.notices.reading || view.sides.read(cx).is_drawer_open()
            || window.has_active_prompt() || window.has_pending_keystrokes()
        {
            return false;
        }
        let origin = self.origin.as_ref().and_then(WeakFocusHandle::upgrade);
        match editor_focus(window, cx) {
            EditorFocus::Floor => origin.is_none_or(|focus| focus.is_focused(window) || !focus.is_rendered(window)),
            EditorFocus::Control => origin.is_some_and(|focus| focus.is_focused(window)),
            _ => false,
        }
    }
}

impl Attention {
    pub(super) fn cancel(&mut self) {
        self.requested = None;
        self.landing = None;
    }

    pub(super) fn forget(&mut self, key: &SharedString) {
        self.issues.retain(|issue| issue.key != *key);
        if self.landing.as_ref().is_some_and(|landing| landing.intent.key == *key) {
            self.landing = None;
        }
    }

    pub(super) fn failed(&mut self, key: &SharedString, revision: u64) {
        self.issues.push(Issue { key: key.clone(), revision, expanded: false });
    }

    pub(super) fn issue(&self, key: &SharedString) -> Option<&Issue> {
        self.issues.iter().find(|issue| issue.key == *key)
    }

    pub(super) fn next_issue(&self) -> Option<(&SharedString, usize)> {
        let next = self.issues.iter().find(|issue| !issue.expanded).or_else(|| self.issues.first())?;
        Some((&next.key, self.issues.len()))
    }

    pub(super) fn listen(&self) -> AnyElement {
        let click = self.pointer.clone();
        let scroll = self.pointer.clone();
        canvas(|_, _, _| (), move |_, _, window, _| {
            window.on_mouse_event(move |_: &MouseDownEvent, phase, _, _| {
                if phase.capture() {
                    click.set(click.get() + 1);
                }
            });
            window.on_mouse_event(move |_: &ScrollEvent, phase, _, _| {
                if phase.capture() {
                    scroll.set(scroll.get() + 1);
                }
            });
        }).absolute().size_0().into_any_element()
    }

    pub(super) fn anchor(&self, key: &SharedString) -> Option<impl Fn(Stateful<Div>) -> Stateful<Div> + use<>> {
        let landing = self.landing.as_ref().filter(|landing| landing.intent.key == *key)?;
        let pending = Rc::downgrade(landing);
        Some(move |row: Stateful<Div>| {
            let Some(landing) = pending.upgrade() else { return row };
            let target = landing.handle.clone();
            row.relative().track_focus(&target.clone().tab_stop(true)).child(
                canvas(|_, _, _| (), move |bounds, _, window, cx| {
                    window.defer(cx, move |window, cx| {
                        let Some(view) = window.root::<FreshSettings>().flatten() else { return };
                        view.update(cx, |this, cx| this.land_notice(&target, bounds, window, cx));
                    });
                }).absolute().inset_0()
            )
        })
    }
}

impl FreshSettings {
    pub(super) fn watch_notice(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.notices.focus.cancel();
        if window.is_window_active() && !self.sides.read(cx).is_drawer_open()
            && !matches!(editor_focus(window, cx), EditorFocus::Composing | EditorFocus::Empty | EditorFocus::Filled)
        {
            self.notices.focus.requested = Some(Intent::new(self, key, window, cx));
        }
    }

    fn failed_notice(&self, key: &str) -> bool {
        self.notices.attempts.get(key).is_some_and(|attempt| matches!(attempt.result, Some(Err(_))))
    }

    pub(super) fn show_notice(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let intent = self.notices.focus.requested.take_if(|intent| intent.key == key);
        if let Some(intent) = intent && self.failed_notice(key) && intent.current(self, window, cx) {
            self.reveal_notice(intent, cx);
        }
        self.fill(window, cx);
    }

    pub(super) fn locate_notice(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if !self.failed_notice(key) || !matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control) {
            return;
        }
        let intent = Intent::new(self, key, window, cx);
        if intent.current(self, window, cx) {
            self.notices.focus.cancel();
            self.reveal_notice(intent, cx);
            self.fill(window, cx);
        }
    }

    fn reveal_notice(&mut self, intent: Intent, cx: &mut Context<Self>) {
        let issues = &mut self.notices.focus.issues;
        let Some(at) = issues.iter().position(|issue| issue.key == intent.key) else { return };
        let mut issue = issues.remove(at);
        issue.expanded = true;
        issues.push(issue);
        self.notices.focus.landing = Some(Rc::new(Landing {
            intent,
            revision: self.notices.revision,
            handle: cx.focus_handle(),
        }));
    }

    fn land_notice(&mut self, handle: &FocusHandle, row: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(landing) = self.notices.focus.landing.take_if(|landing| landing.handle == *handle) else { return };
        cx.notify();
        let key = &landing.intent.key;
        let decision = SharedString::from(format!("{RESOLVE}{key}"));
        if landing.revision != self.notices.revision || !landing.intent.current(self, window, cx)
            || !self.failed_notice(key) || !self.rows.contains(&decision) || !handle.is_rendered(window)
        {
            return;
        }
        let room = self.scroll.bounds();
        if room.is_empty() || row.is_empty() {
            return;
        }
        if row.top() < room.top() + room.size.height * 0.4 || row.bottom() > room.bottom() {
            let now = self.scroll.offset();
            let y = now.y + room.top() + room.size.height * 0.75 - row.bottom();
            self.scroll.set_offset(point(now.x, y.clamp(-self.scroll.max_offset().y.abs(), px(0.0))));
        }
        self.form.update(cx, |form, cx| form.point(decision, None, cx));
        window.focus(handle, cx);
        window.focus_next(cx);
    }
}
