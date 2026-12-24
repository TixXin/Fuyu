use std::{mem::discriminant, rc::Rc};

use app_kit::{Tone, form::{Control, Field, Form, FormEvent, FormSpec, Section, Value}, input::Limits, slider::Slider};
use fuyu_view as view;
use gpui::{AppContext, Context, Entity, IntoElement, SharedString, Subscription, Window};
use serde_json::Value as Json;

use crate::{at::At, convert, draw, page::Page};

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct FormKey {
    pub row: Option<(SharedString, SharedString)>,
    pub action: String,
    pub ordinal: usize,
}

pub(crate) struct FormKept {
    entity: Entity<Form>,
    on: view::Action,
    at: At,
    _heard: Subscription,
}

fn shared(items: &[String]) -> Vec<SharedString> {
    items.iter().cloned().map(SharedString::from).collect()
}

fn control(field: &view::Field, on: &view::Action, at: &At) -> Control {
    match &field.control {
        view::Control::Toggle(value) => Control::Toggle(*value),
        view::Control::Number { value, min, max, step } => Control::Number { value: *value, limits: Limits { min: *min, max: *max, step: *step } },
        view::Control::Slider { value, min, max, step, bind } if bind.is_empty() => {
            Control::Slider { value: *value, limits: Limits { min: *min, max: *max, step: *step }, unit: SharedString::default(), bound: None }
        }
        view::Control::Slider { value, min, max, step, bind } => {
            let (value, min, max, step, channel) = (*value, *min, *max, *step, bind.clone());
            let (at, on, row, name) = (at.clone(), on.clone(), field.key.clone(), SharedString::from(field.title.clone()));
            Control::Custom(Rc::new(move |_, _| {
                let slider = Slider::new("control", name.clone(), min, max, value).step(step).reading(true).wheel(false);
                let (from, on, row) = (at.clone(), on.clone(), row.clone());
                draw::slider_of(slider, &channel, false, &at, move |value| from.tell(&on, None, Some(row.clone()), Some(Json::from(value)))).into_any_element()
            }))
        }
        view::Control::Choice { options, value } => Control::Choice { options: convert::options(options, at), value: value.clone().into(), cards: false },
        view::Control::Multi { options, values } => Control::Multi { options: convert::options(options, at), values: shared(values) },
        view::Control::Select { options, value } => Control::Select { options: convert::options(options, at), value: value.clone().into(), search: false },
        view::Control::Text { value, placeholder } => Control::Text { value: value.clone().into(), placeholder: placeholder.clone().into() },
        view::Control::List { items, max, placeholder } => Control::Items { items: shared(items), most: *max as usize, placeholder: placeholder.clone().into() },
        view::Control::Status { text, tone } => Control::Status { text: text.clone().into(), tone: convert::tone(*tone) },
        view::Control::Button { label } => Control::Button { label: label.clone().into(), tone: Tone::Plain, confirm: None },
    }
}

fn value(json: &Json) -> Option<Value> {
    Some(match json {
        Json::Bool(flag) => Value::Flag(*flag),
        Json::Number(number) => Value::Number(number.as_f64()?),
        Json::String(text) => Value::Text(text.clone().into()),
        Json::Array(items) => Value::Many(items.iter().map(|item| item.as_str().map(|item| SharedString::from(item.to_owned()))).collect::<Option<_>>()?),
        Json::Null | Json::Object(_) => return None,
    })
}

fn field(made: &view::Field, on: &view::Action, at: &At) -> Field {
    let control = control(made, on, at);
    let shape = control.value();
    let default = made.default.as_ref().and_then(value).filter(|default| shape.is_some_and(|shape| discriminant(&shape) == discriminant(default)));
    Field { key: made.key.clone().into(), title: made.title.clone().into(), help: made.help.clone().into(), control, default, blocked: made.disabled.clone().into(), new: made.new }
}

fn spec(made: &view::Form, at: &At) -> FormSpec {
    let sections = made.sections.iter().map(|section| Section {
        title: section.title.clone().into(),
        hint: section.hint.clone().into(),
        fields: section.rows.iter().map(|row| field(row, &made.on, at)).collect(),
    });
    let name = made.sections.first().map_or_else(SharedString::default, |section| section.title.clone().into());
    FormSpec { name, sections: sections.collect(), search: false }
}

fn json(value: &Value) -> Json {
    match value {
        Value::Flag(flag) => Json::Bool(*flag),
        Value::Number(number) => Json::from(*number),
        Value::Text(text) => Json::String(text.to_string()),
        Value::Many(items) => Json::Array(items.iter().map(|item| Json::String(item.to_string())).collect()),
    }
}

impl Page {
    pub(super) fn keep_form(&mut self, key: FormKey, made: &view::Form, at: &At, new: bool, window: &mut Window, cx: &mut Context<Self>) -> Entity<Form> {
        if let Some(kept) = self.kept.forms.get_mut(&key) {
            if new {
                let spec = spec(made, at);
                kept.entity.update(cx, |form, cx| form.respec(spec, window, cx));
                kept.on = made.on.clone();
            }
            return kept.entity.clone();
        }
        let given = spec(made, at);
        let entity = cx.new(|cx| Form::new(given, cx));
        let heard = {
            let key = key.clone();
            cx.subscribe(&entity, move |page, _, event: &FormEvent, _| page.hear_form(&key, event))
        };
        self.kept.forms.insert(key, FormKept { entity: entity.clone(), on: made.on.clone(), at: at.clone(), _heard: heard });
        entity
    }

    fn hear_form(&mut self, key: &FormKey, event: &FormEvent) {
        let Some(kept) = self.kept.forms.get(key) else {
            return;
        };
        let (row, value) = match event {
            FormEvent::Change { key, value } => (key, Some(json(value))),
            FormEvent::Press(key) => (key, None),
        };
        kept.at.tell(&kept.on, None, Some(row.to_string()), value);
    }
}
