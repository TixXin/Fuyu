use app_kit::{
    Lang, Opt, Tone,
    form::{Control, Field, Section, Value},
    input::Limits,
};
use fuyu_api::{Setting, SettingKind, Words, is_wanted};
use gpui::SharedString;
use serde_json::{Number, Value as Json};

use crate::{Entry, Word};

const SYSTEM: &str = if cfg!(windows) { "windows" } else { "macos" };
const MOST_ITEMS: usize = 100;
const LONG_LINES: usize = 4;
const WHOLE_BELOW: f64 = 9_007_199_254_740_992.0;

pub fn sections(entries: &[Entry], lang: Lang) -> Vec<(String, Section)> {
    entries
        .iter()
        .map(|entry| (entry.plugin.clone(), section(entry, lang)))
        .filter(|(_, section)| !section.fields.is_empty())
        .collect()
}

pub fn key(plugin: &str, setting: &str) -> SharedString {
    format!("{plugin} {setting}").into()
}

pub fn parts(key: &str) -> Option<(&str, &str)> {
    key.split_once(' ')
}

pub fn shown(setting: &Setting) -> bool {
    let is_here =
        setting.systems.is_empty() || setting.systems.iter().any(|system| system == SYSTEM);
    is_here && setting.extra.get("hidden") != Some(&Json::Bool(true))
}

pub fn same(one: &Json, other: &Json) -> bool {
    one == other
        || one
            .as_f64()
            .zip(other.as_f64())
            .is_some_and(|(a, b)| a == b)
}

fn now<'a>(entry: &'a Entry, setting: &'a Setting) -> &'a Json {
    entry.values.get(&setting.key).unwrap_or(&setting.default)
}

fn section(entry: &Entry, lang: Lang) -> Section {
    let wanted = |setting: &&Setting| {
        is_wanted(&entry.settings, &setting.key, &|setting| {
            now(entry, setting).clone()
        })
    };
    Section {
        title: said(&entry.title, lang),
        hint: SharedString::default(),
        fields: entry
            .settings
            .iter()
            .filter(|setting| shown(setting))
            .filter(wanted)
            .map(|setting| field(entry, setting, lang))
            .collect(),
    }
}

fn field(entry: &Entry, setting: &Setting, lang: Lang) -> Field {
    let now = now(entry, setting);
    let mut field = Field::new(
        key(&entry.plugin, &setting.key),
        said(&setting.title, lang),
        control(setting, now, lang),
    );
    if let Some(help) = &setting.help {
        field = field.help(said(help, lang));
    }
    let usual = (!setting.default.is_null()).then(|| control(setting, &setting.default, lang));
    if let Some(usual) = usual.and_then(|control| control.value()) {
        field = field.default(usual);
    }
    field
}

fn control(setting: &Setting, now: &Json, lang: Lang) -> Control {
    let number = now.as_f64().unwrap_or_default();
    let text = SharedString::from(id(now));
    let limits = Limits {
        min: setting.min.unwrap_or(f64::NEG_INFINITY),
        max: setting.max.unwrap_or(f64::INFINITY),
        step: setting
            .extra
            .get("step")
            .and_then(Json::as_f64)
            .unwrap_or(1.0),
    };
    match setting.kind {
        SettingKind::Toggle => Control::Toggle(now.as_bool().unwrap_or_default()),
        SettingKind::Slider if limits.min.is_finite() && limits.max.is_finite() => {
            Control::Slider {
                value: number,
                limits,
                unit: SharedString::default(),
                bound: None,
            }
        }
        SettingKind::Number | SettingKind::Slider => Control::Number {
            value: number,
            limits,
        },
        SettingKind::Choice => Control::Choice {
            options: options(setting, lang),
            value: text,
            cards: false,
        },
        SettingKind::Multi => Control::Multi {
            options: options(setting, lang),
            values: many(now),
        },
        SettingKind::Select => Control::Select {
            options: options(setting, lang),
            value: text,
            search: false,
        },
        SettingKind::Text => Control::Text {
            value: text,
            placeholder: SharedString::default(),
        },
        SettingKind::List => Control::Items {
            items: many(now),
            most: setting.max.map_or(MOST_ITEMS, |most| most as usize),
            placeholder: SharedString::default(),
        },
        SettingKind::Multiline => Control::Long {
            value: text,
            placeholder: SharedString::default(),
            lines: LONG_LINES,
        },
        SettingKind::Color => Control::Color { value: text },
        SettingKind::File | SettingKind::Folder => Control::Path {
            value: text,
            folder: setting.kind == SettingKind::Folder,
        },
        SettingKind::Hotkey => Control::Shortcut {
            value: text,
            trouble: SharedString::default(),
        },
        SettingKind::Time => Control::Time { value: text },
        SettingKind::Weekday => Control::weekdays(many(now), lang),
        SettingKind::Date => Control::Date { value: text },
        SettingKind::Password => Control::Status {
            text: Word::Later.shared(lang),
            tone: Tone::Dim,
        },
    }
}

