mod pictures;

use std::rc::Rc;

use app_kit::{input::SendWhen, textarea::{Textarea, TextareaSent, TextareaSpec}};
use fuyu_view as view;
use gpui::{AppContext, Context, Entity, SharedString, Subscription, Window};

use crate::{at::At, kept::Typing, page::Page};
use pictures::Pictures;

struct Field {
    key: String,
    row: Option<(SharedString, SharedString)>,
}

pub(crate) struct AreaKept {
    pub entity: Entity<Textarea>,
    field: Rc<Field>,
    on: view::Action,
    send: view::SendWhen,
    disabled: bool,
    submit: view::Action,
    enters: bool,
    pictures: Pictures,
    _given: Subscription,
    writing: [Subscription; 2],
    entered: Subscription,
}

impl Field {
    fn current<'a>(&self, page: &'a Page, area: &Entity<Textarea>) -> Option<&'a AreaKept> {
        let kept = page.kept.areas.get(&self.key)?;
        if kept.disabled || kept.entity != *area {
            return None;
        }
        let typing = page.shared.typing.borrow();
        let typing = typing.get(&self.key)?;
        (typing.row == self.row && typing.on == kept.on && typing.send == kept.send).then_some(kept)
    }

    fn given(self: &Rc<Self>, entity: &Entity<Textarea>, cx: &mut Context<Page>) -> Subscription {
        let field = self.clone();
        cx.subscribe(entity, move |page, area, sent: &TextareaSent, _| {
            let TextareaSent::Given(ids) = sent else { return };
            let Some(kept) = field.current(page, &area) else { return };
            let Some((action, value)) = kept.pictures.take(ids) else { return };
            let (list, row) = field.row.as_ref().map(|(list, row)| (list.to_string(), row.to_string())).unzip();
            page.shared.hand_over();
            page.shared.act(action, list, row, Some(value));
        })
    }

    fn writing(self: &Rc<Self>, entity: &Entity<Textarea>, cx: &mut Context<Page>) -> [Subscription; 2] {
        let field = self.clone();
        let heard = cx.subscribe(entity, move |page, area, sent: &TextareaSent, _| {
            if let TextareaSent::Text(text) = sent
                && let Some(kept) = field.current(page, &area)
                && kept.send != view::SendWhen::Enter
                && !kept.on.is_empty()
            {
                page.hear_typed(&field.key, text, false, &view::Action::default());
            }
        });
        let field = self.clone();
        let seen = cx.observe(entity, move |page, area, cx| {
            if field.current(page, &area).is_some() && let Some(text) = area.read(cx).settled(cx) {
                page.watch_input(&field.key, text);
            }
        });
        [heard, seen]
    }

    fn entered(self: &Rc<Self>, entity: &Entity<Textarea>, submit: view::Action, cx: &mut Context<Page>) -> Subscription {
        let field = self.clone();
        cx.subscribe(entity, move |page, area, sent: &TextareaSent, _| {
            if let TextareaSent::Entered { text, .. } = sent && field.current(page, &area).is_some() {
                page.hear_typed(&field.key, text, true, &submit);
            }
        })
    }
}

fn sending(made: &view::Textarea) -> view::SendWhen {
    match made.send {
        view::SendWhen::Pause | view::SendWhen::Every => made.send,
        _ => view::SendWhen::Enter,
    }
}

