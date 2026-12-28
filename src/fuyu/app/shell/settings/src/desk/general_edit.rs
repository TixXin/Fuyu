use app_kernel::Preferences;
use app_shell_core::settings::Language;
use serde::Deserialize;
use serde_json::{Value, json};

use super::LANGUAGE;
use crate::GeneralSave;

fn save<T: Copy + Eq>(
    kept: &Preferences,
    key: &str,
    original: T,
    proposed: T,
    read: fn(Option<&Value>) -> Option<T>,
    encode: fn(T) -> Value,
) -> GeneralSave<T> {
    let edit = kept.edit(|parts| {
        let Some(now) = read(parts.get(key)) else {
            return Ok(Some(GeneralSave::Unread));
        };
        if now != original || now == proposed {
            return Ok(Some(GeneralSave::Changed(now)));
        }
        parts.insert(key.to_owned(), encode(proposed));
        Ok(None)
    });
    let read_back = || kept.get::<Value>(key).ok().and_then(|raw| read(raw.as_ref()));
    match edit {
        Ok(Some(result)) => result,
        Ok(None) => match read_back() {
            Some(now) if now == proposed => GeneralSave::Saved,
            Some(now) => GeneralSave::Changed(now),
            None => GeneralSave::Unread,
        },
        Err(_) => GeneralSave::Failed(read_back()),
    }
}

pub(super) fn read_language(raw: Option<&Value>) -> Option<Language> {
    match raw {
        None => Some(Language::System),
        Some(value) if value.is_string() => Language::deserialize(value).ok(),
        Some(_) => None,
    }
}

pub(super) fn read_visibility(raw: Option<&Value>) -> Option<bool> {
    match raw {
        None => Some(true),
        Some(value) => value.as_bool().map(|off| !off),
    }
}

pub(super) fn language(kept: &Preferences, original: Language, proposed: Language) -> GeneralSave<Language> {
    save(kept, LANGUAGE, original, proposed, read_language, |lang| json!(lang))
}

pub(super) fn visibility(kept: &Preferences, original: bool, proposed: bool) -> GeneralSave<bool> {
    save(kept, "island_off", original, proposed, read_visibility, |shown| Value::Bool(!shown))
}

#[cfg(test)]
mod tests;
