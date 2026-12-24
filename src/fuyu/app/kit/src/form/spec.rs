use gpui::{App, Entity, SharedString};

use crate::{control::{Draw, Opt}, input::Limits, live::Live, theme::Tone};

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
    Items { items: Vec<SharedString>, most: usize, placeholder: SharedString },
    Status { text: SharedString, tone: Tone },
    Button { label: SharedString, tone: Tone, confirm: Option<SharedString> },
    Custom(Draw),
}

impl Control {
    pub fn value(&self) -> Option<Value> {
        Some(match self {
            Self::Toggle(value) => Value::Flag(*value),
            Self::Number { value, .. } | Self::Slider { value, .. } => Value::Number(*value),
            Self::Choice { value, .. } | Self::Select { value, .. } | Self::Text { value, .. } | Self::Long { value, .. } | Self::Shortcut { value, .. } => Value::Text(value.clone()),
            Self::Multi { values, .. } => Value::Many(values.clone()),
            Self::Items { items, .. } => Value::Many(items.clone()),
            Self::Status { .. } | Self::Button { .. } | Self::Custom(_) => return None,
        })
    }

    pub(crate) fn set(&mut self, new: &Value) {
        match (self, new) {
            (Self::Toggle(value), Value::Flag(new)) => *value = *new,
            (Self::Number { value, .. } | Self::Slider { value, .. }, Value::Number(new)) => *value = *new,
            (Self::Choice { value, .. } | Self::Select { value, .. } | Self::Text { value, .. } | Self::Long { value, .. }, Value::Text(new)) => *value = new.clone(),
            (Self::Shortcut { value, trouble }, Value::Text(new)) => {
                *value = new.clone();
                *trouble = SharedString::default();
            }
            (Self::Multi { values, .. }, Value::Many(new)) => *values = new.clone(),
            (Self::Items { items, .. }, Value::Many(new)) => *items = new.clone(),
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

    pub(crate) fn below(&self) -> bool {
        matches!(self, Self::Choice { .. } | Self::Multi { .. } | Self::Items { .. } | Self::Long { .. } | Self::Custom(_))
    }

    fn options(&self) -> &[Opt] {
        match self {
            Self::Choice { options, .. } | Self::Multi { options, .. } | Self::Select { options, .. } => options,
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
    pub new: bool,
}

impl Field {
    pub fn new(key: impl Into<SharedString>, title: impl Into<SharedString>, control: Control) -> Self {
        Self { key: key.into(), title: title.into(), help: SharedString::default(), control, default: None, blocked: SharedString::default(), new: false }
    }

    pub fn help(mut self, help: impl Into<SharedString>) -> Self {
        self.help = help.into();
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

    pub fn newly(mut self) -> Self {
        self.new = true;
        self
    }

    pub(crate) fn changed(&self) -> bool {
        self.default.is_some() && self.default != self.control.value()
    }

    fn has(&self, word: &str) -> bool {
        let there = |text: &SharedString| text.to_lowercase().contains(word);
        there(&self.title) || there(&self.help) || self.control.options().iter().any(|opt| there(&opt.label))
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

pub(crate) fn found(sections: &[Section], query: &str) -> Vec<(usize, Vec<usize>)> {
    let words: Vec<_> = query.to_lowercase().split_whitespace().map(str::to_owned).collect();
    sections
        .iter()
        .enumerate()
        .map(|(at, section)| {
            let title = section.title.to_lowercase();
            let fields = section.fields.iter().enumerate().filter(|(_, field)| words.iter().all(|word| title.contains(word) || field.has(word))).map(|(at, _)| at).collect::<Vec<_>>();
            (at, fields)
        })
        .filter(|(at, fields)| !fields.is_empty() || (words.is_empty() && !sections[*at].title.is_empty()))
        .collect()
}
