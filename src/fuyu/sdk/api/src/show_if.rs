use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::{Setting, SettingKind};

const SHOW_IF: &str = "show_if";

/// `show_if` 里的一个条件：同一个插件里 `key` 那一项现在的值是 `is` 里的一个。
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ShowIf {
    pub key: String,
    /// 没写 `is` 就是一个 `true`。
    pub is: Vec<Value>,
}

impl ShowIf {
    pub const fn new(key: String, is: Vec<Value>) -> Self {
        Self { key, is }
    }
}

impl ShowIf {
    fn read(written: &Value) -> Result<Self, String> {
        let Some(fields) = written.as_object() else {
            return Err("must be { key = \"…\", is = … } or a list of them".to_owned());
        };
        if let Some(odd) = fields.keys().find(|field| !matches!(field.as_str(), "key" | "is")) {
            return Err(format!("unknown field {odd}"));
        }
        let Some(key) = fields.get("key").and_then(Value::as_str) else {
            return Err("needs a key".to_owned());
        };
        let is = match fields.get("is") {
            None => vec![Value::Bool(true)],
            Some(Value::Array(any)) if any.is_empty() => return Err("is has no value in it".to_owned()),
            Some(Value::Array(any)) => any.clone(),
            Some(one) => vec![one.clone()],
        };
        Ok(Self { key: key.to_owned(), is })
    }

    /// 值是 `now` 时成不成立。`now` 是数组时，里面有一个对上就算。
    pub fn holds(&self, now: &Value) -> bool {
        let wanted = |now: &Value| self.is.iter().any(|is| same(is, now));
        match now {
            Value::Array(all) => all.iter().any(wanted),
            one => wanted(one),
        }
    }
}

fn same(one: &Value, other: &Value) -> bool {
    one == other || one.as_f64().zip(other.as_f64()).is_some_and(|(one, other)| one == other)
}

pub(crate) fn all(written: Option<&Value>) -> Result<Vec<ShowIf>, String> {
    match written {
        None => Ok(Vec::new()),
        Some(Value::Array(all)) => all.iter().map(ShowIf::read).collect(),
        Some(one) => ShowIf::read(one).map(|one| vec![one]),
    }
}

impl Setting {
    /// 同组条件全部成立才显示。
    pub fn show_if(&self) -> Result<Vec<ShowIf>, String> {
        all(self.extra.get(SHOW_IF))
    }

    /// 任一组成立即可，组内条件仍要全部成立。
    pub fn show_any(&self) -> Result<Vec<Vec<ShowIf>>, String> {
        let Some(written) = self.extra.get("show_any") else { return Ok(Vec::new()) };
        let groups = written.as_array().filter(|groups| !groups.is_empty()).ok_or("needs a non-empty list of groups")?;
        groups.iter().map(|group| {
            let group = all(Some(group))?;
            if group.is_empty() { Err("empty group".into()) } else { Ok(group) }
        }).collect()
    }

    pub fn disabled_if(&self) -> Result<Vec<ShowIf>, String> {
        all(self.extra.get("disabled_if"))
    }

    pub fn dependencies(&self) -> Vec<String> {
        let tests = self.show_if().unwrap_or_default().into_iter()
            .chain(self.disabled_if().unwrap_or_default())
            .chain(self.show_any().unwrap_or_default().into_iter().flatten());
        let depends = self.extra.get("depends_on").and_then(Value::as_array);
        tests.map(|test| test.key)
            .chain(depends.into_iter().flatten().filter_map(Value::as_str).map(str::to_owned))
            .collect()
    }
}

fn find<'a>(settings: &'a [Setting], key: &str) -> Option<&'a Setting> {
    settings.iter().find(|setting| setting.key == key)
}

/// 显示、禁用或动态选项的依赖是否绕回了当前键。
pub fn goes_round(settings: &[Setting], key: &str) -> bool {
    let mut seen = BTreeSet::new();
    let mut left = vec![key.to_owned()];
    while let Some(next) = left.pop() {
        let Some(setting) = find(settings, &next) else { continue };
        for dependency in setting.dependencies() {
            if dependency == key {
                return true;
            }
            if seen.insert(dependency.clone()) {
                left.push(dependency);
            }
        }
    }
    false
}

/// 条件的来源也要可见，密钥永远不能作为来源。
pub fn conditions_hold(settings: &[Setting], tests: &[ShowIf], now: &dyn Fn(&Setting) -> Value) -> bool {
    holds(settings, tests, now, &mut BTreeMap::new())
}

fn holds(settings: &[Setting], tests: &[ShowIf], now: &dyn Fn(&Setting) -> Value, known: &mut BTreeMap<String, bool>) -> bool {
    tests.iter().all(|test| find(settings, &test.key).is_some_and(|on| {
        on.kind != SettingKind::Password && test.holds(&now(on)) && wanted(settings, &test.key, now, known)
    }))
}

/// 错误条件不把设置藏起来。过滤平台时传入本平台能见到的声明。
pub fn is_wanted(settings: &[Setting], key: &str, now: &dyn Fn(&Setting) -> Value) -> bool {
    wanted(settings, key, now, &mut BTreeMap::new())
}

fn wanted(settings: &[Setting], key: &str, now: &dyn Fn(&Setting) -> Value, known: &mut BTreeMap<String, bool>) -> bool {
    if let Some(known) = known.get(key) {
        return *known;
    }
    let Some(setting) = find(settings, key) else { return true };
    if setting.extra.get("hidden").and_then(Value::as_bool) == Some(true) {
        return false;
    }
    let (Ok(all), Ok(any)) = (setting.show_if(), setting.show_any()) else { return true };
    let missing = all.iter().chain(any.iter().flatten()).any(|test| {
        find(settings, &test.key).is_none_or(|on| on.kind == SettingKind::Password)
    });
    let shown = missing || goes_round(settings, key)
        || (holds(settings, &all, now, known)
            && (any.is_empty() || any.iter().any(|group| holds(settings, group, now, known))));
    known.insert(key.to_owned(), shown);
    shown
}
