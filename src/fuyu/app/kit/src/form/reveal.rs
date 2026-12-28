use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Bounds, Context, Div, Entity, EntityId, InteractiveElement, IntoElement, KeyContext,
    ParentElement, Pixels, Point, Render, ScrollEvent, ScrollHandle, SharedString, Styled, Subscription,
    View, WeakFocusHandle, Window, canvas, div, prelude::FluentBuilder, px,
};

use super::Form;
use crate::{shortcut, stage::{NextField, PreviousField}, theme};

const RESET: &str = "FormResetButton";
const OWNER: &str = "FormOwner";
const FIELD: &str = "FormField";

#[derive(IntoElement)]
struct Scrolling {
    form: Entity<Form>,
    scroll: ScrollHandle,
}

impl Form {
    pub fn in_scroll(form: &Entity<Self>, scroll: &ScrollHandle) -> impl IntoElement + use<> {
        Scrolling { form: form.clone(), scroll: scroll.clone() }
    }
}

struct Navigation {
    owner: SharedString,
    scroll: ScrollHandle,
    input: Rc<Cell<u64>>,
    pending: Option<Rc<Arrival>>,
    _events: [Subscription; 2],
}

struct Arrival {
    focus: WeakFocusHandle,
    key: SharedString,
    reset: bool,
    title: Cell<Option<Bounds<Pixels>>>,
    active: bool,
    input: u64,
    scroll: ScrollHandle,
    offset: Point<Pixels>,
}

pub(super) struct Rows {
    owner: SharedString,
    input: Rc<Cell<u64>>,
    arrival: Option<Rc<Arrival>>,
}

fn field<'a>(path: &'a [KeyContext], owner: &SharedString) -> Option<&'a SharedString> {
    let row = path.iter().rev().find(|part| part.contains(OWNER))?;
    row.get(OWNER).filter(|id| *id == owner)?;
    row.get(FIELD)
}

impl Navigation {
    fn new(scroll: ScrollHandle, window: &Window, cx: &mut Context<Self>) -> Self {
        let here = window.window_handle();
        let before = Rc::new(Cell::new(None));
        let origin = before.clone();
        let input = Rc::new(Cell::new(0));
        let keys = input.clone();
        let start = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != here {
                return;
            }
            keys.set(keys.get() + 1);
            if event.keystroke.key == "tab" {
                origin.set(window.focused(cx).map(|focus| focus.downgrade()));
            }
        });
        let finish = cx.observe_keystrokes(move |this, event, window, cx| {
            if window.window_handle() != here || event.keystroke.key != "tab" {
                return;
            }
            this.pending = None;
            let Some(action) = event.action.as_deref() else { return };
            if !action.as_any().is::<NextField>() && !action.as_any().is::<PreviousField>() {
                return;
            }
            let Some(focus) = window.focused(cx) else { return };
            if before.take().is_some_and(|old| old == focus) || !focus.tab_stop {
                return;
            }
            let path = window.context_stack();
            let Some(key) = field(&path, &this.owner) else { return };
            let reset = path.iter().any(|part| part.contains(RESET));
            if field(&event.context_stack, &this.owner) == Some(key)
                && event.context_stack.iter().any(|part| part.contains(RESET)) == reset
            {
                return;
            }
            this.pending = Some(Rc::new(Arrival {
                focus: focus.downgrade(),
                key: key.clone(),
                reset,
                title: Cell::new(None),
                active: window.is_window_active(),
                input: this.input.get(),
                scroll: this.scroll.clone(),
                offset: this.scroll.offset(),
            }));
        });
        Self {
            owner: cx.entity_id().to_string().into(),
            scroll,
            input,
            pending: None,
            _events: [start, finish],
        }
    }
}

impl View for Scrolling {
    fn entity_id(&self) -> Option<EntityId> {
        Some(self.form.entity_id())
    }

    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let rows = (theme::lively(cx) && !shortcut::is_measuring(window, cx)).then(|| {
            let state = window.use_keyed_state("form-scroll", cx, |window, cx| {
                Navigation::new(self.scroll.clone(), window, cx)
            });
            state.update(cx, |state, _| {
                state.scroll = self.scroll;
                Rows { owner: state.owner.clone(), input: state.input.clone(), arrival: state.pending.take() }
            })
        });
        self.form.update(cx, |form, cx| {
            form.reveal = rows;
            let body = form.render(window, cx).into_any_element();
            form.reveal = None;
            body
        })
    }
}

impl Rows {
    fn at(&self, key: &SharedString) -> Option<Rc<Arrival>> {
        self.arrival.as_ref().filter(|arrival| arrival.key == *key).cloned()
    }

    pub(super) fn watch_wheel(&self) -> impl IntoElement + use<> {
        let input = self.input.clone();
        canvas(|_, _, _| (), move |_, (), window, _| {
            window.on_mouse_event(move |_: &ScrollEvent, phase, _, _| {
                if phase.capture() {
                    input.set(input.get() + 1);
                }
            });
        }).absolute().size_0()
    }
}

pub(super) fn title(key: &SharedString, rows: Option<&Rows>, reset: bool) -> Div {
    let Some(rows) = rows else { return div() };
    let made = div().when(reset, |made| made.key_context(RESET));
    let Some(arrival) = rows.at(key) else { return made };
    made.on_children_prepainted(move |bounds, _, _| {
        let part = if arrival.reset { bounds.last() } else { bounds.first() };
        arrival.title.set(part.copied());
    })
}

pub(super) fn row(key: &SharedString, rows: Option<&Rows>) -> Div {
    let Some(rows) = rows else { return div() };
    let mut context = KeyContext::default();
    context.set(OWNER, rows.owner.clone());
    context.set(FIELD, key.clone());
    let made = div().key_context(context);
    let Some(arrival) = rows.at(key) else { return made };
    let (owner, input) = (rows.owner.clone(), rows.input.clone());
    made.relative().child(div().absolute().inset_0()).on_children_prepainted(move |bounds, window, cx| {
        let [row, .., control] = bounds.as_slice() else { return };
        let room = arrival.scroll.bounds().intersect(&window.content_mask().bounds);
        if room.is_empty() || row.is_empty() {
            return;
        }
        let title = arrival.title.get().unwrap_or(*control);
        let active = if arrival.reset { title } else { *control };
        let target = [*row, title.union(control)].into_iter()
            .find(|part| part.size.height <= room.size.height).unwrap_or(active);
        let by = shift(target, room);
        if by == px(0.0) {
            return;
        }
        let (owner, input, arrival) = (owner.clone(), input.clone(), arrival.clone());
        window.defer(cx, move |window, cx| {
            let scroll = &arrival.scroll;
            if input.get() != arrival.input || !window.last_input_was_keyboard()
                || window.is_window_active() != arrival.active || window.has_active_prompt()
                || scroll.offset() != arrival.offset
                || !window.focused(cx).is_some_and(|focus| focus == arrival.focus && focus.is_rendered(window))
                || field(&window.context_stack(), &owner) != Some(&arrival.key)
            {
                return;
            }
            let mut offset = arrival.offset;
            offset.y = (offset.y + by).clamp(-scroll.max_offset().y.abs(), px(0.0));
            if offset != arrival.offset {
                scroll.set_offset(offset);
                window.refresh();
            }
        });
    })
}

fn shift(target: Bounds<Pixels>, room: Bounds<Pixels>) -> Pixels {
    let top = room.top() - target.top();
    let bottom = room.bottom() - target.bottom();
    px(0.0).clamp(top.min(bottom), top.max(bottom))
}