pub fn change(
    entries: &mut [Entry],
    key: &str,
    value: &Value,
) -> Option<(String, String, Option<Json>)> {
    let (plugin, name) = parts(key)?;
    let entry = entries.iter_mut().find(|entry| entry.plugin == plugin)?;
    let setting = entry.settings.iter().find(|setting| setting.key == name)?;
    let value = stored(setting, value)?;
    let kept = (!same(&value, &setting.default)).then(|| value.clone());
    entry.values.insert(name.to_owned(), value);
    Some((plugin.to_owned(), name.to_owned(), kept))
}

pub fn stored(setting: &Setting, value: &Value) -> Option<Json> {
    Some(match value {
        Value::Flag(flag) => Json::Bool(*flag),
        Value::Number(number) => number_json(*number)?,
        Value::Text(text) => match setting.kind {
            SettingKind::Choice | SettingKind::Select => picked(setting, text)?,
            _ => Json::String(text.to_string()),
        },
        Value::Many(many) => Json::Array(match setting.kind {
            SettingKind::Multi => many
                .iter()
                .filter_map(|item| picked(setting, item))
                .collect(),
            SettingKind::Weekday => many
                .iter()
                .filter_map(|day| day.parse::<u8>().ok())
                .map(Json::from)
                .collect(),
            _ => many
                .iter()
                .map(|item| Json::String(item.to_string()))
                .collect(),
        }),
    })
}

fn number_json(number: f64) -> Option<Json> {
    if number.fract() == 0.0 && number.abs() < WHOLE_BELOW {
        Some(Json::Number(Number::from(number as i64)))
    } else {
        Number::from_f64(number).map(Json::Number)
    }
}

fn picked(setting: &Setting, chosen: &str) -> Option<Json> {
    setting
        .options
        .iter()
        .map(|option| option.get("value").unwrap_or(option))
        .find(|value| id(value) == chosen)
        .cloned()
}

fn options(setting: &Setting, lang: Lang) -> Vec<Opt> {
    let label = match lang {
        Lang::Zh => "zh",
        Lang::En => "en",
    };
    setting
        .options
        .iter()
        .map(|option| {
            let value = id(option.get("value").unwrap_or(option));
            let shown = option
                .get(label)
                .and_then(Json::as_str)
                .map_or_else(|| value.clone(), str::to_owned);
            Opt::new(value, shown)
        })
        .collect()
}

fn id(value: &Json) -> String {
    match value {
        Json::Null => String::new(),
        Json::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn many(value: &Json) -> Vec<SharedString> {
    value
        .as_array()
        .map(|items| items.iter().map(|item| id(item).into()).collect())
        .unwrap_or_default()
}

pub fn said(words: &Words, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => words.zh.clone(),
        Lang::En => words.en.clone(),
    }
    .into()
}
