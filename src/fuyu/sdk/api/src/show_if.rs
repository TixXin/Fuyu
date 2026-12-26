use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::Setting;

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

impl Setting {
    /// 这一项的 `show_if`，几个条件要同时成立。没写是空的；读不懂是 `Err`，里面是英文的原因。
    pub fn show_if(&self) -> Result<Vec<ShowIf>, String> {
        match self.extra.get(SHOW_IF) {
            None => Ok(Vec::new()),
            Some(Value::Array(all)) => all.iter().map(ShowIf::read).collect(),
            Some(one) => ShowIf::read(one).map(|one| vec![one]),
        }
    }
}

fn find<'a>(settings: &'a [Setting], key: &str) -> Option<&'a Setting> {
    settings.iter().find(|setting| setting.key == key)
}

/// `key` 的条件一层层往上查，会不会又查回它自己。
pub fn goes_round(settings: &[Setting], key: &str) -> bool {
    let mut seen = BTreeSet::new();
    let mut left = vec![key.to_owned()];
    while let Some(next) = left.pop() {
        let asked = find(settings, &next).and_then(|setting| setting.show_if().ok()).unwrap_or_default();
        for one in asked {
            if one.key == key {
                return true;
            }
            if seen.insert(one.key.clone()) {
                left.push(one.key);
            }
        }
    }
    false
}

/// `settings` 里的 `key` 现在该不该显示。`now` 给出一项的值，没存过就给它的 `default`。
///
/// 条件指着的那一项自己没显示，这一项也不显示。条件写错（没有那个键、读不懂、绕成圈）时照样显示。
pub fn is_wanted(settings: &[Setting], key: &str, now: &dyn Fn(&Setting) -> Value) -> bool {
    wanted(settings, key, now, &mut BTreeMap::new())
}

fn wanted(settings: &[Setting], key: &str, now: &dyn Fn(&Setting) -> Value, known: &mut BTreeMap<String, bool>) -> bool {
    if let Some(known) = known.get(key) {
        return *known;
    }
    let asked = find(settings, key).and_then(|setting| setting.show_if().ok()).unwrap_or_default();
    let on: Option<Vec<_>> = asked.iter().map(|one| find(settings, &one.key).map(|on| (one, on))).collect();
    let is_shown = match on {
        Some(on) if !on.is_empty() && !goes_round(settings, key) => {
            on.into_iter().all(|(one, on)| one.holds(&now(on)) && wanted(settings, &on.key, now, known))
        }
        _ => true,
    };
    known.insert(key.to_owned(), is_shown);
    is_shown
}
