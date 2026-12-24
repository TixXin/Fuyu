use std::rc::Rc;

use app_kit::{Draw, input::{Input, InputKind, InputSent, InputSpec, Limits, SendWhen}};
use fuyu_view as view;
use gpui::{AppContext, Context, Entity, SharedString, Subscription, Window};
use serde_json::Value;

use crate::{at::At, draw, page::Page};

pub(crate) struct InputKept {
    pub entity: Entity<Input>,
    pub sent: Option<SharedString>,
    at: At,
    on: view::Action,
    submit: view::Action,
    send: view::SendWhen,
    _heard: Subscription,
}

fn slot(node: Option<&view::Node>, id: &'static str, at: &At) -> Option<Draw> {
    let (node, at) = (node?.clone(), at.clone());
    Some(Rc::new(move |window, cx| draw::node(&node, id.into(), &at, window, cx)))
}

fn spec(made: &view::Input, at: &At) -> InputSpec {
    InputSpec {
        name: made.name.clone().into(),
        value: made.value.clone().into(),
        placeholder: made.placeholder.clone().into(),
        kind: match made.kind {
            view::InputKind::Text => InputKind::Text,
            view::InputKind::Password => InputKind::Password,
            view::InputKind::Number => InputKind::Number,
            view::InputKind::Time => InputKind::Time,
        },
        limits: Limits::default(),
        send: match made.send {
            view::SendWhen::Pause => SendWhen::Pause,
            view::SendWhen::Every => SendWhen::Every,
            view::SendWhen::Enter => SendWhen::Enter,
        },
        history: made.history,
        autofocus: made.autofocus,
        max_chars: made.max_chars as usize,
        disabled: false,
        before: slot(made.before.as_deref(), "before", at),
        after: slot(made.after.as_deref(), "after", at),
    }
}

impl Page {
    pub(super) fn keep_input(&mut self, made: &view::Input, at: At, new: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(kept) = self.kept.inputs.get_mut(&made.key) {
            if new {
                let spec = spec(made, &at);
                kept.entity.update(cx, |input, cx| input.respec(spec, window, cx));
                kept.on = made.on.clone();
                kept.submit = made.submit.clone();
                kept.send = made.send;
                kept.at = at;
            }
            return;
        }
        let given = spec(made, &at);
        let entity = cx.new(|cx| Input::new(given, window, cx));
        let key = made.key.clone();
        let heard = cx.subscribe(&entity, move |page, _, sent: &InputSent, _| page.hear_input(&key, sent));
        let kept = InputKept { entity, sent: None, at, on: made.on.clone(), submit: made.submit.clone(), send: made.send, _heard: heard };
        self.kept.inputs.insert(made.key.clone(), kept);
    }

    fn hear_input(&mut self, key: &str, sent: &InputSent) {
        let Some(kept) = self.kept.inputs.get_mut(key) else {
            return;
        };
        let value = |text: &SharedString| Some(Value::String(text.to_string()));
        match sent {
            InputSent::Text(text) => {
                kept.at.act(&kept.on, value(text));
                kept.sent = Some(text.clone());
            }
            InputSent::Entered(text) => {
                if !kept.submit.is_empty() {
                    kept.at.act(&kept.submit, value(text));
                    return;
                }
                if kept.send == view::SendWhen::Enter || kept.sent.as_ref() != Some(text) {
                    kept.at.act(&kept.on, value(text));
                }
                kept.sent = Some(text.clone());
            }
        }
    }
}
