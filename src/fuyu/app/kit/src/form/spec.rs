use gpui::{App, Entity, Hsla, SharedString};

use crate::{control::{Draw, Opt, Press}, icon::IconSource, input::Limits, live::Live, theme::Tone, words::{Lang, Word}};

use super::order::ordered;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Flag(bool),
    Number(f64),
    Text(SharedString),
    Many(Vec<SharedString>),
}

#[derive(Clone)]
pub enum Control {
    Toggle(bool),
    Number { value: f64, limits: Limits },
    Slider { value: f64, limits: Limits, unit: SharedString, bound: Option<Entity<Live>> },
    Choice { options: Vec<Opt>, value: SharedString, cards: bool },
    Multi { options: Vec<Opt>, values: Vec<SharedString> },
    Select { options: Vec<Opt>, value: SharedString, search: bool },
    Text { value: SharedString, placeholder: SharedString },
    Long { value: SharedString, placeholder: SharedString, lines: usize },
    Shortcut { value: SharedString, trouble: SharedString },
    Secret { kept: bool, placeholder: SharedString },
    Time { value: SharedString },
    Date { value: SharedString },
    Color { value: SharedString },
    Path { value: SharedString, folder: bool },
    Switches { options: Vec<Opt>, on: Vec<SharedString>, least: usize },
    Items { items: Vec<SharedString>, most: usize, placeholder: SharedString },
    Status { text: SharedString, tone: Tone },
    Button { label: SharedString, tone: Tone, confirm: Option<SharedString> },
    SearchMulti { options: Vec<Opt>, values: Vec<SharedString> },
    Strings { items: Vec<SharedString>, most: usize, min: usize, sortable: bool, placeholder: SharedString },
    Group { collapsed: bool },
    Records { rows: Vec<super::Record>, min: usize, max: usize, sortable: bool, changed: bool },
    Credential { kept: Option<bool>, placeholder: SharedString, revision: u64 },
    Files { paths: Vec<SharedString>, multiple: bool, folder: bool },
    Refresh { revision: u64 },
    Embed { revision: u64, height: Option<u32>, fallback: SharedString },
    Run { label: SharedString, tone: Tone, confirm: Option<SharedString> },
    Note(Tone),
    AutoColor { value: SharedString },
    Limited { value: SharedString, placeholder: SharedString, max: usize, lines: usize },
    Custom(Draw),
    CustomEditor { draw: Draw, reset: Press, explain: SharedString },
}

const BESIDE_OPTIONS: usize = 4;
const BESIDE_LETTERS: usize = 32;
const USUAL_LETTERS: usize = 18;
const MOST_LETTERS: usize = 28;

fn letters(option: &Opt) -> usize {
    option.label.chars().map(|letter| if letter.is_ascii() { 1 } else { 2 }).sum()
}

pub(super) fn select_width(options: &[Opt]) -> f32 {
    let longest = options.iter().map(letters).max().unwrap_or_default().min(MOST_LETTERS);
    180.0 + longest.saturating_sub(USUAL_LETTERS) as f32 * 7.0
}

fn fits_beside(options: &[Opt]) -> bool {
    let letters: usize = options.iter().map(letters).sum();
    options.len() <= BESIDE_OPTIONS && letters <= BESIDE_LETTERS
}

impl Control {
    pub fn weekdays(values: Vec<SharedString>, lang: Lang) -> Self {
        let options = (0..7_usize).map(|at| Opt::new((at + 1).to_string(), lang.weekday(at))).collect();
        Self::Multi { options, values }
    }

