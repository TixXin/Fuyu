pub(super) mod history;

use app_shell_core::open::apps::{self, APPS_MAX, AppName, AppRule, Listed};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::json;

use super::{Conflict, Input, Invalid, IslandError, IslandSettings, Value, fields};

fn entries<'a>(raw: &'a Value, name: &str) -> Result<&'a [Value], IslandError> {
    match fields::at(raw, &["scenes", name])? {
        None => Ok(&[]),
        Some(Value::Array(list)) => Ok(list),
        _ => Err(Invalid),
    }
}

fn decoded<T: Listed + DeserializeOwned>(items: &[Value]) -> Result<Vec<T>, IslandError> {
    let mut decoded = Vec::new();
    for item in items {
        if !item.is_object() {
            return Err(Invalid);
        }
        decoded.push(T::deserialize(item).map_err(|_| Invalid)?);
    }
    let names = apps::cleaned(decoded);
    if names.len() != items.len() {
        return Err(Invalid);
    }
    Ok(names)
}

fn names(items: &[Value]) -> Result<Vec<AppName>, IslandError> {
    decoded(items)
}

fn rules(items: &[Value]) -> Result<Vec<AppRule>, IslandError> {
    if items.iter().any(|item| item.get("action").is_some_and(|value| !value.is_string())) {
        return Err(Invalid);
    }
    decoded(items)
}

pub(super) fn validate_rules(raw: &Value, shown: &[AppRule]) -> Result<(), IslandError> {
    if rules(raw.as_array().ok_or(Invalid)?)? == shown { Ok(()) } else { Err(Invalid) }
}

fn locate(items: &[Value], process: &str) -> Result<usize, IslandError> {
    names(items)?.iter().position(|app| app.process == process).ok_or(Conflict)
}

pub(super) struct Rule {
    process: String,
    original: Value,
    field: &'static str,
    before: Option<Value>,
    after: Option<Value>,
    action: Option<Value>,
}

impl Rule {
    pub(super) fn new(
        raw: &Value,
        shown: &IslandSettings,
        proposed: &IslandSettings,
        path: &str,
    ) -> Result<Self, IslandError> {
        let (process, field) = if let Some(id) = path.strip_prefix("scenes.apps.action.") {
            (id, "action")
        } else {
            (path.strip_prefix("scenes.apps.filled.").ok_or(Invalid)?, "only_when_filled")
        };
        let items = entries(raw, "apps")?;
        let item = &items[locate(items, process)?];
        let old = apps::find(&shown.scenes.apps, process).ok_or(Invalid)?;
        let new = apps::find(&proposed.scenes.apps, process).ok_or(Invalid)?;
        let decoded = AppRule::deserialize(item).map_err(|_| Invalid)?;
        if apps::cleaned(vec![decoded]).first() != Some(old)
            || item.get("action").is_some_and(|value| !value.is_string())
            || field == "only_when_filled" && !old.action.tucks()
        {
            return Err(Invalid);
        }
        let before = item.get(field).cloned();
        let after = if new == old { before.clone() } else { Some(json!(new)[field].clone()) };
        Ok(Self {
            process: process.into(),
            original: item["process"].clone(),
            field,
            before,
            after,
            action: item.get("action").cloned(),
        })
    }

    fn index(&self, raw: &Value) -> Result<usize, IslandError> {
        let list = entries(raw, "apps")?;
        let index = locate(list, &self.process)?;
        let item = &list[index];
        if item["process"] != self.original
            || self.field == "only_when_filled" && item.get("action") != self.action.as_ref()
        {
            return Err(Conflict);
        }
        Ok(index)
    }

    pub(super) fn apply(&self, raw: &mut Value) -> Result<(), IslandError> {
        let index = self.index(raw)?;
        let item = &mut raw["scenes"]["apps"][index];
        if item.get(self.field) != self.before.as_ref() {
            return Err(Conflict);
        }
        if let Some(after) = &self.after {
            item[self.field] = after.clone();
        }
        Ok(())
    }

    pub(super) fn current(&self, raw: &Value) -> bool {
        self.index(raw).is_ok_and(|index| raw["scenes"]["apps"][index].get(self.field) == self.after.as_ref())
    }
}

enum Row {
    Kept(String),
    Whole(Value),
}

impl Row {
    fn matches(&self, item: &Value) -> bool {
        match self {
            Self::Kept(process) => item["process"].as_str() == Some(process.as_str()),
            Self::Whole(original) => item == original,
        }
    }
}

type Order = Option<Vec<Row>>;

pub(super) struct List {
    name: &'static str,
    before: Order,
    after: Order,
}

fn stored<'a>(raw: &'a Value, name: &str) -> Result<Option<&'a [Value]>, IslandError> {
    let Some(list) = fields::at(raw, &["scenes", name])? else { return Ok(None) };
    let rows = list.as_array().ok_or(Invalid)?;
    if rows.len() > APPS_MAX || rows.iter().any(|item| {
        item["process"].as_str().is_none_or(|process| apps::cannot_add::<AppName>(&[], process).is_some())
    }) {
        return Err(Invalid);
    }
    Ok(Some(rows))
}

