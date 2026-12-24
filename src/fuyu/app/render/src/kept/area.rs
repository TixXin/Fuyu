use app_kit::{input::SendWhen, textarea::{Textarea, TextareaSent, TextareaSpec}};
use fuyu_view as view;
use gpui::{AppContext, Context, Entity, SharedString, Subscription, Window};

use crate::{at::At, kept::Typing, page::Page};

pub(crate) struct AreaKept {
    pub entity: Entity<Textarea>,
    submit: view::Action,
    _heard: [Subscription; 2],
}

fn spec(made: &view::Textarea) -> TextareaSpec {
    let usual = TextareaSpec::default();
    TextareaSpec {
        name: made.name.clone().into(),
        value: made.value.clone().into(),
        placeholder: made.placeholder.clone().into(),
        send: match made.send {
            view::SendWhen::Pause => SendWhen::Pause,
            view::SendWhen::Every => SendWhen::Every,
            view::SendWhen::Enter => SendWhen::Enter,
        },
        fewest: if made.fewest == 0 { usual.fewest } else { made.fewest as usize },
        most: if made.most == 0 { usual.most } else { made.most as usize },
        history: made.history,
        autofocus: made.autofocus,
        max_chars: made.max_chars as usize,
        disabled: made.disabled,
        enter_submits: made.enter_submits,
        ..usual
    }
}

impl Page {
    pub(super) fn keep_area(&mut self, made: &view::Textarea, at: At, new: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(kept) = self.kept.areas.get_mut(&made.key) {
            if new {
                let spec = spec(made);
                kept.entity.update(cx, |area, cx| area.respec(spec, window, cx));
                kept.submit = made.submit.clone();
                if let Some(typing) = self.shared.typing.borrow_mut().get_mut(&made.key) {
                    typing.on = made.on.clone();
                    typing.send = made.send;
                    typing.row = at.row;
                }
            }
            return;
        }
        let given = spec(made);
        let first: SharedString = given.value.clone();
        let entity = cx.new(|cx| Textarea::new(given, window, cx));
        let key = made.key.clone();
        let heard = cx.subscribe(&entity, move |page, _, sent: &TextareaSent, _| page.hear_area(&key, sent));
        let key = made.key.clone();
        let seen = cx.observe(&entity, move |page, area, cx| page.watch_input(&key, area.read(cx).text(cx)));
        let typing = Typing::new(at.row, made.on.clone(), made.send, view::InputKind::Text, first);
        self.shared.typing.borrow_mut().insert(made.key.clone(), typing);
        let kept = AreaKept { entity, submit: made.submit.clone(), _heard: [heard, seen] };
        self.kept.areas.insert(made.key.clone(), kept);
    }

    fn hear_area(&mut self, key: &str, sent: &TextareaSent) {
        let Some(submit) = self.kept.areas.get(key).map(|kept| kept.submit.clone()) else {
            return;
        };
        match sent {
            TextareaSent::Text(text) => self.hear_typed(key, text, false, &submit),
            TextareaSent::Entered { text, .. } => self.hear_typed(key, text, true, &submit),
            _ => {}
        }
    }
}
