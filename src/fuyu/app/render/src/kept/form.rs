use std::{collections::{HashMap, HashSet}, mem::discriminant};

use app_kit::{Lang, Live, Theme, Tone, form::{Control, Field, Form, FormBrowse, FormEvent, FormListening, FormMoved, FormSpec, FormTyped, Section, Value}, input::Limits};
use fuyu_view as view;
use gpui::{AppContext, Context, Entity, PathPromptOptions, SharedString, Subscription, Task, Window};
use serde_json::Value as Json;

use crate::{at::{At, Shared}, convert, event::WRITER_PREFIX, page::Page};

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct FormKey {
    pub row: Option<(SharedString, SharedString)>,
    pub action: String,
    pub ordinal: usize,
}

#[derive(Clone, PartialEq, Eq)]
struct PathField {
    title: SharedString,
    folder: bool,
}

pub(crate) struct FormKept {
    entity: Entity<Form>,
    name: SharedString,
    on: view::Action,
    at: At,
    drives: HashMap<SharedString, SharedString>,
    listening: view::Action,
    hearing: Option<SharedString>,
    days: HashSet<SharedString>,
    disabled: HashSet<SharedString>,
    paths: HashMap<SharedString, PathField>,
    browse_seq: u64,
    browsing: HashMap<SharedString, (u64, Task<()>)>,
    _heard: [Subscription; 5],
}

pub(crate) struct Typed {
    pub form: FormKey,
    field: SharedString,
    first: Option<Json>,
    now: Option<Json>,
    early: Option<Json>,
}

fn field_event(outer: Option<&(SharedString, SharedString)>, field: &str, value: Option<Json>) -> (Option<String>, Option<String>, Option<Json>) {
    let field = field.strip_prefix('\0').unwrap_or(field);
    let Some((list, row)) = outer else {
        return (None, Some(field.to_owned()), value);
    };
    let mut data = serde_json::json!({ "field": field });
    if let Some(value) = value {
        data["value"] = value;
    }
    (Some(list.to_string()), Some(row.to_string()), Some(data))
}

impl Shared {
    pub(super) fn hand_over_forms(&self) {
        let pending: Vec<_> = self
            .typed
            .borrow_mut()
            .iter_mut()
            .filter_map(|one| {
                let now = one.now.take()?;
                one.early = Some(now.clone());
                Some((one.form.clone(), one.field.clone(), now))
            })
            .collect();
        for (form, field, value) in pending {
            let (list, row, value) = field_event(form.row.as_ref(), &field, Some(value));
            self.act(&view::Action::new(form.action), list, row, value);
        }
    }
}

impl FormKept {
    fn tell(&self, action: &view::Action, field: &SharedString, value: Option<Json>) {
        let (list, row, value) = field_event(self.at.row.as_ref(), field, value);
        self.at.tell(action, list, row, value);
    }

    pub(super) fn let_go(&mut self) {
        if let Some(row) = self.hearing.take() && !self.at.still {
            let (list, row, value) = field_event(self.at.row.as_ref(), &row, Some(Json::Bool(false)));
            self.at.shared.act(&self.listening, list, row, value);
        }
    }
}

fn drives(made: &view::Form, at: &At) -> HashMap<SharedString, SharedString> {
    let fields = made.sections.iter().flat_map(|section| &section.rows);
    let drawn = at.shared.drawn.borrow();
    fields.filter_map(|field| Some((drawn.writers.slot(field)?, field_key(&field.key)))).collect()
}

fn field_key(key: &str) -> SharedString {
    if key.starts_with('\0') { format!("\0{key}").into() } else { key.to_owned().into() }
}

fn days(made: &view::Form) -> HashSet<SharedString> {
    let fields = made.sections.iter().flat_map(|section| &section.rows);
    fields.filter(|field| matches!(field.control, view::Control::Weekdays { .. })).map(|field| field_key(&field.key)).collect()
}

fn disabled(made: &view::Form) -> HashSet<SharedString> {
    let fields = made.sections.iter().flat_map(|section| &section.rows);
    fields.filter(|field| !field.disabled.is_empty()).map(|field| field_key(&field.key)).collect()
}

fn form_name(made: &view::Form) -> SharedString {
    made.sections.first().map_or_else(SharedString::default, |section| section.title.clone().into())
}

fn paths(made: &view::Form) -> HashMap<SharedString, PathField> {
    let fields = made.sections.iter().flat_map(|section| &section.rows);
    fields.filter_map(|field| {
        if !field.disabled.is_empty() {
            return None;
        }
        let view::Control::Path { folder, .. } = field.control else { return None };
        Some((field_key(&field.key), PathField { title: field.title.clone().into(), folder }))
    }).collect()
}

