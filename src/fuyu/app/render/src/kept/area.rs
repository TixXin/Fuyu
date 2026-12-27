use std::rc::Rc;

use app_kit::{input::SendWhen, textarea::{KeepPicture, Textarea, TextareaSent, TextareaSpec}};
use fuyu_view as view;
use gpui::{AppContext, Context, Entity, SharedString, Subscription, Window};
use serde_json::Value;

use crate::{at::{At, Keeps}, kept::Typing, page::Page};

pub(crate) struct AreaKept {
    pub entity: Entity<Textarea>,
    submit: view::Action,
    on_pictures: view::Action,
    _heard: [Subscription; 2],
}

fn giving(keeps: Keeps) -> KeepPicture {
    Rc::new(move |pasted, cx| {
        let kept = keeps(pasted, cx);
        cx.spawn(async move |_| kept.await.map(|id| id.to_string().into()))
    })
}

fn spec(made: &view::Textarea, keeps: Option<Keeps>) -> TextareaSpec {
    let usual = TextareaSpec::default();
    let giving = keeps.filter(|_| !made.on_pictures.is_empty()).map(giving);
    TextareaSpec {
        name: made.name.clone().into(),
        value: made.value.clone().into(),
        placeholder: made.placeholder.clone().into(),
        send: match made.send {
            view::SendWhen::Pause => SendWhen::Pause,
            view::SendWhen::Every => SendWhen::Every,
            view::SendWhen::Enter => SendWhen::Enter,
            _ => SendWhen::Enter,
        },
        fewest: if made.fewest == 0 { usual.fewest } else { made.fewest as usize },
        most: if made.most == 0 { usual.most } else { made.most as usize },
        pictures: if giving.is_some() { made.pictures as usize } else { 0 },
        giving,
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
        let keeps = self.shared.keeps.borrow().clone();
        if let Some(kept) = self.kept.areas.get_mut(&made.key) {
            if new {
                let spec = spec(made, keeps);
                kept.entity.update(cx, |area, cx| area.respec(spec, window, cx));
                kept.submit = made.submit.clone();
                kept.on_pictures = made.on_pictures.clone();
                if let Some(typing) = self.shared.typing.borrow_mut().get_mut(&made.key) {
                    typing.on = made.on.clone();
                    typing.send = made.send;
                    typing.row = at.row;
                }
            }
            return;
        }
        let given = spec(made, keeps);
        let first: SharedString = given.value.clone();
        let entity = cx.new(|cx| Textarea::new(given, window, cx).with_autofocus(self.autofocus.clone()));
        let key = made.key.clone();
        let heard = cx.subscribe(&entity, move |page, _, sent: &TextareaSent, _| page.hear_area(&key, sent));
        let key = made.key.clone();
        let seen = cx.observe(&entity, move |page, area, cx| {
            if let Some(text) = area.read(cx).settled(cx) {
                page.watch_input(&key, text);
            }
        });
        let typing = Typing::new(at.row, made.on.clone(), made.send, view::InputKind::Text, first);
        self.shared.typing.borrow_mut().insert(made.key.clone(), typing);
        let kept = AreaKept { entity, submit: made.submit.clone(), on_pictures: made.on_pictures.clone(), _heard: [heard, seen] };
        self.kept.areas.insert(made.key.clone(), kept);
    }

    fn hear_area(&mut self, key: &str, sent: &TextareaSent) {
        let Some(submit) = self.kept.areas.get(key).map(|kept| kept.submit.clone()) else {
            return;
        };
        match sent {
            TextareaSent::Text(text) => self.hear_typed(key, text, false, &submit),
            TextareaSent::Entered { text, .. } => self.hear_typed(key, text, true, &submit),
            TextareaSent::Given(ids) => self.hear_pictures(key, ids),
            _ => {}
        }
    }

    fn hear_pictures(&self, key: &str, ids: &[SharedString]) {
        let Some(action) = self.kept.areas.get(key).map(|kept| kept.on_pictures.clone()) else {
            return;
        };
        let row = self.shared.typing.borrow().get(key).and_then(|typing| typing.row.clone());
        let (list, row) = row.map(|(list, row)| (list.to_string(), row.to_string())).unzip();
        let ids = ids.iter().filter_map(|id| id.parse::<u64>().ok()).map(Value::from).collect();
        self.shared.hand_over();
        self.shared.act(&action, list, row, Some(Value::Array(ids)));
    }
}
