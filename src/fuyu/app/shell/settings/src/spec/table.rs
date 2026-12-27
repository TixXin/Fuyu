use std::collections::{BTreeMap, BTreeSet};

use app_kit::form::RecordEdit;
use fuyu_api::{conditions_hold, is_wanted};

use super::{Json, Kind, Lang, Setting, SettingDetails, SharedString, converted, id, number_json, said, shown, text};

#[cfg(test)]
mod tests;

const MOST: f64 = 100.0;

pub(crate) fn is_table(s: &Setting) -> bool {
    s.kind == Kind::List && s.extra.contains_key("item_fields")
}

pub(super) fn most(s: &Setting) -> usize {
    s.max.unwrap_or(MOST) as usize
}

fn rows(value: &Json) -> &[Json] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn cell<'a>(row: &'a Json, col: &'a Setting) -> &'a Json {
    row.get(&col.key).unwrap_or(&col.default)
}

fn is_written(col: &Setting) -> bool {
    matches!(col.kind, Kind::Text | Kind::Multiline)
}

pub(crate) fn can_mend(s: &Setting, value: &Json) -> bool {
    let Ok(d) = s.details() else { return false };
    let mut seen = BTreeSet::new();
    is_table(s) && value.as_array().is_some_and(|rows| rows.iter().all(|row| {
        row.get(&d.id_key).and_then(Json::as_str).is_some_and(|id| !id.trim().is_empty() && seen.insert(id))
    }))
}

pub(super) fn name(d: &SettingDetails, row: &Json, at: usize, lang: Lang) -> SharedString {
    let unique = d.item_fields.iter().filter(|col| col.key == d.unique_by);
    let written = d.item_fields.iter().filter(|col| is_written(col) && shown(col));
    let label = unique.chain(written).filter(|col| col.key != d.id_key && *cell(row, col) != col.default)
        .map(|col| say(col, cell(row, col), lang)).find(|label| !label.trim().is_empty());
    match (label, lang) {
        (Some(label), _) => format!("{} · {label}", at + 1).into(),
        (None, Lang::Zh) => format!("第 {} 行", at + 1).into(),
        (None, Lang::En) => format!("Row {}", at + 1).into(),
    }
}

fn say(col: &Setting, value: &Json, lang: Lang) -> String {
    let label = |value: &Json| col.options.iter().find(|option| option.get("value").unwrap_or(option) == value)
        .and_then(|option| option.get(match lang { Lang::Zh => "zh", Lang::En => "en" }).and_then(Json::as_str))
        .map_or_else(|| id(value), str::to_owned);
    match value {
        Json::Bool(on) if col.kind == Kind::Toggle => text(lang, if *on { "开" } else { "关" }, if *on { "On" } else { "Off" }).to_string(),
        Json::Array(days) if col.kind == Kind::Weekday => days.iter()
            .filter_map(|day| usize::try_from(day.as_u64()?).ok()?.checked_sub(1).filter(|day| *day < 7))
            .map(|day| lang.weekday(day)).collect::<Vec<_>>().join(" "),
        Json::Array(items) => items.iter().map(label).collect::<Vec<_>>().join(" "),
        value => label(value),
    }
}

pub(crate) fn written_out(s: &Setting, value: &Json, lang: Lang) -> SharedString {
    let Ok(d) = s.details() else { return SharedString::default() };
    rows(value).iter().enumerate().map(|(at, row)| {
        let cells: Vec<_> = d.item_fields.iter().filter(|col| col.key != d.id_key && shown(col))
            .map(|col| (said(&col.title, lang), say(col, cell(row, col), lang)))
            .filter(|(_, value)| !value.is_empty())
            .map(|(title, value)| format!("{title} {value}")).collect();
        format!("{}. {}", at + 1, cells.join(" · "))
    }).collect::<Vec<_>>().join("\n").into()
}

fn why(col: &Setting, value: &Json, lang: Lang) -> Option<SharedString> {
    if col.accepts(value) { return None; }
    let d = col.details().unwrap_or_default();
    let written = value.as_str().unwrap_or_default();
    if matches!(value, Json::Null) || value.is_string() && written.trim().is_empty() {
        return Some(text(lang, "还没填", "Not filled in yet"));
    }
    if let Some(limit) = d.max_length.filter(|limit| written.chars().count() > *limit) {
        return Some(match lang { Lang::Zh => format!("最多 {limit} 个字"), Lang::En => format!("Up to {limit} characters") }.into());
    }
    Some(match (col.kind, d.validate.as_str()) {
        (Kind::Number | Kind::Slider, _) => match (col.min, col.max, lang) {
            (Some(min), Some(max), Lang::Zh) => format!("要在 {min} 到 {max} 之间").into(),
            (Some(min), Some(max), Lang::En) => format!("Between {min} and {max}").into(),
            (Some(min), None, Lang::Zh) => format!("不能小于 {min}").into(),
            (Some(min), None, Lang::En) => format!("At least {min}").into(),
            (None, Some(max), Lang::Zh) => format!("不能大于 {max}").into(),
            (None, Some(max), Lang::En) => format!("At most {max}").into(),
            (None, None, _) => text(lang, "要填数字", "Enter a number"),
        },
        (Kind::Choice | Kind::Select | Kind::Multi, _) => text(lang, "重新选一个", "Choose again"),
        (_, "url") => text(lang, "要写完整网址，像 https://example.com", "Enter a full address like https://example.com"),
        (_, "email") => text(lang, "要写完整邮箱，像 me@example.com", "Enter a full email like me@example.com"),
        _ => text(lang, "格式不对", "That does not fit"),
    })
}

#[derive(Default)]
pub(super) struct Troubles {
    pub all: SharedString,
    cells: BTreeMap<(usize, String), SharedString>,
}

