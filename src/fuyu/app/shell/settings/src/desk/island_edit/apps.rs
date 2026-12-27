use app_shell_core::open::apps::{self, AppName, AppRule, Listed};
use serde::Deserialize;
use serde_json::json;

use super::{Conflict, Invalid, IslandError, IslandSettings, Value, fields};

fn entries<'a>(raw: &'a Value, name: &str) -> Result<&'a [Value], IslandError> {
    match fields::at(raw, &["scenes", name])? {
        None => Ok(&[]),
        Some(Value::Array(list)) => Ok(list),
        _ => Err(Invalid),
    }
}

fn names(items: &[Value]) -> Result<Vec<AppName>, IslandError> {
    let mut decoded = Vec::new();
    for item in items {
        if !item.is_object() {
            return Err(Invalid);
        }
        decoded.push(AppName::deserialize(item).map_err(|_| Invalid)?);
    }
    let names = apps::cleaned(decoded);
    if names.len() != items.len() {
        return Err(Invalid);
    }
    Ok(names)
}

pub(super) fn validate_rules(raw: &Value, shown: &[AppRule]) -> Result<(), IslandError> {
    let items = raw.as_array().ok_or(Invalid)?;
    names(items)?;
    let rules = Vec::<AppRule>::deserialize(raw).map_err(|_| Invalid)?;
    if apps::cleaned(rules) != shown
        || items.iter().any(|item| item.get("action").is_some_and(|value| !value.is_string()))
    {
        return Err(Invalid);
    }
    Ok(())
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

    pub(super) fn slots(&self) -> Vec<(Vec<String>, bool)> {
        let key = |field: &str| vec!["scenes".into(), "apps".into(), self.process.clone(), field.into()];
        let mut slots = vec![(vec!["scenes".into(), "apps".into()], false), (key(self.field), true)];
        if self.field == "only_when_filled" {
            slots.push((key("action"), false));
        }
        slots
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

pub(super) struct List {
    pub(super) name: &'static str,
    before: Option<Value>,
    after: Vec<Value>,
}

impl List {
    pub(super) fn new(
        raw: &Value,
        shown: &IslandSettings,
        proposed: &IslandSettings,
        path: &str,
    ) -> Result<Self, IslandError> {
        let (name, proposed) = if path == "scenes.apps" {
            if let Some(rules) = fields::at(raw, &["scenes", "apps"])? {
                validate_rules(rules, &shown.scenes.apps)?;
            }
            ("apps", json!(proposed.scenes.apps))
        } else {
            let kept = entries(raw, "never_fullscreen")?;
            if names(kept)? != shown.scenes.never_fullscreen {
                return Err(Invalid);
            }
            ("never_fullscreen", json!(proposed.scenes.never_fullscreen))
        };
        let Value::Array(after) = proposed else { return Err(Invalid) };
        names(&after)?;
        let before = fields::at(raw, &["scenes", name])?.cloned();
        Ok(Self { name, before, after })
    }

    fn can_remove(&self, item: &Value) -> bool {
        item.as_object().is_some_and(|obj| obj.keys().all(|key| match key.as_str() {
            "process" | "name" => true,
            "action" | "only_when_filled" => self.name == "apps",
            _ => false,
        }))
    }

    pub(super) fn apply(&self, raw: &mut Value) -> Result<(), IslandError> {
        let stored = fields::at(raw, &["scenes", self.name])?;
        if stored.is_some() != self.before.is_some() {
            return Err(Conflict);
        }
        let before = self.before.as_ref().and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        let now = entries(raw, self.name)?;
        let current = names(now)?;
        if before.iter().map(|item| &item["process"]).ne(now.iter().map(|item| &item["process"])) {
            return Err(Conflict);
        }
        let wanted = names(&self.after)?;
        let mut next = Vec::new();
        for (entry, new) in wanted.iter().zip(&self.after) {
            let retained = apps::find(&current, entry.process());
            let existing = retained.and_then(|found| current.iter().position(|app| app == found));
            next.push(existing.map_or(new, |index| &now[index]).clone());
        }
        for (index, item) in current.iter().enumerate() {
            if apps::find(&wanted, item.process()).is_none()
                && (before[index] != now[index] || !self.can_remove(&now[index]))
            {
                return Err(Conflict);
            }
        }
        if next != now {
            fields::put(raw, &["scenes", self.name], Some(&Value::Array(next)))?;
        }
        Ok(())
    }

    pub(super) fn current(&self, raw: &Value) -> bool {
        let Ok(current) = entries(raw, self.name).and_then(names) else { return false };
        let Ok(expected) = names(&self.after) else { return false };
        current.iter().map(Listed::process).eq(expected.iter().map(Listed::process))
    }
}
