use app_shell_core::arbiter::notices::{Mode, NOTICES, Notices};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{ISLAND, InvalidData, NoticeSaveError, SourceKey};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeValue<T> {
    Stored(T),
    Defaulted(T),
    Invalid,
    Unreadable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeSeconds {
    Stored(u8),
    Defaulted(u8),
    Invalid,
    Unreadable,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Legacy,
    Missing,
    Island,
    Notices,
}

#[derive(Clone)]
pub(super) struct Fields {
    data: Value,
    origin: Origin,
    bad: Vec<Vec<String>>,
}

pub(super) fn put(root: &mut Value, path: &[impl AsRef<str>], value: Value) {
    let mut slot = root;
    for key in path {
        slot = &mut slot[key.as_ref()];
    }
    *slot = value;
}

fn mode(value: &Value) -> bool {
    value.is_string() && Mode::deserialize(value).is_ok()
}

impl Fields {
    pub(super) fn legacy(original: &Notices) -> Self {
        Self { data: json!(original.clone().stored()), origin: Origin::Legacy, bad: Vec::new() }
    }

    pub(super) fn exact(&self) -> bool {
        self.origin != Origin::Legacy
    }

    pub(super) fn same_origin(&self, other: &Self) -> bool {
        !self.exact() || self.origin == other.origin
    }

    pub(super) fn owns_wishes(&self) -> bool {
        self.origin == Origin::Notices
    }

    fn reject(&mut self, path: &[&str]) {
        self.bad.push(path.iter().map(|key| (*key).to_owned()).collect());
    }

    fn field(&mut self, parent: &Value, path: &[&str], valid: impl FnOnce(&Value) -> bool) {
        let Some(value) = parent.get(*path.last().unwrap()) else { return };
        if valid(value) {
            put(&mut self.data, path, value.clone());
        } else {
            self.reject(path);
        }
    }

    fn routes(&mut self, raw: &Value) {
        let Some(routes) = raw.get("routes") else { return };
        let Some(routes) = routes.as_object() else { return self.reject(&["routes"]) };
        for (key, route) in routes {
            let path = ["routes", key.as_str()];
            if !route.is_object() {
                self.reject(&path);
                continue;
            }
            put(&mut self.data, &path, json!({}));
            for name in ["mode", "form"] {
                self.field(route, &["routes", key, name], |v| v.is_null() || mode(v));
            }
            for flag in ["glow", "tint", "flash"] {
                self.field(route, &["routes", key, flag], Value::is_boolean);
            }
        }
    }

    fn wishes(&mut self, raw: &Value) {
        if !raw.is_object() {
            return self.reject(&["wishes"]);
        }
        self.field(raw, &["wishes", "order"], |v| Vec::<String>::deserialize(v).is_ok());
        for list in ["sources_on", "sources_off"] {
            self.field(raw, &["wishes", list], |v| Vec::<SourceKey>::deserialize(v).is_ok());
        }
        let Some(switches) = raw.get("switches") else { return };
        let Some(switches) = switches.as_object() else {
            return self.reject(&["wishes", "switches"]);
        };
        for (plugin, switches) in switches {
            let path = ["wishes", "switches", plugin.as_str()];
            if !switches.is_object() {
                self.reject(&path);
                continue;
            }
            put(&mut self.data, &path, json!({}));
            for flag in ["interrupts", "lights", "busy", "holds"] {
                self.field(switches, &["wishes", "switches", plugin, flag], Value::is_boolean);
            }
        }
    }

    pub(super) fn read(parts: &Map<String, Value>) -> Self {
        let mut fields = Self { data: json!({}), origin: Origin::Missing, bad: Vec::new() };
        if let Some(raw) = parts.get(NOTICES) {
            if !raw.is_object() {
                fields.reject(&[]);
                return fields;
            }
            fields.field(raw, &["mode"], mode);
            fields.field(raw, &["form"], |v| v.is_null() || mode(v));
            fields.field(raw, &["panel_seconds"], |v| u8::deserialize(v).is_ok());
            for flag in ["paused", "quiet_button", "pulse", "waits", "missed", "merges", "brief", "tide", "edge"] {
                fields.field(raw, &[flag], Value::is_boolean);
            }
            fields.routes(raw);
            if let Some(saved) = raw.get("wishes") {
                fields.origin = Origin::Notices;
                fields.wishes(saved);
                return fields;
            }
        }
        if let Some(island) = parts.get(ISLAND) {
            if !island.is_object() {
                fields.reject(&["wishes"]);
            } else if let Some(saved) = island.get("wishes") {
                fields.origin = Origin::Island;
                fields.wishes(saved);
            }
        }
        fields
    }

    fn global<T: serde::de::DeserializeOwned>(&self, key: &str, default: T) -> NoticeValue<T> {
        match self.get(&[key]) {
            Ok(Some(value)) => T::deserialize(value).map_or(NoticeValue::Invalid, NoticeValue::Stored),
            Ok(None) => NoticeValue::Defaulted(default),
            Err(_) if self.bad.iter().any(Vec::is_empty) => NoticeValue::Unreadable,
            Err(_) => NoticeValue::Invalid,
        }
    }

    pub(super) fn paused(&self) -> NoticeValue<bool> {
        self.global("paused", Notices::default().paused)
    }

    pub(super) fn mode(&self) -> NoticeValue<Mode> {
        let form = self.get(&["form"]).ok().flatten().and_then(|form| Mode::deserialize(form).ok());
        match self.global("mode", Notices::default().mode) {
            NoticeValue::Stored(mode) => NoticeValue::Stored(mode.joined(form)),
            NoticeValue::Defaulted(mode) if mode.joined(form) != mode => NoticeValue::Stored(mode.joined(form)),
            value => value,
        }
    }

    pub(super) fn panel_seconds(&self) -> NoticeSeconds {
        match self.get(&["panel_seconds"]) {
            Ok(Some(value)) => match u8::deserialize(value) {
                Ok(seconds @ 3..=10) => NoticeSeconds::Stored(seconds),
                _ => NoticeSeconds::Invalid,
            },
            Ok(None) => NoticeSeconds::Defaulted(Notices::default().panel_seconds),
            Err(_) if self.bad.iter().any(Vec::is_empty) => NoticeSeconds::Unreadable,
            Err(_) => NoticeSeconds::Invalid,
        }
    }

    pub(super) fn display(&self) -> (Notices, Option<String>) {
        let values = Notices::deserialize(&self.data).unwrap_or_default().cleaned();
        let trouble = (!self.bad.is_empty()).then(|| {
            let names = self.bad.iter().map(|path| path.join(".")).collect::<Vec<_>>();
            format!("{NOTICES}: {}", names.join(", "))
        });
        (values, trouble)
    }

    pub(super) fn get(&self, path: &[impl AsRef<str>]) -> Result<Option<&Value>, NoticeSaveError> {
        if self.bad.iter().any(|bad| {
            bad.len() <= path.len() && bad.iter().zip(path).all(|(a, b)| a == b.as_ref())
        }) {
            return Err(InvalidData);
        }
        Ok(path.iter().try_fold(&self.data, |node, key| node.get(key.as_ref())))
    }
}