    pub fn value(&self) -> Option<Value> {
        Some(match self {
            Self::Toggle(value) => Value::Flag(*value),
            Self::Number { value, .. } | Self::Slider { value, .. } => Value::Number(*value),
            Self::Choice { value, .. } | Self::Select { value, .. } | Self::Text { value, .. } | Self::Long { value, .. } | Self::Shortcut { value, .. } | Self::Time { value } | Self::Date { value } | Self::Color { value } | Self::Path { value, .. } => Value::Text(value.clone()),
            Self::Multi { values, .. } | Self::SearchMulti { values, .. } => Value::Many(values.clone()),
            Self::Items { items, .. } | Self::Strings { items, .. } => Value::Many(items.clone()),
            Self::Switches { on, .. } => Value::Many(on.clone()),
            Self::Files { paths, multiple: true, .. } => Value::Many(paths.clone()),
            Self::Files { paths, .. } => Value::Text(paths.first().cloned().unwrap_or_default()),
            Self::AutoColor { value } | Self::Limited { value, .. } => Value::Text(value.clone()),
            Self::Group { .. } | Self::Records { .. } | Self::Credential { .. } | Self::Refresh { .. }
            | Self::Embed { .. } | Self::Run { .. } | Self::Note(_)
            | Self::Secret { .. } | Self::Status { .. } | Self::Button { .. } | Self::Custom(_) | Self::CustomEditor { .. } => return None,
        })
    }

    pub(crate) fn set(&mut self, new: &Value) {
        match (self, new) {
            (Self::Toggle(value), Value::Flag(new)) => *value = *new,
            (Self::Number { value, .. } | Self::Slider { value, .. }, Value::Number(new)) => *value = *new,
            (Self::Choice { value, .. } | Self::Select { value, .. } | Self::Text { value, .. } | Self::Long { value, .. } | Self::Time { value } | Self::Date { value } | Self::Color { value } | Self::Path { value, .. }, Value::Text(new)) => *value = new.clone(),
            (Self::Shortcut { value, trouble }, Value::Text(new)) => {
                *value = new.clone();
                *trouble = SharedString::default();
            }
            (Self::AutoColor { value } | Self::Limited { value, .. }, Value::Text(new)) => *value = new.clone(),
            (Self::Files { paths, .. }, Value::Many(new)) => *paths = new.clone(),
            (Self::Files { paths, .. }, Value::Text(new)) => {
                *paths = (!new.is_empty()).then(|| new.clone()).into_iter().collect();
            }
            (Self::Secret { kept, .. }, Value::Text(new)) => *kept = !new.is_empty(),
            (Self::Switches { options, on, .. }, Value::Many(new)) => {
                *on = new.clone();
                ordered(options, on);
            }
            (Self::Multi { values, .. } | Self::SearchMulti { values, .. }, Value::Many(new)) => *values = new.clone(),
            (Self::Items { items, .. } | Self::Strings { items, .. }, Value::Many(new)) => *items = new.clone(),
            _ => {}
        }
    }

    pub(crate) fn follows(&self) -> bool {
        matches!(self, Self::Slider { bound: Some(_), .. })
    }

    pub(crate) fn follow(&mut self, cx: &App) {
        if let Self::Slider { value, bound: Some(live), .. } = self
            && let Some(now) = live.read(cx).value
        {
            *value = now;
        }
    }

    fn says(&self, value: &Value, lang: Lang) -> Option<String> {
        match (self, value) {
            (Self::Toggle(_), Value::Flag(on)) => Some(if *on { Word::ValueOn } else { Word::ValueOff }.text(lang).to_owned()),
            (Self::Slider { unit, .. }, Value::Number(number)) => Some(format!("{}{unit}", (number * 100.0).round() / 100.0)),
            (Self::Number { .. }, Value::Number(number)) => Some(number.to_string()),
            (Self::Choice { options, .. } | Self::Select { options, .. }, Value::Text(id)) => options.iter().find(|option| option.id == *id).map(|option| option.label.to_string()),
            _ => None,
        }
    }

    pub(crate) fn below(&self) -> bool {
        if let Self::Choice { options, cards: false, .. } = self {
            return !fits_beside(options);
        }
        matches!(self, Self::Choice { .. } | Self::Multi { .. } | Self::Items { .. } | Self::Strings { .. } | Self::SearchMulti { .. } | Self::Long { .. } | Self::Path { .. } | Self::Switches { .. } | Self::Custom(_) | Self::CustomEditor { .. } | Self::Records { .. } | Self::Files { .. } | Self::Embed { .. } | Self::Limited { lines: 2.., .. })
    }

