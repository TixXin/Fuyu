use std::{collections::HashMap, time::Duration};

use app_kit::toast::{Toast, ToastEvent, Toasts};
use fuyu_view as view;
use gpui::{AppContext, Context, Entity, Subscription};
use serde_json::Value;

use crate::{at::At, convert, page::Page};

struct One {
    shown: Toast,
    undo: view::Action,
    gone: view::Action,
    done: bool,
}

pub(crate) struct Toasted {
    pub entity: Entity<Toasts>,
    kept: HashMap<String, One>,
    _heard: Subscription,
}

fn shown(made: &view::Toast, at: &At) -> Toast {
    Toast {
        id: made.id.clone().into(),
        words: made.text.clone().into(),
        undo: !made.on_undo.is_empty(),
        action: made.label.clone().into(),
        stay: (made.seconds > 0).then(|| Duration::from_secs(u64::from(made.seconds))),
        tone: convert::tone(made.tone),
        icon: made.icon.as_ref().map(|source| convert::icon(source, at)),
    }
}

impl Page {
    pub(crate) fn keep_toasts(&mut self, toasts: &[&view::Toast], cx: &mut Context<Self>) {
        if toasts.is_empty() && self.kept.toasts.is_none() {
            return;
        }
        let at = At::top(&self.shared);
        let toasted = self.kept.toasts.get_or_insert_with(|| {
            let entity = cx.new(Toasts::new);
            let heard = cx.subscribe(&entity, |page, _, event: &ToastEvent, _| page.hear_toast(event));
            Toasted { entity, kept: HashMap::new(), _heard: heard }
        });
        let dropped: Vec<String> = toasted.kept.keys().filter(|id| !toasts.iter().any(|toast| toast.id == **id)).cloned().collect();
        for id in dropped {
            toasted.kept.remove(&id);
            toasted.entity.update(cx, |entity, cx| entity.drop_toast(&id.into(), cx));
        }
        for made in toasts {
            let now = shown(made, &at);
            let again = toasted
                .kept
                .get(&made.id)
                .is_none_or(|one| one.shown != now || one.done && (one.undo != made.on_undo || one.gone != made.on_gone));
            let done = !again && toasted.kept.get(&made.id).is_some_and(|one| one.done);
            toasted.kept.insert(made.id.clone(), One { shown: now.clone(), undo: made.on_undo.clone(), gone: made.on_gone.clone(), done });
            if again {
                toasted.entity.update(cx, |entity, cx| entity.push(now, cx));
            }
        }
    }

    fn hear_toast(&mut self, event: &ToastEvent) {
        let (id, undone) = match event {
            ToastEvent::Undo(id) => (id, true),
            ToastEvent::Gone(id) => (id, false),
        };
        let Some(one) = self.kept.toasts.as_mut().and_then(|toasted| toasted.kept.get_mut(id.as_ref())) else { return };
        one.done = true;
        let action = if undone { one.undo.clone() } else { one.gone.clone() };
        At::top(&self.shared).tell(&action, None, None, Some(Value::String(id.to_string())));
    }
}
