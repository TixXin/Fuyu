mod blocks;
mod catch;
mod items;
mod order;
mod picks;
mod point;
mod reset;
mod reveal;
mod search;
mod spec;

use std::{collections::{HashMap, HashSet}, rc::Rc};

use gpui::{AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder};

pub use blocks::{FormAction, Record, RecordEdit, Request};
pub use catch::{Caught, caught, naming};
pub use reset::FormReset;
pub use search::{FormSearched, SEARCH_SETTLES};
pub use spec::{Control, Field, FormSpec, Section, Sounds, Value};

use crate::{badge::Badge, button::{Button, ButtonStyle}, choice::Choice, control::{Cut, FADED, Lettered, Outlined}, empty::{Empty, EmptyKind}, icon::Icon, input::{Input, InputKind, InputSent, InputSpec, SendWhen, number_text}, popup::watch_bounds, select::Select, slider::{SlidePhase, Slider}, textarea::{Textarea, TextareaSent, TextareaSpec}, theme::{Radius, Size, Theme, Tone, unit}, toggle::Toggle, words::{Lang, Word}};

use catch::Listening;
use items::Items;
use order::Switches;
use point::Pointed;
use spec::found;

#[derive(Clone, Debug, PartialEq)]
pub enum FormEvent {
    Change { key: SharedString, value: Value },
    Press(SharedString),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormSlide {
    pub key: SharedString,
    pub event: crate::slider::SlideEvent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormMoved {
    pub key: SharedString,
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormCanceled {
    pub key: SharedString,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormListening {
    pub key: SharedString,
    pub on: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormTyped {
    pub key: SharedString,
    pub value: Option<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormBrowse {
    pub key: SharedString,
    pub folder: bool,
}

pub struct Form {
    blocks: blocks::Blocks,
    spec: FormSpec,
    query: SharedString,
    search: Option<(Entity<Input>, Subscription)>,
    inputs: HashMap<SharedString, (Entity<Input>, [Subscription; 2])>,
    longs: HashMap<SharedString, (Entity<Textarea>, [Subscription; 2])>,
    sliders: HashMap<SharedString, Entity<gpui::FocusHandle>>,
    toggles: HashMap<SharedString, gpui::FocusHandle>,
    listening: Option<Listening>,
    pointed: Option<Pointed>,
    reveal: Option<reveal::Rows>,
    unsent: HashMap<SharedString, Value>,
    reset_keys: HashMap<SharedString, bool>,
    reset_revision: usize,
    reset_press: Option<reset::ResetPress>,
    sounds: Option<Sounds>,
    is_stale: bool,
    search_lang: Option<Lang>,
    suggesting: HashSet<SharedString>,
    matched: HashMap<SharedString, (SharedString, Vec<SharedString>)>,
}

impl EventEmitter<FormEvent> for Form {}

impl EventEmitter<FormAction> for Form {}

impl EventEmitter<FormSlide> for Form {}

impl EventEmitter<FormMoved> for Form {}

impl EventEmitter<FormCanceled> for Form {}

impl EventEmitter<FormListening> for Form {}

impl EventEmitter<FormTyped> for Form {}

impl EventEmitter<FormBrowse> for Form {}

impl Form {
    pub fn new(mut spec: FormSpec, _: &mut Context<Self>) -> Self {
        blocks::normalize_records(&mut spec);
        Self { blocks: blocks::Blocks::default(), spec, query: SharedString::default(), search: None, inputs: HashMap::new(), longs: HashMap::new(), sliders: HashMap::new(), toggles: HashMap::new(), listening: None, pointed: None, reveal: None, unsent: HashMap::new(), reset_keys: HashMap::new(), reset_revision: 0, reset_press: None, sounds: None, is_stale: false, search_lang: None, suggesting: HashSet::new(), matched: HashMap::new() }
    }

    pub fn sounding(mut self, sounds: Sounds) -> Self {
        self.sounds = Some(sounds);
        self
    }

    pub fn respec(&mut self, mut spec: FormSpec, window: &mut Window, cx: &mut Context<Self>) {
        blocks::normalize_records(&mut spec);
        self.reset_keys.clear();
        self.invalidate_reset_actions();
        let heard = self.listening.as_ref().and_then(|listening| self.shortcut_target(&listening.key));
        self.inputs.retain(|key, _| {
            let credential = |spec: &FormSpec| spec.sections.iter().flat_map(|s| &s.fields)
                .any(|f| f.key == *key && matches!(f.control, Control::Credential { .. } | Control::Secret { .. }));
            credential(&self.spec) == credential(&spec)
        });
        let switched = self.spec.name != spec.name;
        self.is_stale |= switched;
        let previous = std::mem::replace(&mut self.spec, spec);
        self.prune_blocks();
        if let Some(listening) = &self.listening
            && (switched || heard.is_none() || heard != self.shortcut_target(&listening.key))
        {
            self.unlisten(window, cx);
        }
        let fields: HashMap<_, _> = self.spec.sections.iter().flat_map(|section| &section.fields).flat_map(|f| std::iter::once(f).chain(f.cells())).map(|field| {
            (field.key.clone(), (typed(&field.control), slider_target(field)))
        }).collect();
        for field in previous.sections.iter().flat_map(|section| &section.fields).flat_map(|f| std::iter::once(f).chain(f.cells())) {
            if !matches!(field.control, Control::Slider { .. }) {
                continue;
            }
            let target = fields.get(&field.key).and_then(|(_, target)| *target);
            if switched || target.is_none() || target != slider_target(field) {
                self.sliders.remove(&field.key);
            }
        }
        if switched {
            self.toggles.clear();
        } else {
            let toggle_keys: HashSet<_> = self.spec.sections.iter().flat_map(|s| &s.fields).flat_map(|f| std::iter::once(f).chain(f.cells()))
                .filter(|f| matches!(f.control, Control::Toggle(_)))
                .map(|f| f.key.clone())
                .collect();
            self.toggles.retain(|key, _| toggle_keys.contains(key));
        }
        self.inputs.retain(|key, _| fields.contains_key(key));
        for (key, (input, _)) in &self.inputs {
            let Some((Some(text), _)) = fields.get(key) else {
                continue;
            };
            let busy = gpui::Focusable::focus_handle(input.read(cx), cx).is_focused(window);
            if busy {
                input.update(cx, |input, cx| input.offer(text.clone(), window, cx));
            } else if input.read(cx).problem().is_none() && input.read(cx).text(cx) != *text {
                input.update(cx, |input, cx| input.set_text(text.clone(), window, cx));
            }
        }
        self.longs.retain(|key, _| fields.contains_key(key));
        let gone: Vec<_> = self.unsent.keys().filter(|key| !fields.contains_key(*key)).cloned().collect();
        for key in gone {
            self.note(&key, None, cx);
        }
        for (key, (long, _)) in &self.longs {
            let Some((Some(text), _)) = fields.get(key) else {
                continue;
            };
            let busy = gpui::Focusable::focus_handle(long.read(cx), cx).is_focused(window);
            if busy {
                long.update(cx, |long, cx| long.offer(text.clone(), window, cx));
            } else if long.read(cx).text(cx) != *text {
                long.update(cx, |long, cx| long.set_text(text.clone(), window, cx));
            }
        }
        cx.notify();
    }

    pub fn value(&self, key: &str) -> Option<Value> {
        self.field(key)?.control.value()
    }

    pub fn sent_value(&self, key: &str, cx: &gpui::App) -> Option<Value> {
        let field = self.field(key)?;
        let sent = match &field.control {
            Control::Number { .. } | Control::Text { .. } | Control::Limited { lines: 0 | 1, .. } | Control::Time { .. } => {
                self.inputs.get(key).map(|(input, _)| input.read(cx).sent().clone())
            }
            Control::Long { .. } | Control::Limited { .. } => {
                self.longs.get(key).map(|(long, _)| long.read(cx).sent().clone())
            }
            _ => None,
        };
        sent.and_then(|text| self.parsed_value(key, text)).or_else(|| field.control.value())
    }

    pub fn settled_value(&self, key: &str, cx: &gpui::App) -> Option<Value> {
        let field = self.field(key).filter(|field| field.blocked.is_empty())?;
        let text = match &field.control {
            Control::Number { .. } | Control::Text { .. } | Control::Limited { lines: 0 | 1, .. } | Control::Time { .. } => {
                self.inputs.get(key)?.0.read(cx).tidied(cx)?.into()
            }
            Control::Long { .. } | Control::Limited { .. } => {
                self.longs.get(key)?.0.read(cx).tidied(cx)?
            }
            _ => return None,
        };
        self.parsed_value(key, text)
    }

    pub fn sync_value(&mut self, key: &str, value: &Value, cx: &mut Context<Self>) {
        if let Some(field) = self.spec.sections.iter_mut().flat_map(|section| &mut section.fields).find(|field| field.key == key && field.blocked.is_empty())
            && field.control.value().as_ref() != Some(value)
        {
            field.control.set(value);
            cx.notify();
        }
    }

    fn parsed_value(&self, key: &str, text: SharedString) -> Option<Value> {
        match self.field(key)?.control {
            Control::Number { .. } => text.parse().ok().map(Value::Number),
            Control::Text { .. } | Control::Long { .. } | Control::Limited { .. } | Control::Time { .. } => Some(Value::Text(text)),
            _ => None,
        }
    }

    pub fn holding_slide(&self, key: &str) -> bool {
        self.sliders.contains_key(key) && self.reset_press.as_ref().is_some_and(|press| press.key == key && press.edit.is_some())
    }

    pub fn focus_field(&self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(field) = self.field(key).filter(|field| field.blocked.is_empty()) else {
            return false;
        };
        let handle = match &field.control {
            Control::Toggle(_) => self.toggles.get(key).cloned(),
            Control::Number { .. } | Control::Text { .. } | Control::Limited { lines: 0 | 1, .. } | Control::Time { .. } | Control::Secret { .. } | Control::Credential { kept: Some(_), .. } => {
                self.inputs.get(key).map(|(input, _)| gpui::Focusable::focus_handle(input.read(cx), cx))
            }
            Control::Long { .. } | Control::Limited { .. } => {
                self.longs.get(key).map(|(long, _)| gpui::Focusable::focus_handle(long.read(cx), cx))
            }
            _ => None,
        };
        let Some(handle) = handle.filter(|handle| handle.is_rendered(window)) else {
            return false;
        };
        window.focus(&handle, cx);
        true
    }

    fn field(&self, key: &str) -> Option<&Field> {
        self.spec.sections.iter().flat_map(|section| &section.fields).flat_map(|f| std::iter::once(f).chain(f.cells())).find(|field| field.key == key)
    }

    fn change(&mut self, key: &SharedString, value: Value, cx: &mut Context<Self>) {
        if self.field(key).is_none_or(|field| !field.blocked.is_empty()) { return; }
        if let Some((key, edit)) = self.cell_edit(key, &value) {
            cx.emit(FormAction::Record { key, edit });
            return;
        }
        if let Some(Control::Credential { .. }) = self.field(key).map(|f| &f.control) {
            if let Value::Text(text) = value {
                cx.emit(FormAction::Secret { key: key.clone(), replacement: (!text.is_empty()).then_some(text) });
            }
            return;
        }
        let field = self.spec.sections.iter_mut().flat_map(|section| &mut section.fields).find(|field| field.key == *key);
        let Some(field) = field.filter(|field| field.blocked.is_empty() && (field.control.follows() || field.control.value().as_ref() != Some(&value))) else {
            return;
        };
        if let Some(press) = self.reset_press.as_mut().filter(|press| press.key == *key) {
            press.edit = Some(value);
            return;
        }
        field.control.set(&value);
        cx.emit(FormEvent::Change { key: key.clone(), value });
        cx.notify();
    }

    fn note(&mut self, key: &SharedString, text: Option<SharedString>, cx: &mut Context<Self>) {
        if text.is_none() && self.reset_press.as_ref().is_some_and(|press| press.key == *key && press.edit.is_some()) {
            return;
        }
        let value = text.and_then(|text| self.parsed_value(key, text));
        if self.unsent.get(key) == value.as_ref() {
            return;
        }
        match &value {
            Some(value) => self.unsent.insert(key.clone(), value.clone()),
            None => self.unsent.remove(key),
        };
        cx.emit(FormTyped { key: key.clone(), value });
    }

    fn long(&mut self, field: &Field, placeholder: &SharedString, lines: usize, window: &mut Window, cx: &mut Context<Self>) -> Entity<Textarea> {
        let max_chars = match field.control { Control::Limited { max, .. } => max, _ => 0 };
        let spec = TextareaSpec { max_chars, name: field.title.clone(), value: typed(&field.control).unwrap_or_default(), placeholder: placeholder.clone(), most: lines.max(2), disabled: !field.blocked.is_empty(), ..TextareaSpec::default() };
        if let Some((long, _)) = self.longs.get(&field.key) {
            let long = long.clone();
            long.update(cx, |long, cx| long.respec(spec, window, cx));
            return long;
        }
        let long = cx.new(|cx| Textarea::new(spec, window, cx));
        let key = field.key.clone();
        let heard = cx.subscribe(&long, move |this, _, sent: &TextareaSent, cx| match sent {
            TextareaSent::Text(text) | TextareaSent::Entered { text, .. } => this.change(&key, Value::Text(text.clone()), cx),
            TextareaSent::Pictures(_) | TextareaSent::Given(_) => {}
        });
        let key = field.key.clone();
        let seen = cx.observe(&long, move |this, long, cx| this.note(&key, long.read(cx).unsent(cx), cx));
        self.longs.insert(field.key.clone(), (long.clone(), [heard, seen]));
        long
    }

    fn input(&mut self, field: &Field, window: &mut Window, cx: &mut Context<Self>) -> Entity<Input> {
        let mut spec = InputSpec { name: field.title.clone(), value: typed(&field.control).unwrap_or_default(), disabled: !field.blocked.is_empty(), ..InputSpec::default() };
        match &field.control {
            Control::Number { limits, .. } => {
                spec.kind = InputKind::Number;
                spec.limits = *limits;
            }
            Control::Text { placeholder, .. } => {
                spec.placeholder = if placeholder.is_empty() { Word::NotSet.shared(Theme::of(cx).lang) } else { placeholder.clone() };
            }
            Control::Limited { placeholder, max, .. } => {
                spec.placeholder = placeholder.clone();
                spec.max_chars = *max;
            }
            Control::Credential { kept, placeholder, .. } => {
                spec.kind = InputKind::Password;
                spec.send = SendWhen::Leave;
                spec.max_chars = 8192;
                spec.sealed = true;
                let lang = Theme::of(cx).lang;
                spec.placeholder = match kept {
                    Some(true) => Word::Kept.shared(lang),
                    _ if placeholder.is_empty() => Word::NotFilled.shared(lang),
                    _ => format!("{} · {placeholder}", Word::NotFilled.text(lang)).into(),
                };
            }
            Control::Time { .. } => spec.kind = InputKind::Time,
            Control::Secret { kept, placeholder } => {
                spec.kind = InputKind::Password;
                spec.send = SendWhen::Enter;
                spec.placeholder = if *kept { Word::Kept.shared(Theme::of(cx).lang) } else { placeholder.clone() };
            }
            Control::Items { placeholder, .. } | Control::Strings { placeholder, .. } => {
                let add = Word::Add.shared(Theme::of(cx).lang);
                spec.name = format!("{add} {}", field.title).into();
                spec.placeholder = if placeholder.is_empty() { add } else { placeholder.clone() };
                spec.send = SendWhen::Enter;
                spec.max_chars = field.max_length;
            }
            _ => {}
        }
        if let Some((input, _)) = self.inputs.get(&field.key) {
            let input = input.clone();
            input.update(cx, |input, cx| input.respec(spec, window, cx));
            return input;
        }
        let input = cx.new(|cx| Input::new(spec, window, cx));
        let key = field.key.clone();
        let heard = cx.subscribe_in(&input, window, move |this, input, sent: &InputSent, window, cx| {
            let (text, entered) = match sent {
                InputSent::Text(text) => (text.clone(), false),
                InputSent::Entered(text) => (text.clone(), true),
            };
            match this.field(&key).map(|field| &field.control) {
                Some(Control::Number { .. }) => {
                    if let Ok(value) = text.parse() {
                        this.change(&key, Value::Number(value), cx);
                    }
                }
                Some(Control::Text { .. } | Control::Limited { .. } | Control::Time { .. }) => this.change(&key, Value::Text(text), cx),
                Some(Control::Credential { kept: Some(_), .. }) if !text.is_empty() => {
                    if this.field(&key).is_some_and(|field| field.blocked.is_empty()) {
                        cx.emit(FormAction::Secret { key: key.clone(), replacement: Some(text) });
                    }
                    input.update(cx, |input, cx| input.set_text("", window, cx));
                }
                Some(Control::Secret { .. }) if entered && !text.is_empty() => {
                    this.change(&key, Value::Text(text), cx);
                    input.update(cx, |input, cx| input.set_text("", window, cx));
                }
                Some(Control::Items { items, most, .. } | Control::Strings { items, most, .. })
                    if entered && !items::full(items.len(), *most) => {
                    let text = text.trim().to_owned();
                    let mut items = items.clone();
                    if !text.is_empty() && !items.iter().any(|item| *item == text) {
                        items.push(text.into());
                        this.change(&key, Value::Many(items), cx);
                    }
                    input.update(cx, |input, cx| input.set_text("", window, cx));
                }
                _ => {}
            }
        });
        let key = field.key.clone();
        let seen = cx.observe(&input, move |this, input, cx| this.note(&key, input.read(cx).unsent(cx), cx));
        self.inputs.insert(field.key.clone(), (input.clone(), [heard, seen]));
        input
    }

    pub fn secrets_held(&self, cx: &gpui::App) -> Vec<(SharedString, SharedString)> {
        self.inputs.iter().filter_map(|(key, (input, _))| {
            let field = self.field(key).filter(|field| field.blocked.is_empty())?;
            matches!(field.control, Control::Credential { kept: Some(_), .. }).then(|| input.read(cx).held(cx))?.map(|text| (key.clone(), text))
        }).collect()
    }

    pub fn give_back(&mut self, key: &str, secret: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !matches!(self.field(key).map(|field| &field.control), Some(Control::Credential { .. })) { return false; }
        let Some((input, _)) = self.inputs.get(key) else { return false };
        if !input.read(cx).text(cx).is_empty() { return false; }
        input.update(cx, |input, cx| input.set_text(secret.to_owned(), window, cx));
        true
    }

    pub fn secret_typed(&self, key: &str, cx: &gpui::App) -> Option<SharedString> {
        let field = self.field(key).filter(|field| field.blocked.is_empty())?;
        if !matches!(field.control, Control::Secret { .. }) {
            return None;
        }
        self.inputs.get(key)?.0.read(cx).held(cx)
    }

    pub fn clear_secret(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !matches!(self.field(key).map(|field| &field.control), Some(Control::Secret { .. })) {
            return false;
        }
        let Some((input, _)) = self.inputs.get(key) else { return false };
        input.update(cx, |input, cx| input.set_text("", window, cx));
        true
    }

    pub fn is_searching(&self) -> bool {
        self.spec.search && !self.query.is_empty()
    }

    fn search(&mut self, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let word = Word::SearchPage.shared(theme.lang);
        let (input, _) = self.search.get_or_insert_with(|| {
            let look = crate::input::draw(|_, _| Icon::new("search").size(Size::S).paint(Tone::Dim).into_any_element());
            let input = cx.new(|cx| Input::new(InputSpec { name: word.clone(), placeholder: word, send: SendWhen::Every, before: Some(look), ..InputSpec::default() }, window, cx));
            let heard = cx.subscribe(&input, |this: &mut Self, _, sent, cx| {
                let (InputSent::Text(text) | InputSent::Entered(text)) = sent;
                this.query = text.clone();
                cx.notify();
            });
            (input, heard)
        });
        if self.search_lang.replace(theme.lang).is_some_and(|lang| lang != theme.lang) {
            let look = crate::input::draw(|_, _| Icon::new("search").size(Size::S).paint(Tone::Dim).into_any_element());
            let word = Word::SearchPage.shared(theme.lang);
            input.update(cx, |input, cx| input.respec(InputSpec { name: word.clone(), placeholder: word, send: SendWhen::Every, before: Some(look), ..InputSpec::default() }, window, cx));
        }
        let (input, this) = (input.clone(), cx.entity().downgrade());
        let clear = (!self.query.is_empty()).then(|| {
            Button::icon_only("clear-search", "x", Word::Clear.shared(theme.lang)).on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.query = SharedString::default();
                    if let Some((input, _)) = &this.search {
                        input.update(cx, |input, cx| {
                            input.set_text("", window, cx);
                            input.focus(window, cx);
                        });
                    }
                    cx.notify();
                });
            })
        });
        div().w_full().flex().items_center().gap(theme.space(Size::Xs)).child(div().flex_1().min_w_0().child(input)).children(clear).into_any_element()
    }

    fn control(&mut self, field: &Field, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let off = !field.blocked.is_empty();
        let (key, name) = (field.key.clone(), field.title.clone());
        let this = cx.entity().downgrade();
        let tell = move |value: Value, cx: &mut gpui::App| {
            let _ = this.update(cx, |this, cx| this.change(&key, value, cx));
        };
        match &field.control {
            Control::Toggle(value) => {
                let focus = self.toggles.entry(field.key.clone()).or_insert_with(|| cx.focus_handle()).clone();
                Toggle::new("control", name, *value).bare().hint(field.help.clone()).disabled(off).focus(focus).on_change(move |value, _, cx| tell(Value::Flag(value), cx)).into_any_element()
            }
            Control::Number { .. } | Control::Text { .. } | Control::Time { .. } => self.input(field, window, cx).into_any_element(),
            Control::Credential { kept: None, .. } => {
                let word = Word::Loading.shared(theme.lang);
                div().id("control").role(Role::Status).aria_label(word.clone())
                    .text_color(theme.colors.dim).child(word).into_any_element()
            }
            Control::Secret { kept, .. } | Control::Credential { kept: Some(kept), .. } => {
                let input = self.input(field, window, cx);
                let clear = (*kept && !off).then(|| Self::clear(field, theme, cx));
                div().w_full().flex().items_center().gap(theme.space(Size::Xs)).children(clear).child(div().flex_1().min_w_0().child(input)).into_any_element()
            }
            Control::Limited { placeholder, lines, .. } if *lines > 1 => self.long(field, placeholder, *lines, window, cx).into_any_element(),
            Control::Limited { .. } => self.input(field, window, cx).into_any_element(),
            Control::Records { .. } => self.records(field, theme, window, cx),
            Control::Group { collapsed } => self.group(field, *collapsed, cx),
            Control::Files { paths, multiple, folder } => Self::files(field, paths, *multiple, *folder, theme, cx),
            Control::Refresh { .. } => {
                let pending = self.load_data(field, cx);
                self.retry_button(field, theme, cx).disabled(off || pending).into_any_element()
            }
            Control::Embed { height, fallback, .. } => self.embed(field, *height, fallback, window, cx),
            Control::Note(tone) => Badge::new(crate::badge::BadgeKind::Dot).paint(*tone).into_any_element(),
            Control::Run { label, tone, confirm } => {
                let (this, key) = (cx.entity().downgrade(), field.key.clone());
                Button::new("run", label.clone()).tone(*tone).disabled(off)
                    .when_some(confirm.clone(), |button, words| button.confirm(words))
                    .on_press(move |_, cx| {
                        let _ = this.update(cx, |_, cx| cx.emit(FormAction::Run { key: key.clone() }));
                    }).into_any_element()
            }
            Control::Color { value } | Control::AutoColor { value } => self.color(field, value, theme, window, cx),
            Control::Date { value } => Self::date(field, value, theme, cx),
            Control::Path { value, folder } => Self::path(field, value, *folder, theme, cx),
            Control::Switches { options, on, least } => Self::switches(field, &Switches { options, on, least: *least }, theme, cx),
            Control::Long { placeholder, lines, .. } => self.long(field, placeholder, *lines, window, cx).into_any_element(),
            Control::Shortcut { value, .. } => self.shortcut(field, value, theme, window, cx),
            Control::Slider { value, limits, unit, bound } => {
                let slot = self.sliders.entry(field.key.clone()).or_insert_with(|| cx.new(|cx| cx.focus_handle()));
                let (moving, done, sliding) = (slot.downgrade(), slot.downgrade(), slot.downgrade());
                let (this, key) = (cx.weak_entity(), field.key.clone());
                let (owner, slide_key) = (this.clone(), key.clone());
                let slider = Slider::new(("control", slot.entity_id()), name, limits.min, limits.max, *value)
                    .step(limits.step)
                    .unit(unit.clone())
                    .reading(true)
                    .wheel(false)
                    .disabled(off)
                    .when_some(bound.clone(), Slider::bound)
                    .on_slide(move |event, _, cx| {
                        let current = sliding.upgrade().is_some();
                        if !current && matches!(event.phase, SlidePhase::Start | SlidePhase::Move) {
                            return;
                        }
                        let _ = owner.update(cx, |_, cx| {
                            cx.emit(FormSlide { key: slide_key.clone(), event });
                            if current && matches!(event.phase, SlidePhase::Cancel | SlidePhase::Unchanged) {
                                cx.emit(FormCanceled { key: slide_key.clone() });
                            }
                        });
                    })
                    .on_move(move |value, _, cx| {
                        if moving.upgrade().is_some() {
                            let _ = this.update(cx, |_, cx| cx.emit(FormMoved { key: key.clone(), value }));
                        }
                    })
                    .on_change(move |value, _, cx| {
                        if done.upgrade().is_some() {
                            tell(Value::Number(value), cx);
                        }
                    });
                let focus = slot.read(cx).clone();
                if focus.is_focused(window) {
                    let start = focus.clone();
                    window.defer(cx, move |window, cx| {
                        if start.is_focused(window) && start.is_rendered(window) {
                            window.focus_next(cx);
                        }
                    });
                    div().w_full().track_focus(&focus).child(slider).into_any_element()
                } else {
                    slider.into_any_element()
                }
            }
            Control::Choice { options, value, cards } => Choice::new("control", name, options.clone())
                .picked([value.clone()])
                .cards(*cards)
                .disabled(off)
                .on_pick(move |picks, _, cx| {
                    if let Some(pick) = picks.into_iter().next() {
                        tell(Value::Text(pick), cx);
                    }
                })
                .into_any_element(),
            Control::SearchMulti { options, values } => {
                let (owner, key) = (cx.entity().downgrade(), field.key.clone());
                let chosen = options.iter().filter(|opt| values.contains(&opt.id)).cloned().collect::<Vec<_>>();
                let available = options.iter().filter(|opt| !values.contains(&opt.id)).cloned().collect::<Vec<_>>();
                let before = values.clone();
                let used_up = options.len() == values.len() && !self.suggesting.contains(&field.key);
                let add = Select::new("add", name.clone(), available).search(true).disabled(off || used_up)
                    .on_pick(move |pick, _, cx| {
                        let mut next = before.clone();
                        next.push(pick);
                        tell(Value::Many(next), cx);
                    });
                let add = self.searching(add, &field.key, cx);
                let selected = (!chosen.is_empty()).then(|| {
                    Choice::new("selected", name, chosen).picked(values.clone()).multiple(true).disabled(off)
                        .on_pick(move |picks, _, cx| {
                            let _ = owner.update(cx, |this, cx| this.change(&key, Value::Many(picks), cx));
                        })
                });
                div().w_full().flex().flex_col().gap(theme.space(Size::S)).children(selected).child(add).into_any_element()
            }
            Control::Multi { options, values } => {
                Choice::new("control", name, options.clone()).picked(values.clone()).multiple(true).disabled(off).on_pick(move |picks, _, cx| tell(Value::Many(picks), cx)).into_any_element()
            }
            Control::Select { options, value, search } => {
                let select = Select::new("control", name, options.clone()).value(value.clone()).search(*search).disabled(off).on_pick(move |pick, _, cx| tell(Value::Text(pick), cx));
                self.searching(select, &field.key, cx).into_any_element()
            }
            Control::Items { items, most, .. } | Control::Strings { items, most, .. } => {
                let (min, sortable) = match field.control {
                    Control::Strings { min, sortable, .. } => (min, sortable),
                    _ => (0, true),
                };
                let add = self.input(field, window, cx);
                self.items(Items { key: field.key.clone(), name, items, most: *most, min, sortable, off, add: Some(add) }, theme, cx)
            }
            Control::Status { text, tone } => div()
                .id("control")
                .role(Role::Status)
                .aria_label(text.clone())
                .flex()
                .items_center()
                .gap(theme.space(Size::S))
                .child(Badge::new(crate::badge::BadgeKind::Dot).paint(*tone))
                .child(div().min_w_0().cut().child(text.clone()))
                .children((!field.go.is_empty()).then(|| {
                    let (this, key) = (cx.entity().downgrade(), field.key.clone());
                    Button::icon_only("go", "external-link", format!("{} · {}", field.go, field.title)).style(ButtonStyle::Ghost).size(Size::S).on_press(move |_, cx| {
                        let _ = this.update(cx, |_, cx| cx.emit(FormEvent::Press(key.clone())));
                    })
                }))
                .into_any_element(),
            Control::Button { label, tone, confirm } => {
                let (this, key) = (cx.entity().downgrade(), field.key.clone());
                let button = Button::new("control", label.clone()).tone(*tone).disabled(off).on_press(move |_, cx| {
                    let _ = this.update(cx, |_, cx| cx.emit(FormEvent::Press(key.clone())));
                });
                match confirm {
                    Some(words) => button.confirm(words.clone()),
                    None => button,
                }
                .into_any_element()
            }
            Control::Custom(draw) | Control::CustomEditor { draw, .. } => draw(window, cx),
        }
    }

    fn row(&mut self, field: &Field, first: bool, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme.colors;
        let off = !field.blocked.is_empty();
        let changed = field.changed() && !off;
        let control = self.control(field, theme, window, cx);
        let row = reveal::row(&field.key, self.reveal.as_ref());
        if matches!(field.control, Control::Group { .. }) {
            return row.id(field.key.clone()).w_full().py(theme.space(Size::S)).child(control).into_any_element();
        }
        let reset = self.reset_button(field, theme, window, cx);
        let title = reveal::title(&field.key, self.reveal.as_ref(), reset.is_some())
            .flex()
            .items_center()
            .gap(theme.space(Size::S))
            .min_h(theme.control_height(Size::Xs))
            .children(field.icon.clone().map(|icon| Icon::new(icon).size(Size::S).paint(Tone::Accent)))
            .child(div().min_w_0().child(field.title.clone()))
            .when(field.new, |made| made.child(Badge::text(Word::New.text(theme.lang)).paint(Tone::Accent)))
            .when(changed, |made| made.child(div().id("changed").role(Role::Image).aria_label(Word::Changed.shared(theme.lang)).child(Badge::new(crate::badge::BadgeKind::Dot).paint(Tone::Accent))))
            .children(reset);
        let note = |words: &SharedString, color| (!words.is_empty()).then(|| div().sized(theme, Size::S).text_color(color).child(words.clone()));
        let label = div()
            .flex_1()
            .min_w(unit(if matches!(field.control, Control::Choice { .. }) { 220.0 } else { 120.0 }))
            .flex()
            .flex_col()
            .child(title.when(off, |made| made.opacity(FADED + 0.25)))
            .children(note(&field.help, colors.dim))
            .children(note(&field.blocked, colors.warn))
            .children(note(&self.trouble(field, theme), colors.danger));
        let wide = match &field.control {
            Control::Slider { .. } => Some(200.0),
            Control::Secret { .. } | Control::Credential { .. } => Some(220.0),
            Control::Select { options, .. } => Some(spec::select_width(options)),
            Control::Text { .. } => Some(180.0),
            Control::Number { .. } | Control::Time { .. } => Some(132.0),
            Control::Custom(_) | Control::CustomEditor { .. } if field.beside => Some(200.0),
            _ => None,
        };
        let holder = div().max_w_full().map(|made| match wide {
            Some(width) => made.w(unit(width)),
            None => made.flex_none(),
        });
        row
            .id(SharedString::from(format!("field-{}", field.key)))
            .w_full()
            .when(matches!(field.control, Control::Button { .. } | Control::Status { .. }), |made| {
                made.role(Role::Group).aria_label(field.title.clone()).aria_description(field.help.clone())
            })
            .when(self.pointed.as_ref().is_some_and(|pointed| pointed.key == field.key), |made| {
                let this = cx.entity().downgrade();
                made.relative().rounded(theme.radius(Radius::Large)).bg(theme.wash(Tone::Accent)).chosen(true, theme).child(watch_bounds(move |row, cx| {
                    let _ = this.update(cx, |this, cx| this.reach(row, cx));
                }))
            })
            .px(theme.space(Size::L))
            .py(unit(9.0))
            .when(!first, |made| made.border_t_1().border_color(colors.line))
            .flex()
            .map(|made| if field.control.below() && !field.beside { made.flex_col().gap(theme.space(Size::S)).child(label.w_full()).child(div().w_full().child(control)) } else { made.flex_wrap().items_center().gap(theme.space(Size::M)).child(label).child(holder.child(control)) })
            .into_any_element()
    }
}

fn slider_target(field: &Field) -> Option<(crate::input::Limits, Option<gpui::EntityId>)> {
    let Control::Slider { limits, bound, .. } = &field.control else { return None };
    Some((*limits, bound.as_ref().map(Entity::entity_id)))
}

fn typed(control: &Control) -> Option<SharedString> {
    match control {
        Control::Number { value, .. } => Some(number_text(*value).into()),
        Control::Text { value, .. } | Control::Long { value, .. } | Control::Limited { value, .. } | Control::Time { value } => Some(value.clone()),
        _ => None,
    }
}

impl Render for Form {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.check_listening(window, cx);
        let theme = Theme::of(cx);
        if std::mem::take(&mut self.is_stale) && !self.query.is_empty() {
            self.query = SharedString::default();
            if let Some((input, _)) = &self.search {
                input.update(cx, |input, cx| input.set_text("", window, cx));
            }
        }
        let search = self.spec.search.then(|| self.search(&theme, window, cx));
        let query = if self.spec.search { self.query.clone() } else { SharedString::default() };
        for field in self.spec.sections.iter_mut().flat_map(|section| &mut section.fields) {
            field.control.follow(cx);
        }
        let shown = found(&self.spec.sections, &query, self.sounds);
        let nothing = shown.is_empty() && !query.is_empty();
        let mut sections = Vec::with_capacity(shown.len());
        for (at, fields) in shown {
            let Section { title, hint, .. } = &self.spec.sections[at];
            let (title, hint) = (title.clone(), hint.clone());
            let given = self.visible_rows(at, fields, !query.is_empty());
            let rows: Vec<_> = given.iter().enumerate().map(|(place, field)| self.row(field, place == 0, &theme, window, cx)).collect();
            sections.push(
                div()
                    .id(("section", at))
                    .role(Role::Group)
                    .aria_label(title.clone())
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(theme.space(Size::S))
                    .when(!title.is_empty(), |made| made.child(div().px(theme.space(Size::Xs)).sized(&theme, Size::S).font_weight(FontWeight::SEMIBOLD).text_color(theme.colors.text).child(title)))
                    .when(!hint.is_empty(), |made| made.child(div().px(theme.space(Size::Xs)).sized(&theme, Size::S).text_color(theme.colors.dim).child(hint)))
                    .when(!rows.is_empty(), |made| made.child(div().w_full().flex().flex_col().rounded(theme.radius(Radius::Large)).bg(theme.colors.card).children(rows))),
            );
        }
        div()
            .id(("form", cx.entity_id()))
            .role(Role::Form)
            .capture_key_up(catch::release)
            .aria_label(self.spec.name.clone())
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(theme.space(Size::Xl))
            .children(self.reveal.as_ref().map(reveal::Rows::watch_wheel))
            .children(search)
            .children(sections)
            .when(nothing, |made| made.child(Empty::new("none", EmptyKind::NoMatch, "")))
    }
}

#[cfg(test)]
mod tests;