    fn options(&self) -> &[Opt] {
        match self {
            Self::Choice { options, .. } | Self::Multi { options, .. } | Self::SearchMulti { options, .. } | Self::Select { options, .. } | Self::Switches { options, .. } => options,
            _ => &[],
        }
    }
}

#[derive(Clone)]
pub struct Field {
    pub key: SharedString,
    pub title: SharedString,
    pub help: SharedString,
    pub control: Control,
    pub default: Option<Value>,
    pub blocked: SharedString,
    pub wrong: SharedString,
    pub new: bool,
    pub beside: bool,
    pub go: SharedString,
    pub icon: Option<IconSource>,
    pub inherited: Option<Hsla>,
    pub max_length: usize,
}

impl Field {
    pub fn new(key: impl Into<SharedString>, title: impl Into<SharedString>, control: Control) -> Self {
        Self { key: key.into(), title: title.into(), help: SharedString::default(), control, default: None, blocked: SharedString::default(), wrong: SharedString::default(), new: false, beside: false, go: SharedString::default(), icon: None, inherited: None, max_length: 0 }
    }

    pub fn max_length(mut self, max: usize) -> Self {
        self.max_length = max;
        self
    }

    pub fn icon(mut self, icon: impl Into<IconSource>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn help(mut self, help: impl Into<SharedString>) -> Self {
        self.help = help.into();
        self
    }

    pub fn go(mut self, label: impl Into<SharedString>) -> Self {
        self.go = label.into();
        self
    }

    pub fn default(mut self, value: Value) -> Self {
        self.default = Some(value);
        self
    }

    pub fn blocked(mut self, reason: impl Into<SharedString>) -> Self {
        self.blocked = reason.into();
        self
    }

    pub fn wrong(mut self, why: impl Into<SharedString>) -> Self {
        self.wrong = why.into();
        self
    }

    pub fn newly(mut self) -> Self {
        self.new = true;
        self
    }

    pub fn turn(&self, lang: Lang) -> Option<String> {
        if let Control::CustomEditor { explain, .. } = &self.control {
            return (!explain.is_empty()).then(|| explain.to_string());
        }
        let (from, to) = (self.control.says(&self.control.value()?, lang)?, self.control.says(self.default.as_ref()?, lang)?);
        Some(Word::TurnsBack.text(lang).replace("{from}", &from).replace("{to}", &to))
    }

    pub fn changed(&self) -> bool {
        if let Control::Records { changed, .. } = &self.control { return *changed; }
        self.default.is_some() && self.default != self.control.value()
    }

    pub fn has(&self, word: &str) -> bool {
        let there = |text: &SharedString| text.to_lowercase().contains(word);
        there(&self.title) || there(&self.help) || self.cells().any(|cell| there(&cell.title)) || self.control.options().iter().any(|opt| there(&opt.label))
    }
}

#[derive(Clone, Default)]
pub struct Section {
    pub title: SharedString,
    pub hint: SharedString,
    pub fields: Vec<Field>,
}

#[derive(Clone, Default)]
pub struct FormSpec {
    pub name: SharedString,
    pub sections: Vec<Section>,
    pub search: bool,
}

pub type Sounds = fn(&str, &str) -> bool;

pub(crate) fn found(sections: &[Section], query: &str, sounds: Option<Sounds>) -> Vec<(usize, Vec<usize>)> {
    let words: Vec<_> = query.to_lowercase().split_whitespace().map(str::to_owned).collect();
    sections
        .iter()
        .enumerate()
        .map(|(at, section)| {
            let title = section.title.to_lowercase();
            let fields = section.fields.iter().enumerate().filter(|(_, field)| words.iter().all(|word| title.contains(word) || field.has(word) || sounds.is_some_and(|sounds| sounds(&section.title, word) || sounds(&field.title, word)))).map(|(at, _)| at).collect::<Vec<_>>();
            (at, fields)
        })
        .filter(|(at, fields)| !fields.is_empty() || (words.is_empty() && !sections[*at].title.is_empty()))
        .collect()
}
