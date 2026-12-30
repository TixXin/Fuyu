use std::rc::Rc;

use app_kit::{Theme, button::Button};
use gpui::{
    Context, Div, InteractiveElement, KeyDownEvent, KeyUpEvent, KeyboardButton, Keystroke,
    ParentElement, Stateful, Subscription, Window,
};

use super::{AnswerSlot, Island};

pub(super) struct Held {
    key: KeyboardButton,
    slot: Rc<AnswerSlot>,
    question: Option<Rc<AnswerSlot>>,
    _blur: Subscription,
    _activation: Subscription,
}

fn activation(stroke: &Keystroke) -> Option<KeyboardButton> {
    if stroke.modifiers.modified() {
        return None;
    }
    match stroke.key.as_str() {
        "enter" => Some(KeyboardButton::Enter),
        "space" => Some(KeyboardButton::Space),
        _ => None,
    }
}

impl Island {
    pub(crate) fn bind_answer(
        item: Stateful<Div>,
        button: Button,
        slot: AnswerSlot,
        question: Option<Rc<AnswerSlot>>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let slot = Rc::new(slot);
        let down = slot.clone();
        let up = slot.clone();
        let drawn = question.clone();
        let island = cx.weak_entity();
        item.capture_key_down(cx.listener(move |island, event, window, cx| {
            island.hold_answer(&down, drawn.as_ref(), event, window, cx);
        }))
        .capture_key_up(cx.listener(move |island, event: &KeyUpEvent, window, _| {
            let Some(key) = activation(&event.keystroke) else {
                island.shown.held = None;
                return;
            };
            let held = island.shown.held.take_if(|held| held.key == key);
            if !held.is_some_and(|held| {
                held.slot == up && island.shown.same_question(held.question.as_ref())
            }) {
                window.prevent_default();
            }
        }))
        .child(button.on_press(move |window, cx| {
            drop(island.update(cx, |island, cx| {
                island.press_answer(&slot, question.as_ref(), window, cx);
            }));
        }))
    }

    fn hold_answer(
        &mut self,
        slot: &Rc<AnswerSlot>,
        question: Option<&Rc<AnswerSlot>>,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = activation(&event.keystroke) else {
            self.shown.held = None;
            return;
        };
        if event.is_held {
            window.prevent_default();
            return;
        }
        self.shown.held = None;
        let Some(focus) = window.focused(cx) else { return };
        if window.default_prevented() || !self.shown.same_question(question)
            || !self.measured_card().is_some_and(|card| slot.matches(card, self.shown.scroll.serial))
        {
            return;
        }
        if question == Some(slot) && let Some(start) = self.shown.asked_at
            && cx.background_executor().now().saturating_duration_since(start) < Theme::of(cx).motion.press_gap
        {
            return;
        }
        self.shown.held = Some(Held {
            key,
            slot: slot.clone(),
            question: question.cloned(),
            _blur: cx.on_blur(&focus, window, |island, _, _| island.shown.held = None),
            _activation: cx.observe_window_activation(window, |island, _, _| island.shown.held = None),
        });
    }
}
