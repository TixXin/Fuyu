use app_kit::{
    Lang, Opt,
    badge::Keys,
    form::{Control, Field, Value},
    input::Limits,
};
use app_shell_core::{pages::shortcut::in_effect, settings::IslandSettings};
use gpui::SharedString;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value as Json, json, to_value};

use crate::Facts;

pub type Say = (&'static str, &'static str);
pub type Choice = (&'static str, &'static str, &'static str);

pub const PREFIX: &str = "island/";
pub const MILLISECONDS: Say = (" 毫秒", " ms");
pub const PIXELS: Say = (" 像素", " px");
pub const PERCENT: Say = ("%", "%");

pub fn say(words: Say, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => words.0,
        Lang::En => words.1,
    }
    .into()
}

#[derive(Clone, Copy)]
pub enum Kind {
    Toggle,
    Slide {
        min: f64,
        max: f64,
        step: f64,
        unit: Say,
    },
    Pick(&'static [Choice]),
    Drop(&'static [Choice]),
    Many(&'static [Choice]),
    Held(&'static [&'static str]),
    Key(&'static str),
}

#[derive(Clone, Copy)]
pub struct Row {
    pub path: &'static str,
    pub title: Say,
    pub help: Say,
    kind: Kind,
    shown: fn(&IslandSettings) -> bool,
}

#[derive(Clone, Copy)]
pub struct Own {
    pub fields: fn(&IslandSettings, &Facts, Lang) -> Vec<Field>,
    pub store: fn(&mut IslandSettings, &Facts, &str, &Value) -> bool,
}

#[derive(Clone, Copy)]
pub enum Item {
    Row(Row),
    Own(Own),
}

pub struct Part {
    pub title: Say,
    pub items: &'static [Item],
}

pub const fn row(path: &'static str, title: Say, kind: Kind) -> Row {
    Row {
        path,
        title,
        help: ("", ""),
        kind,
        shown: |_| true,
    }
}

pub fn key(path: &str) -> SharedString {
    format!("{PREFIX}{path}").into()
}

fn pointer(path: &str) -> String {
    format!("/{}", path.replace('.', "/"))
}

fn text(value: &Json) -> SharedString {
    value.as_str().unwrap_or_default().to_owned().into()
}

fn options(choices: &[Choice], lang: Lang) -> Vec<Opt> {
    choices
        .iter()
        .map(|(id, zh, en)| Opt::new(*id, say((zh, en), lang)))
        .collect()
}

fn with_now(mut options: Vec<Opt>, now: &SharedString) -> Vec<Opt> {
    if !options.iter().any(|option| option.id == *now) {
        options.push(Opt::new(now.clone(), now.clone()));
    }
    options
}

fn held(ids: &[&'static str], now: &SharedString) -> Vec<Opt> {
    let drawn = |id: &str| Keys::system_wide(id).shown();
    let is_mac = cfg!(target_os = "macos");
    let label = |id: &str| -> SharedString {
        if is_mac {
            let names: Vec<_> = id.split('+').map(|key| match key {
                "Ctrl" => "Control",
                "Alt" => "Option",
                key => key,
            }).collect();
            format!("{} {}", drawn(id), names.join(" + ")).into()
        } else {
            id.replace('+', " + ").into()
        }
    };
    let options = ids.iter().map(|id| Opt::new(*id, label(id))).collect();
    let mut options = with_now(options, now);
    if let Some(last) = options.get_mut(ids.len()).filter(|_| is_mac) {
        last.label = drawn(now);
    }
    options
}

fn page_key(saved: &str, usual: &str) -> SharedString {
    in_effect(saved, usual).into()
}

impl Row {
    pub const fn help(self, zh: &'static str, en: &'static str) -> Self {
        Self {
            help: (zh, en),
            ..self
        }
    }

    pub const fn when(self, shown: fn(&IslandSettings) -> bool) -> Self {
        Self { shown, ..self }
    }

    pub const fn item(self) -> Item {
        Item::Row(self)
    }

    fn control(&self, now: &Json, lang: Lang) -> Control {
        match self.kind {
            Kind::Toggle => Control::Toggle(now.as_bool().unwrap_or_default()),
            Kind::Slide {
                min,
                max,
                step,
                unit,
            } => Control::Slider {
                value: now.as_f64().unwrap_or(min),
                limits: Limits { min, max, step },
                unit: say(unit, lang),
                bound: None,
            },
            Kind::Pick(choices) => Control::Choice {
                options: options(choices, lang),
                value: text(now),
                cards: false,
            },
            Kind::Drop(choices) => Control::Select {
                options: with_now(options(choices, lang), &text(now)),
                value: text(now),
                search: false,
            },
            Kind::Many(choices) => Control::Multi {
                options: options(choices, lang),
                values: now
                    .as_array()
                    .map(|all| all.iter().map(text).collect())
                    .unwrap_or_default(),
            },
            Kind::Held(ids) => Control::Select {
                options: held(ids, &text(now)),
                value: text(now),
                search: false,
            },
            Kind::Key(usual) => Control::Shortcut {
                value: page_key(&text(now), usual),
                trouble: SharedString::default(),
            },
        }
    }

    fn field(&self, now: &Json, usual: &Json, lang: Lang) -> Option<Field> {
        self.field_in(PREFIX, now, usual, lang)
    }

    pub fn field_in(&self, prefix: &str, now: &Json, usual: &Json, lang: Lang) -> Option<Field> {
        let place = pointer(self.path);
        let control = self.control(now.pointer(&place)?, lang);
        let field = Field::new(
            format!("{prefix}{}", self.path),
            say(self.title, lang),
            control,
        );
        let usual = self.control(usual.pointer(&place)?, lang).value()?;
        Some(field.help(say(self.help, lang)).default(usual))
    }

    fn stored(&self, value: &Value) -> Option<Json> {
        Some(match (self.kind, value) {
            (Kind::Toggle, Value::Flag(on)) => json!(on),
            (Kind::Slide { min, max, .. }, Value::Number(number)) if matches!(self.path, "peek.wider" | "peek.taller") => {
                if !number.is_finite() {
                    return None;
                }
                json!(number.round().clamp(min, max) as u16)
            }
            (Kind::Slide { .. }, Value::Number(number)) => json!(number),
            (Kind::Pick(_) | Kind::Drop(_) | Kind::Held(_) | Kind::Key(_), Value::Text(text)) => {
                json!(text.as_ref())
            }
            (Kind::Many(_), Value::Many(all)) => {
                json!(all.iter().map(SharedString::as_ref).collect::<Vec<_>>())
            }
            _ => return None,
        })
    }

    pub fn changed<T: Serialize + DeserializeOwned>(&self, now: &T, value: &Value) -> Option<T> {
        let mut all = to_value(now).ok()?;
        *all.pointer_mut(&pointer(self.path))? = self.stored(value)?;
        serde_json::from_value(all).ok()
    }

    pub fn store(&self, settings: &mut IslandSettings, value: &Value) -> bool {
        let Some(changed) = self.changed(&*settings, value) else {
            return false;
        };
        *settings = IslandSettings::cleaned(changed);
        true
    }
}

impl Part {
    pub fn fields(&self, settings: &IslandSettings, facts: &Facts, lang: Lang) -> Vec<Field> {
        let now = to_value(settings).unwrap_or_default();
        let usual = to_value(IslandSettings::default()).unwrap_or_default();
        let made = self.items.iter().map(|item| match item {
            Item::Row(row) if (row.shown)(settings) => {
                row.field(&now, &usual, lang).into_iter().collect()
            }
            Item::Row(_) => Vec::new(),
            Item::Own(own) => (own.fields)(settings, facts, lang),
        });
        made.flatten().collect()
    }

    pub fn store(
        &self,
        settings: &mut IslandSettings,
        facts: &Facts,
        path: &str,
        value: &Value,
    ) -> bool {
        self.items.iter().any(|item| match item {
            Item::Row(row) => row.path == path && row.store(settings, value),
            Item::Own(own) => (own.store)(settings, facts, path, value),
        })
    }
}