fn weekdays(mut days: Vec<u64>) -> Vec<SharedString> {
    days.retain(|day| (1..=7).contains(day));
    days.sort_unstable();
    days.dedup();
    days.into_iter().map(|day| day.to_string().into()).collect()
}

fn shared(items: &[String]) -> Vec<SharedString> {
    items.iter().cloned().map(SharedString::from).collect()
}

type Lives = HashMap<String, Entity<Live>>;

fn control(field: &view::Field, at: &At, lives: &Lives, lang: Lang) -> Control {
    match &field.control {
        view::Control::Toggle(value) => Control::Toggle(*value),
        view::Control::Number { value, min, max, step, .. } => Control::Number { value: *value, limits: Limits { min: *min, max: *max, step: *step } },
        view::Control::Slider { value, min, max, step, bind, .. } => {
            let limits = Limits { min: *min, max: *max, step: *step };
            Control::Slider { value: *value, limits, unit: SharedString::default(), bound: lives.get(bind).cloned() }
        }
        view::Control::Choice { options, value, .. } => Control::Choice { options: convert::options(options, at), value: value.clone().into(), cards: false },
        view::Control::Multi { options, values, .. } => Control::Multi { options: convert::options(options, at), values: shared(values) },
        view::Control::Select { options, value, .. } => Control::Select { options: convert::options(options, at), value: value.clone().into(), search: false },
        view::Control::Text { value, placeholder, .. } => Control::Text { value: value.clone().into(), placeholder: placeholder.clone().into() },
        view::Control::List { items, max, placeholder, .. } => Control::Items { items: shared(items), most: *max as usize, placeholder: placeholder.clone().into() },
        view::Control::Status { text, tone, .. } => Control::Status { text: text.clone().into(), tone: convert::tone(*tone) },
        view::Control::Button { label, .. } => Control::Button { label: label.clone().into(), tone: Tone::Plain, confirm: None },
        view::Control::Long { value, placeholder, lines, .. } => Control::Long { value: value.clone().into(), placeholder: placeholder.clone().into(), lines: *lines as usize },
        view::Control::Shortcut { value, trouble, .. } => Control::Shortcut { value: value.clone().into(), trouble: trouble.clone().into() },
        view::Control::Secret { kept, placeholder, .. } => Control::Secret { kept: *kept, placeholder: placeholder.clone().into() },
        view::Control::Time { value, .. } => Control::Time { value: value.clone().into() },
        view::Control::Date { value, .. } => Control::Date { value: value.clone().into() },
        view::Control::Color { value, .. } => Control::Color { value: value.clone().into() },
        view::Control::Path { value, folder, .. } => Control::Path { value: value.clone().into(), folder: *folder },
        view::Control::Switches { options, on, least, .. } => Control::Switches { options: convert::options(options, at), on: shared(on), least: *least as usize },
        view::Control::Weekdays { values, .. } => Control::weekdays(weekdays(values.iter().map(|day| u64::from(*day)).collect()), lang),
        _ => Control::Status { text: SharedString::default(), tone: Tone::Plain },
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

fn field(made: &view::Field, at: &At, lives: &Lives, lang: Lang) -> Field {
    let control = control(made, at, lives, lang);
    let shape = control.value();
    let default = match (&made.control, made.default.as_ref()) {
        (view::Control::Weekdays { .. }, Some(Json::Array(days))) => Some(Value::Many(weekdays(days.iter().filter_map(Json::as_u64).collect()))),
        (_, default) => default.and_then(value),
    };
    let default = default.filter(|default| shape.is_some_and(|shape| discriminant(&shape) == discriminant(default)));
    let key = at.shared.drawn.borrow().writers.slot(made).unwrap_or_else(|| field_key(&made.key));
    Field { key, title: made.title.clone().into(), help: made.help.clone().into(), control, default, icon: None, blocked: made.disabled.clone().into(), wrong: SharedString::default(), new: made.new, beside: false, go: SharedString::default(), inherited: None, max_length: 0 }
}

fn spec(made: &view::Form, at: &At, lives: &Lives, lang: Lang) -> FormSpec {
    let sections = made.sections.iter().map(|section| Section {
        title: section.title.clone().into(),
        hint: section.hint.clone().into(),
        fields: section.rows.iter().filter(|row| !matches!(row.control, view::Control::Unknown(_))).map(|row| field(row, at, lives, lang)).collect(),
    });
    let name = form_name(made);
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
        let drives = drives(made, at);
        if let Some(kept) = self.kept.forms.get_mut(&key) {
            if new || kept.drives != drives {
                let spec = spec(made, at, &self.kept.lives, Theme::of(cx).lang);
                let name = form_name(made);
                let next_paths = paths(made);
                if kept.on != made.on || kept.name != name {
                    kept.browsing.clear();
                    self.shared.typed.borrow_mut().retain(|one| one.form != key);
                } else {
                    kept.browsing.retain(|field, _| kept.paths.get(field) == next_paths.get(field));
                }
                kept.entity.update(cx, |form, cx| form.respec(spec, window, cx));
                kept.name = name;
                kept.on = made.on.clone();
                kept.drives = drives;
                kept.listening = made.listening.clone();
                kept.days = days(made);
                kept.disabled = disabled(made);
                kept.paths = next_paths;
            }
            return kept.entity.clone();
        }
        let given = spec(made, at, &self.kept.lives, Theme::of(cx).lang);
        let entity = cx.new(|cx| Form::new(given, cx));
        let heard = {
            let key = key.clone();
            cx.subscribe(&entity, move |page, _, event: &FormEvent, _| page.hear_form(&key, event))
        };
        let moved = {
            let key = key.clone();
            cx.subscribe(&entity, move |page, _, event: &FormMoved, _| page.drive_form(&key, event))
        };
        let listened = {
            let key = key.clone();
            cx.subscribe(&entity, move |page, _, event: &FormListening, _| page.hear_listening(&key, event))
        };
        let typed = {
            let key = key.clone();
            cx.subscribe(&entity, move |page, _, event: &FormTyped, cx| page.note_typed(&key, event, cx))
        };
        let browsed = {
            let key = key.clone();
            cx.subscribe(&entity, move |page, _, event: &FormBrowse, cx| page.browse(&key, event, cx))
        };
        let kept = FormKept { entity: entity.clone(), name: form_name(made), on: made.on.clone(), at: at.clone(), drives, listening: made.listening.clone(), hearing: None, days: days(made), disabled: disabled(made), paths: paths(made), browse_seq: 0, browsing: HashMap::new(), _heard: [heard, moved, listened, typed, browsed] };
        self.kept.forms.insert(key, kept);
        entity
    }

    fn browse(&mut self, key: &FormKey, event: &FormBrowse, cx: &mut Context<Self>) {
        let Some(kept) = self.kept.forms.get_mut(key) else { return };
        if kept.at.still {
            return;
        }
        let Some(expected) = kept.paths.get(&event.key).filter(|path| path.folder == event.folder).cloned() else {
            return;
        };
        kept.browse_seq += 1;
        let ticket = kept.browse_seq;
        let (on, name) = (kept.on.clone(), kept.name.clone());
        let chosen = cx.prompt_for_paths(PathPromptOptions { files: !event.folder, directories: event.folder, multiple: false, prompt: None });
        let (key, field) = (key.clone(), event.key.clone());
        let task = cx.spawn(async move |page, cx| {
            let path = chosen.await.ok().and_then(Result::ok).flatten().and_then(|paths| paths.first().map(|path| path.to_string_lossy().into_owned()));
            let _ = page.update(cx, |page, _| {
                let Some(kept) = page.kept.forms.get_mut(&key) else { return };
                if kept.browsing.get(&field).is_none_or(|(current, _)| *current != ticket) {
                    return;
                }
                kept.browsing.remove(&field);
                if let Some(path) = path
                    && kept.on == on
                    && kept.name == name
                    && kept.paths.get(&field) == Some(&expected)
                {
                    kept.tell(&kept.on, &field, Some(Json::String(path)));
                }
            });
        });
        kept.browsing.insert(event.key.clone(), (ticket, task));
    }

    fn note_typed(&mut self, key: &FormKey, event: &FormTyped, cx: &mut Context<Self>) {
        let now = event.value.as_ref().map(json);
        let settled = now.is_none().then(|| {
            self.kept.forms.get(key).and_then(|kept| kept.entity.read(cx).settled_value(&event.key, cx))
        }).flatten();
        let editable = self.kept.forms.get(key).is_some_and(|kept| {
            !kept.disabled.contains(&event.key) && kept.entity.read(cx).value(&event.key).is_some()
        });
        let mut back = None;
        {
            let mut typed = self.shared.typed.borrow_mut();
            match typed.iter().position(|one| one.form == *key && one.field == event.key) {
                Some(at) if now.is_none() && typed[at].early.is_some() => {
                    if !editable {
                        typed.remove(at);
                    } else if let Some(current) = settled {
                        let current_json = json(&current);
                        let one = typed.remove(at);
                        if one.first.as_ref() == Some(&current_json) && one.early.as_ref() != Some(&current_json) {
                            back = Some((current, current_json));
                        }
                    }
                }
                Some(at) => {
                    let one = &mut typed[at];
                    one.now = now.filter(|now| one.early.as_ref() != Some(now));
                }
                None if now.is_some() => {
                    let first = self.kept.forms.get(key)
                        .and_then(|kept| kept.entity.read(cx).sent_value(&event.key, cx))
                        .map(|value| json(&value));
                    typed.push(Typed { form: key.clone(), field: event.key.clone(), first, now, early: None });
                }
                None => {}
            }
            typed.retain(|one| one.now.is_some() || one.early.is_some());
        }
        if let Some((current, back_json)) = back
            && let Some(kept) = self.kept.forms.get(key)
            && !kept.at.still
        {
            kept.entity.update(cx, |form, cx| form.sync_value(&event.key, &current, cx));
            let (list, row, value) = field_event(kept.at.row.as_ref(), &event.key, Some(back_json));
            self.shared.act(&kept.on, list, row, value);
        }
    }

    fn hear_listening(&mut self, key: &FormKey, event: &FormListening) {
        if let Some(kept) = self.kept.forms.get_mut(key) {
            kept.hearing = event.on.then(|| event.key.clone());
            kept.tell(&kept.listening, &event.key, Some(Json::Bool(event.on)));
        }
    }

    fn drive_form(&mut self, key: &FormKey, moved: &FormMoved) {
        if let Some(kept) = self.kept.forms.get(key)
            && kept.drives.contains_key(&moved.key)
        {
            kept.at.drive(&moved.key, moved.value, false);
        }
    }

    fn hear_form(&mut self, key: &FormKey, event: &FormEvent) {
        if let FormEvent::Change { key: field, value } = event {
            let mut typed = self.shared.typed.borrow_mut();
            let held = typed.iter().position(|one| one.form == *key && one.field == *field).map(|at| typed.remove(at));
            if held.and_then(|one| one.early).is_some_and(|early| early == json(value)) {
                return;
            }
        }
        let Some(kept) = self.kept.forms.get(key) else {
            return;
        };
        let (row, value) = match event {
            FormEvent::Change { key, value: Value::Number(value) } if key.starts_with(WRITER_PREFIX) => {
                let Some(field) = kept.drives.get(key) else { return };
                kept.at.drive(key, *value, true);
                (field, Some(Json::from(*value)))
            }
            FormEvent::Change { key, value: Value::Many(days) } if kept.days.contains(key) => (key, Some(Json::Array(days.iter().filter_map(|day| day.parse::<u8>().ok()).map(Json::from).collect()))),
            FormEvent::Change { key, value } => (key, Some(json(value))),
            FormEvent::Press(key) => (key, Some(Json::Null)),
        };
        kept.tell(&kept.on, row, value);
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc, time::Duration};

    use fuyu_view::{Control, Field, Section, form};
    use gpui::TestAppContext;

    use super::*;

    struct Guard(Rc<Cell<bool>>);

    impl Drop for Guard {
        fn drop(&mut self) {
            self.0.set(true);
        }
    }

    #[gpui::test]
    fn browsing_tasks_are_kept_per_field_and_pruned_on_field_or_tab_change(cx: &mut TestAppContext) {
        cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
        let (_, cx) = cx.add_window_view(|_, _| Page::new(|_| {}));
        let (dropped_a, dropped_b) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
        let (a_flag, b_flag) = (Rc::clone(&dropped_a), Rc::clone(&dropped_b));
        let two = || {
            let rows = vec![
                Field::new("a", "路径甲", Control::path(String::new(), false)),
                Field::new("b", "路径乙", Control::path(String::new(), true)),
            ];
            form([Section::new(rows).with_title("页甲".into())]).on("set")
        };
        let page = cx.update(|window, cx| {
            let page = cx.new(|_| Page::new(|_| {}));
            page.update(cx, |page, cx| {
                page.set(two().into(), window, cx);
                let kept = page.kept.forms.values_mut().next().expect("form kept");
                let hold = |flag: Rc<Cell<bool>>, cx: &mut Context<Page>| {
                    let guard = Guard(flag);
                    cx.spawn(async move |_, cx| {
                        let _guard = guard;
                        cx.background_executor().timer(Duration::from_secs(60)).await;
                    })
                };
                kept.browsing.insert("a".into(), (1, hold(a_flag, cx)));
                kept.browsing.insert("b".into(), (2, hold(b_flag, cx)));
            });
            page
        });
        cx.run_until_parked();
        assert!(!dropped_a.get() && !dropped_b.get());
        cx.update(|window, cx| {
            let only_b = form([Section::new(vec![Field::new("b", "路径乙", Control::path(String::new(), true))]).with_title("页甲".into())]).on("set");
            page.update(cx, |page, cx| page.set(only_b.into(), window, cx));
        });
        cx.run_until_parked();
        assert!(dropped_a.get() && !dropped_b.get());
        cx.update(|window, cx| {
            let switched = form([Section::new(vec![Field::new("b", "路径乙", Control::path(String::new(), true))]).with_title("页乙".into())]).on("set");
            page.update(cx, |page, cx| page.set(switched.into(), window, cx));
        });
        cx.run_until_parked();
        assert!(dropped_b.get());
    }
}