fn spec(made: &view::Textarea, pictures: &Pictures) -> TextareaSpec {
    let usual = TextareaSpec::default();
    let giving = pictures.giving();
    TextareaSpec {
        name: made.name.clone().into(),
        value: made.value.clone().into(),
        placeholder: made.placeholder.clone().into(),
        send: match made.send {
            view::SendWhen::Pause => SendWhen::Pause,
            view::SendWhen::Every => SendWhen::Every,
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

impl AreaKept {
    pub(crate) fn clear_pictures(&self) {
        self.pictures.clear();
    }

    fn typing(&self, first: SharedString) -> Typing {
        let on = if self.disabled { view::Action::default() } else { self.on.clone() };
        Typing::new(self.field.row.clone(), on, self.send, view::InputKind::Text, first)
    }

    fn renew(&mut self, made: &view::Textarea, at: &At, window: &mut Window, cx: &mut Context<Page>) {
        let pictures_changed = self.pictures.bind(self.entity.entity_id(), made, at.shared.keeps.borrow().clone());
        let given = spec(made, &self.pictures);
        let enters = made.enter_submits || given.send == SendWhen::Enter;
        let send = sending(made);
        let send_changed = self.send != send;
        let changed_field = self.on != made.on;
        let writing_changed = changed_field || send_changed || self.disabled != made.disabled;
        let submit_changed = writing_changed || self.submit != made.submit || self.enters != enters;
        if (made.disabled && !self.disabled) || (send_changed && !changed_field) {
            at.shared.hand_over_box(&made.key);
        }
        if submit_changed || pictures_changed {
            self.entered = self.field.entered(&self.entity, made.submit.clone(), cx);
            self.submit = made.submit.clone();
            self.enters = enters;
        }
        if writing_changed {
            self.writing = self.field.writing(&self.entity, cx);
            self.on = made.on.clone();
            self.send = send;
            self.disabled = made.disabled;
        }
        self.entity.update(cx, |area, cx| {
            if pictures_changed {
                area.set_pictures([], cx);
            } else if submit_changed && !send_changed && self.pictures.may_be_waiting() {
                area.respec(TextareaSpec { send: SendWhen::Leave, enter_submits: enters, ..given.clone() }, window, cx);
            }
            if writing_changed {
                let draft = if changed_field && !made.disabled {
                    let known = at.shared.typing.borrow().get(&made.key).map(|typing| typing.known().clone());
                    known.and_then(|known| appended(&known, &area.text(cx), &made.value))
                } else {
                    None
                };
                let typing = if let Some(added) = draft {
                    if !added.is_empty() {
                        area.append(added, window, cx);
                    }
                    let mut typing = self.typing(given.value.clone());
                    if let Some(text) = area.settled(cx) {
                        typing.edited(text, true);
                    }
                    typing
                } else {
                    let first = if changed_field { given.value.clone() } else { area.text(cx) };
                    if changed_field || area.settled(cx).is_some() {
                        area.set_text(first.clone(), window, cx);
                    }
                    self.typing(first)
                };
                at.shared.typing.borrow_mut().insert(made.key.clone(), typing);
            }
            area.respec(given, window, cx);
        });
    }
}

fn appended<'a>(known: &str, mine: &str, value: &'a str) -> Option<&'a str> {
    if known.is_empty() || mine == known {
        return None;
    }
    let added = value.strip_prefix(known).filter(|added| added.is_empty() || added.starts_with('\n'))?;
    Some(if mine == value { "" } else { added })
}

impl Page {
    pub(super) fn keep_area(&mut self, made: &view::Textarea, at: At, new: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(kept) = self.kept.areas.get_mut(&made.key) && kept.field.row == at.row {
            if new {
                kept.renew(made, &at, window, cx);
            }
            return;
        }
        let field = Rc::new(Field { key: made.key.clone(), row: at.row });
        let mut pictures = Pictures::default();
        let entity = cx.new(|cx| {
            pictures.bind(cx.entity_id(), made, self.shared.keeps.borrow().clone());
            Textarea::new(spec(made, &pictures), window, cx).with_autofocus(self.autofocus.clone())
        });
        let send = sending(made);
        let enters = made.enter_submits || send == view::SendWhen::Enter;
        let kept = AreaKept {
            _given: field.given(&entity, cx),
            writing: field.writing(&entity, cx),
            entered: field.entered(&entity, made.submit.clone(), cx),
            entity, field, pictures, enters, send,
            on: made.on.clone(),
            disabled: made.disabled,
            submit: made.submit.clone(),
        };
        let first = kept.entity.read(cx).text(cx);
        self.shared.typing.borrow_mut().insert(made.key.clone(), kept.typing(first));
        self.kept.areas.insert(made.key.clone(), kept);
    }
}
