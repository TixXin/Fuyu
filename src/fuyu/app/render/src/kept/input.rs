use std::rc::Rc;

use app_kit::{Draw, input::{Input, InputKind, InputSent, InputSpec, Limits, SendWhen, number_text}};
use fuyu_view as view;
use gpui::{AppContext, Context, Entity, IntoElement, SharedString, Subscription, Window, div};
use serde_json::Value;

use super::{Renew, row_drafts::RowSlot};
use crate::{at::{At, Shared}, draw, page::Page};

pub(crate) struct InputKept {
    pub entity: Entity<Input>,
    pub(super) submit: view::Action,
    pub(super) slot: Option<RowSlot>,
    _heard: [Subscription; 2],
}

pub(crate) struct Typing {
    pub(crate) row: Option<(SharedString, SharedString)>,
    pub(crate) on: view::Action,
    pub(crate) send: view::SendWhen,
    kind: view::InputKind,
    first: SharedString,
    told: Option<SharedString>,
    now: SharedString,
    behind: Option<SharedString>,
}

fn minutes(text: &str) -> Option<u32> {
    let text = text.trim().replace('：', ":");
    let (hour, minute) = match text.split_once(':') {
        Some((hour, minute)) if minute.len() == 2 => (hour, minute),
        None if (3..=4).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit()) => text.split_at(text.len() - 2),
        _ => return None,
    };
    if hour.is_empty() || hour.len() > 2 || !hour.bytes().chain(minute.bytes()).all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let (hour, minute) = (hour.parse::<u32>().ok()?, minute.parse::<u32>().ok()?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

fn number(text: &str) -> Option<f64> {
    let plain: String = text.trim().chars().map(|letter| match letter {
        '０'..='９' => char::from_digit(letter as u32 - '０' as u32, 10).unwrap_or(letter),
        '．' | '。' => '.',
        '－' => '-',
        _ => letter,
    }).collect();
    plain.parse::<f64>().ok().filter(|value| value.is_finite())
}

fn tidy(kind: view::InputKind, text: &str) -> Option<SharedString> {
    match kind {
        view::InputKind::Text | view::InputKind::Password => Some(text.to_owned().into()),
        view::InputKind::Number if text.trim().is_empty() => Some(SharedString::default()),
        view::InputKind::Number => number(text).map(|value| number_text(value).into()),
        view::InputKind::Time if text.trim().is_empty() => Some(SharedString::default()),
        view::InputKind::Time => minutes(text).map(|total| format!("{:02}:{:02}", total / 60 % 24, total % 60).into()),
        _ => None,
    }
}

impl Typing {
    pub(crate) fn new(row: Option<(SharedString, SharedString)>, on: view::Action, send: view::SendWhen, kind: view::InputKind, first: SharedString) -> Self {
        Self { row, on, send, kind, now: first.clone(), first, told: None, behind: None }
    }

    pub(crate) fn known(&self) -> &SharedString {
        self.told.as_ref().unwrap_or(&self.first)
    }

    pub(crate) fn allows_picture_draft(&self) -> bool {
        matches!(self.kind, view::InputKind::Text | view::InputKind::Number | view::InputKind::Time)
    }

    pub(super) fn draft(&self, input: &Input, cx: &Context<Page>) -> Option<SharedString> {
        if self.kind != view::InputKind::Text {
            return None;
        }
        let settled = input.settled(cx).unwrap_or_else(|| self.now.clone());
        (settled != *self.known()).then_some(settled)
    }

    fn pending(&self) -> Option<SharedString> {
        if self.send == view::SendWhen::Enter || self.on.is_empty() || self.now == *self.known() {
            return None;
        }
        let text = tidy(self.kind, &self.now)?;
        (text != *self.known()).then_some(text)
    }

    pub(crate) fn edited(&mut self, text: SharedString, inserted: bool) {
        if !inserted {
            self.first = text.clone();
            self.told = None;
            self.behind = None;
        }
        self.now = text;
    }
}

impl Shared {
    fn say(&self, key: &str, action: Option<&view::Action>, text: SharedString) {
        let Some((on, row)) = self.typing.borrow_mut().get_mut(key).map(|typing| {
            typing.told = Some(text.clone());
            (typing.on.clone(), typing.row.clone())
        }) else {
            return;
        };
        let (list, row) = row.map(|(list, row)| (list.to_string(), row.to_string())).unzip();
        self.act(action.unwrap_or(&on), list, row, Some(Value::String(text.to_string())));
    }

    pub(crate) fn hand_over_box(&self, key: &str) {
        let text = self.typing.borrow().get(key).and_then(Typing::pending);
        if let Some(text) = text {
            self.say(key, None, text);
        }
    }

    pub(crate) fn hand_over(&self) {
        let pending: Vec<_> = self
            .typing
            .borrow_mut()
            .iter_mut()
            .filter_map(|(key, typing)| {
                let text = typing.pending()?;
                let known = tidy(typing.kind, typing.known()).unwrap_or_else(|| typing.known().clone());
                typing.behind.get_or_insert(known);
                Some((key.clone(), text))
            })
            .collect();
        for (key, text) in pending {
            self.say(&key, None, text);
        }
        self.hand_over_forms();
    }
}

fn slot(key: &str, after: bool, node: Option<&view::Node>, at: &At) -> Option<Draw> {
    node?;
    let (slot, id, at) = ((key.to_owned(), after), if after { "after" } else { "before" }, at.clone());
    Some(Rc::new(move |window, cx| {
        let node = at.shared.drawn.borrow().input_slots.get(&slot).cloned();
        node.map_or_else(|| div().into_any_element(), |node| draw::node(&node, id.into(), &at, window, cx))
    }))
}

fn spec(made: &view::Input, at: &At) -> InputSpec {
    InputSpec {
        sealed: false,
        wipes: false,
        name: made.name.clone().into(),
        value: made.value.clone().into(),
        placeholder: made.placeholder.clone().into(),
        kind: match made.kind {
            view::InputKind::Text => InputKind::Text,
            view::InputKind::Password => InputKind::Password,
            view::InputKind::Number => InputKind::Number,
            view::InputKind::Time => InputKind::Time,
            _ => InputKind::Password,
        },
        limits: Limits::default(),
        send: match made.send {
            view::SendWhen::Pause => SendWhen::Pause,
            view::SendWhen::Every => SendWhen::Every,
            _ => SendWhen::Enter,
        },
        history: made.history,
        autofocus: made.autofocus,
        escape_leaves: made.escape_leaves,
        max_chars: made.max_chars as usize,
        disabled: false,
        before: slot(&made.key, false, made.before.as_deref(), at),
        after: slot(&made.key, true, made.after.as_deref(), at),
    }
}

impl Page {
    pub(super) fn keep_input(&mut self, made: &view::Input, at: At, renew: Option<&Renew>, window: &mut Window, cx: &mut Context<Self>) {
        if renew.is_none() && self.kept.inputs.contains_key(&made.key) {
            return;
        }
        if let Some((list, _)) = &at.row
            && self.kept.lists.contains_key(list.as_ref())
            && let Some(field) = self.shared.typing.borrow().get(&made.key)
            && field.kind != made.kind && (field.kind == view::InputKind::Text || made.kind == view::InputKind::Text)
        {
            self.kept.inputs.remove(&made.key);
        }
        let mut given = spec(made, &at);
        let slot = RowSlot::current(&self.kept, &at, made.kind, &given.value);
        let restored = match renew {
            Some(Renew::Rows(..)) => self.moving_input(made, &at, slot.as_ref(), cx),
            _ => None,
        };
        if let Some(kept) = self.kept.inputs.get_mut(&made.key) {
            kept.entity.update(cx, |input, cx| input.respec(given, window, cx));
            kept.submit = made.submit.clone();
            kept.slot = slot;
            if let Some(typing) = self.shared.typing.borrow_mut().get_mut(&made.key) {
                typing.on = made.on.clone();
                typing.send = made.send;
                typing.kind = made.kind;
                typing.row = at.row;
            }
            return;
        }
        let mut typing = Typing::new(at.row, made.on.clone(), made.send, made.kind, given.value.clone());
        if let Some((known, draft)) = restored {
            typing.first = known;
            typing.now = draft.clone();
            given.value = draft;
        }
        let entity = cx.new(|cx| Input::new(given, window, cx).with_autofocus(self.autofocus.clone()));
        let key = made.key.clone();
        let heard = cx.subscribe(&entity, move |page, input, sent: &InputSent, _| {
            if page.kept.inputs.get(&key).is_some_and(|kept| kept.entity == input) {
                page.hear_input(&key, sent);
            }
        });
        let key = made.key.clone();
        let seen = cx.observe(&entity, move |page, input, cx| {
            if page.kept.inputs.get(&key).is_some_and(|kept| kept.entity == input)
                && let Some(text) = input.read(cx).settled(cx)
            {
                page.watch_input(&key, text);
            }
        });
        self.shared.typing.borrow_mut().insert(made.key.clone(), typing);
        let kept = InputKept { entity, submit: made.submit.clone(), slot, _heard: [heard, seen] };
        self.kept.inputs.insert(made.key.clone(), kept);
    }

    pub(super) fn watch_input(&mut self, key: &str, text: SharedString) {
        let back = self.shared.typing.borrow_mut().get_mut(key).and_then(|typing| {
            typing.now = text;
            let clean = tidy(typing.kind, &typing.now)?;
            (typing.behind.as_ref() == Some(&clean) && *typing.known() != clean).then_some(clean)
        });
        if let Some(text) = back {
            self.shared.say(key, None, text);
        }
    }

    fn hear_input(&mut self, key: &str, sent: &InputSent) {
        let Some(kept) = self.kept.inputs.get(key) else { return };
        if kept.slot.is_some() && (matches!(sent, InputSent::Text(_)) || kept.submit.is_empty())
            && self.shared.typing.borrow().get(key).is_some_and(|field| field.on.is_empty())
        {
            return;
        }
        let submit = kept.submit.clone();
        match sent {
            InputSent::Text(text) => self.hear_typed(key, text, false, &submit),
            InputSent::Entered(text) => self.hear_typed(key, text, true, &submit),
        }
    }

    pub(super) fn hear_typed(&mut self, key: &str, text: &SharedString, entered: bool, submit: &view::Action) {
        let Some((told, send)) = self.shared.typing.borrow_mut().get_mut(key).map(|typing| {
            typing.behind = None;
            (typing.told.as_ref() == Some(text), typing.send)
        }) else {
            return;
        };
        if entered && !submit.is_empty() {
            if let Some(typing) = self.shared.typing.borrow_mut().get_mut(key) {
                typing.told = Some(text.clone());
            }
            self.shared.hand_over();
            self.shared.say(key, Some(submit), text.clone());
        } else if !told || (entered && send == view::SendWhen::Enter) {
            self.shared.say(key, None, text.clone());
        }
    }
}