impl Troubles {
    pub fn cell(&self, at: usize, col: &str) -> SharedString {
        self.cells.get(&(at, col.to_owned())).cloned().unwrap_or_default()
    }
}

pub(super) fn troubles(s: &Setting, d: &SettingDetails, value: &Json, lang: Lang) -> Troubles {
    let mut found = Troubles::default();
    let rows = rows(value);
    let mut first = BTreeMap::new();
    let mut hidden = None;
    for (at, row) in rows.iter().enumerate() {
        let now = |col: &Setting| cell(row, col).clone();
        for col in d.item_fields.iter().filter(|col| col.key != d.id_key) {
            let value = cell(row, col);
            let twin = if col.key == d.unique_by { first.insert(value.to_string(), at) } else { None };
            let words = why(col, value, lang).or_else(|| twin.map(|twin| {
                first.insert(value.to_string(), twin);
                match lang {
                    Lang::Zh => format!("和第 {} 行一样了，换一个", twin + 1),
                    Lang::En => format!("Same as row {}. Use another", twin + 1),
                }.into()
            }));
            let Some(words) = words else { continue };
            if !shown(col) || !is_wanted(&d.item_fields, &col.key, &now) {
                hidden.get_or_insert_with(|| format!("{} · {} · {words}", name(d, row, at, lang), said(&col.title, lang)));
            }
            found.cells.insert((at, col.key.clone()), words);
        }
    }
    let (count, most) = (rows.len(), most(s));
    found.all = if count < d.min_items {
        let left = d.min_items - count;
        match lang {
            Lang::Zh => format!("至少要 {} 行，还差 {left} 行，加够才会存", d.min_items),
            Lang::En => format!("At least {} needed. Add {left} more to save", d.min_items),
        }
    } else if count > most {
        match lang {
            Lang::Zh => format!("最多 {most} 行，删到够数才会存"),
            Lang::En => format!("At most {most}. Remove some to save"),
        }
    } else if let Some(hidden) = hidden {
        hidden
    } else {
        match (found.cells.len(), lang) {
            (0, _) => String::new(),
            (1, Lang::En) => "1 thing to fix before it saves".to_owned(),
            (many, Lang::Zh) => format!("有 {many} 处要改，改好就存"),
            (many, Lang::En) => format!("{many} things to fix before it saves"),
        }
    }.into();
    found
}

pub(super) fn room(s: &Setting, d: &SettingDetails, value: &Json, lang: Lang) -> SharedString {
    let (count, most) = (rows(value).len(), most(s));
    match lang {
        Lang::Zh if count == most => format!("加满了，最多 {most} 行").into(),
        Lang::En if count == most => format!("Full. {most} at most").into(),
        Lang::Zh if d.min_items > 0 && count == d.min_items => format!("至少留 {count} 行").into(),
        Lang::En if d.min_items > 0 && count == d.min_items => format!("Keep at least {count}").into(),
        _ => SharedString::default(),
    }
}

fn initial(col: &Setting) -> Json {
    if !col.default.is_null() { return col.default.clone(); }
    match col.kind {
        Kind::Toggle => Json::Bool(false),
        Kind::Number | Kind::Slider => number_json(col.min.unwrap_or(0.0)).unwrap_or_default(),
        Kind::Multi | Kind::Weekday => Json::Array(Vec::new()),
        Kind::Choice | Kind::Select => col.options.first().map(|v| v.get("value").unwrap_or(v).clone()).unwrap_or_default(),
        _ => Json::String(String::new()),
    }
}

pub(crate) fn edited(s: &Setting, current: &Json, edit: &RecordEdit) -> Option<Json> {
    let d = s.details().ok()?;
    if !is_table(s) || d.item_fields.is_empty() { return None; }
    let mut rows = if current.is_null() { Vec::new() } else { current.as_array()?.clone() };
    let at = |id: &SharedString| rows.iter().position(|row| row.get(&d.id_key).and_then(Json::as_str) == Some(id.as_ref()));
    match edit {
        RecordEdit::Reset => return Some(s.default.clone()),
        RecordEdit::Add => {
            if rows.len() >= most(s) { return None; }
            let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
            let id = (seed..).map(|n| format!("row-{n}")).find(|id| !rows.iter().any(|row| row.get(&d.id_key).and_then(Json::as_str) == Some(id.as_str())))?;
            let mut record = Json::Object(d.item_fields.iter().map(|col| (col.key.clone(), initial(col))).collect());
            record[&d.id_key] = id.into();
            rows.push(record);
        }
        RecordEdit::Remove(id) => { let index = at(id)?; rows.remove(index); }
        RecordEdit::Move(id, to) if d.sortable == Some(true) => {
            let (from, to) = (at(id)?, at(to)?);
            let row = rows.remove(from);
            rows.insert(to, row);
        }
        RecordEdit::Cell { id, column, value } if column.as_ref() != d.id_key => {
            let col = d.item_fields.iter().find(|col| col.key == column.as_ref())?;
            let index = at(id)?;
            let now = |f: &Setting| cell(&rows[index], f).clone();
            let tests = col.disabled_if().ok()?;
            if !shown(col) || !is_wanted(&d.item_fields, &col.key, &now)
                || (!tests.is_empty() && conditions_hold(&d.item_fields, &tests, &now)) { return None; }
            rows[index][&col.key] = converted(col, value)?;
        }
        _ => return None,
    }
    Some(Json::Array(rows))
}

pub(crate) fn declared(s: &Setting, mut value: Json) -> Json {
    let Ok(d) = s.details() else { return value };
    for row in value.as_array_mut().into_iter().flatten().filter_map(Json::as_object_mut) {
        row.retain(|key, _| d.item_fields.iter().any(|col| col.key == *key));
    }
    value
}