fn checked<'a>(
    raw: &'a Value,
    name: &str,
    shown: Option<&IslandSettings>,
) -> Result<Option<&'a [Value]>, IslandError> {
    let stored = stored(raw, name)?;
    let rows = stored.unwrap_or_default();
    let valid = match name {
        "apps" => {
            let current = rules(rows)?;
            shown.is_none_or(|settings| current == settings.scenes.apps)
        }
        "never_fullscreen" => {
            let current = names(rows)?;
            shown.is_none_or(|settings| current == settings.scenes.never_fullscreen)
        }
        _ => false,
    };
    if valid { Ok(stored) } else { Err(Invalid) }
}

fn matches_order(expected: &Order, rows: Option<&[Value]>) -> Result<(), IslandError> {
    if rows.is_some() != expected.is_some() {
        return Err(Conflict);
    }
    let rows = rows.unwrap_or_default();
    let order = expected.as_deref().unwrap_or_default();
    if order.len() != rows.len() || order.iter().zip(rows).any(|(row, now)| !row.matches(now)) {
        return Err(Conflict);
    }
    Ok(())
}

impl List {
    pub(super) fn new(
        raw: &Value,
        shown: &IslandSettings,
        proposed: &IslandSettings,
        path: &str,
        value: &Input,
    ) -> Result<Self, IslandError> {
        let Input::Many(items) = value else { return Err(Invalid) };
        Self::proposed(raw, shown, proposed, path, items.len())
    }

    fn proposed(
        raw: &Value,
        shown: &IslandSettings,
        proposed: &IslandSettings,
        path: &str,
        expected: usize,
    ) -> Result<Self, IslandError> {
        let (name, proposed) = match path {
            "scenes.apps" => ("apps", json!(proposed.scenes.apps)),
            "scenes.never_fullscreen" => ("never_fullscreen", json!(proposed.scenes.never_fullscreen)),
            _ => return Err(Invalid),
        };
        let after = proposed.as_array().ok_or(Invalid)?;
        if expected > APPS_MAX || after.len() != expected {
            return Err(Invalid);
        }
        let before = checked(raw, name, Some(shown))?;
        let target = (before.is_some() || !after.is_empty()).then_some(after.as_slice());
        Self::between(name, before, target)
    }

    fn between(
        name: &'static str,
        from: Option<&[Value]>,
        to: Option<&[Value]>,
    ) -> Result<Self, IslandError> {
        let original = from.unwrap_or_default();
        let current = names(original)?;
        let wanted = names(to.unwrap_or_default())?;
        let mut retained = vec![false; original.len()];
        let mut after = Vec::with_capacity(wanted.len());
        for (entry, new) in wanted.iter().zip(to.unwrap_or_default()) {
            let existing = apps::find(&current, entry.process())
                .and_then(|found| current.iter().position(|app| app == found));
            if let Some(index) = existing {
                retained[index] = true;
                after.push(Row::Kept(original[index]["process"].as_str().ok_or(Invalid)?.to_owned()));
            } else {
                after.push(Row::Whole(new.clone()));
            }
        }
        let mut before = Vec::with_capacity(original.len());
        for (item, keep) in original.iter().zip(retained) {
            before.push(if keep {
                Row::Kept(item["process"].as_str().ok_or(Invalid)?.to_owned())
            } else {
                Row::Whole(item.clone())
            });
        }
        Ok(Self { name, before: from.map(|_| before), after: to.map(|_| after) })
    }

    fn can_remove(&self, item: &Value) -> bool {
        item.as_object().is_some_and(|obj| obj.keys().all(|key| match key.as_str() {
            "process" | "name" => true,
            "action" | "only_when_filled" => self.name == "apps",
            _ => false,
        }))
    }

    pub(super) fn apply(&self, raw: &mut Value) -> Result<(), IslandError> {
        let rows = checked(raw, self.name, None)?;
        matches_order(&self.before, rows)?;
        let now = rows.unwrap_or_default();
        for row in self.before.iter().flatten() {
            if let Row::Whole(item) = row && !self.can_remove(item) {
                return Err(Conflict);
            }
        }
        let mut next = Vec::new();
        for row in self.after.iter().flatten() {
            let value = match row {
                Row::Kept(_) => now.iter().find(|item| row.matches(item)).ok_or(Conflict)?,
                Row::Whole(item) => item,
            };
            next.push(value.clone());
        }
        if self.after.is_none() && self.before.is_some() {
            fields::put(raw, &["scenes", self.name], None)?;
        } else if next != now {
            fields::put(raw, &["scenes", self.name], Some(&Value::Array(next)))?;
        }
        Ok(())
    }

    pub(super) fn current(&self, raw: &Value) -> bool {
        checked(raw, self.name, None).and_then(|rows| matches_order(&self.after, rows)).is_ok()
    }
}
