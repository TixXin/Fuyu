use app_shell_core::settings::{APART, LookSettings};
use serde_json::Value;

use super::{Fields, LOOK, LookError};

pub(super) const CLOSED: &str = "when_closed";
pub(super) const PEEK: &str = "when_peek";
const BAR: &str = "fade_bar";

#[derive(Clone, Copy, Default)]
pub(super) struct Created {
    pub look: bool,
    pub table: bool,
}

pub(super) struct Scope {
    pub table: &'static str,
    pub keys: Vec<&'static str>,
    pub guards: Vec<&'static str>,
}

pub(super) struct State {
    pub own: Option<Fields>,
    pub open: Fields,
    pub bar: Option<bool>,
}

fn put(fields: &mut Fields, key: &str, value: Option<&Value>) {
    if fields.get(key) == value {
        return;
    }
    if let Some(value) = value {
        fields.insert(key.to_owned(), value.clone());
    } else {
        fields.remove(key);
    }
}

fn decode(mut values: Fields) -> Result<LookSettings, LookError> {
    let automatic = values.get("material").is_some_and(Value::is_null);
    if automatic {
        values.remove("material");
    }
    let mut settings = super::super::row::decode(&Value::Object(values))?;
    if automatic {
        settings.material = None;
    }
    Ok(settings)
}

impl Scope {
    fn defaults(&self) -> Fields {
        if self.table == CLOSED { LookSettings::default().when_closed } else { Fields::new() }
    }

    fn watches_bar(&self) -> bool {
        self.table == CLOSED && (self.keys.contains(&"fade") || self.guards.contains(&"fade"))
    }

    fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.keys.iter().chain(&self.guards).copied()
    }

    pub(super) fn inspect(&self, raw: &Fields) -> Result<(State, LookSettings, LookSettings), LookError> {
        let table = raw.get(self.table).map(|v| v.as_object().ok_or(LookError::InvalidData)).transpose()?;
        let overrides = match table {
            Some(table) => APART.into_iter()
                .filter_map(|key| Some((key.to_owned(), table.get(key)?.clone())))
                .collect(),
            None => self.defaults(),
        };
        let bar = if self.watches_bar() {
            match raw.get(BAR) {
                Some(Value::Bool(value)) => Some(*value),
                Some(_) => return Err(LookError::InvalidData),
                None => None,
            }
        } else {
            None
        };
        let open: Fields = self.names().filter_map(|key| {
            let overridden = overrides.contains_key(key) || key == "fade" && bar == Some(false);
            if overridden && self.guards.contains(&key) {
                return None;
            }
            Some((key.to_owned(), raw.get(key)?.clone()))
        }).collect();
        let own = table.map(|_| self.names().filter_map(|key| {
            Some((key.to_owned(), overrides.get(key)?.clone()))
        }).collect());
        let expanded = decode(open.clone())?;
        let mut effective = open.clone();
        if bar == Some(false) {
            effective.insert("fade".into(), Value::Bool(false));
        }
        effective.extend(overrides);
        Ok((State { own, open, bar }, expanded, decode(effective)?))
    }

    pub(super) fn capture(&self, raw: &Fields) -> Result<State, LookError> {
        self.inspect(raw).map(|(state, ..)| state)
    }

    fn overrides(&self, state: &State) -> Fields {
        state.own.clone().unwrap_or_else(|| self.defaults())
    }

    pub(super) fn selected(&self, state: &State) -> Fields {
        let mut values = self.overrides(state);
        values.retain(|name, _| self.keys.contains(&name.as_str()));
        values
    }

    pub(super) fn matches(&self, expected: &State, now: &State, preparing: bool) -> bool {
        if expected.bar != now.bar {
            return false;
        }
        if expected.own != now.own {
            if !preparing || expected.own.is_some() && now.own.is_some() {
                return false;
            }
            let defaults = self.defaults();
            if self.names().any(|key| defaults.contains_key(key))
                || expected.own.iter().chain(&now.own).any(|fields| !fields.is_empty())
            {
                return false;
            }
        }
        let own = self.overrides(expected);
        self.names().filter(|&key| {
            let overridden = own.contains_key(key) || key == "fade" && expected.bar == Some(false);
            !overridden || preparing && self.keys.contains(&key)
        }).all(|key| expected.open.get(key) == now.open.get(key))
    }

    pub(super) fn replace(
        &self,
        parts: &mut Fields,
        target: &Fields,
        bar: Option<bool>,
        remove: Option<Created>,
    ) -> Result<(), String> {
        let remove = remove.unwrap_or_default();
        let look = parts.entry(LOOK).or_insert_with(|| Value::Object(Fields::new()));
        let look = look.as_object_mut().ok_or("invalid look")?;
        let table = look.entry(self.table).or_insert_with(|| Value::Object(self.defaults()));
        let table = table.as_object_mut().ok_or("invalid side")?;
        for &key in &self.keys {
            put(table, key, target.get(key));
        }
        if remove.table && *table == self.defaults() {
            look.remove(self.table);
        }
        if self.table == CLOSED && self.keys.contains(&"fade") {
            put(look, BAR, bar.map(Value::Bool).as_ref());
        }
        if remove.look && look.is_empty() {
            parts.remove(LOOK);
        }
        Ok(())
    }
}
