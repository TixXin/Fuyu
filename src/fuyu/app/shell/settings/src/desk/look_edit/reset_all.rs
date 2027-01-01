use app_shell_core::settings::{APART, LookSettings};
use serde_json::Value;

use super::{Fields, LOOK, LookError, LookSnapshot, row};
use crate::Source;

const EXTRA: [&str; 5] = ["island_opacity", "idle_dim", "idle_dim_seconds", "idle_dim_opacity", "fade_bar"];
const CLOSED: &str = "when_closed";
const PEEK: &str = "when_peek";

#[derive(Clone, PartialEq)]
pub(crate) struct Original {
    open: Fields,
    closed: Option<Fields>,
    peek: Option<Fields>,
}

#[derive(Clone)]
pub(crate) struct Restore {
    before: Original,
    after: Original,
}

pub(crate) enum Outcome {
    Saved(Box<Restore>),
    Undone,
    Same,
    Rejected(LookError),
    Changed,
    Unverified,
}

fn select(raw: &Fields, names: impl Iterator<Item = &'static str>) -> Result<Fields, LookError> {
    let mut values: Fields = names.filter_map(|key| Some((key.to_owned(), raw.get(key)?.clone()))).collect();
    let automatic = values.get("material").is_some_and(Value::is_null);
    if automatic {
        values.remove("material");
    }
    row::decode(&Value::Object(values.clone()))?;
    if automatic {
        values.insert("material".into(), Value::Null);
    }
    Ok(values)
}

fn table(raw: &Fields, name: &str) -> Result<Option<Fields>, LookError> {
    raw.get(name).map(|value| {
        select(value.as_object().ok_or(LookError::InvalidData)?, APART.into_iter())
    }).transpose()
}

fn names() -> impl Iterator<Item = &'static str> {
    APART.into_iter().chain(EXTRA)
}

impl Original {
    pub(crate) fn of(snapshot: &LookSnapshot) -> Result<Self, LookError> {
        Self::capture(snapshot.original()?)
    }

    fn capture(raw: &Fields) -> Result<Self, LookError> {
        Ok(Self {
            open: select(raw, names())?,
            closed: table(raw, CLOSED)?,
            peek: table(raw, PEEK)?,
        })
    }

    fn defaults(raw: &Fields) -> Self {
        let others = |key| raw.get(key).and_then(Value::as_object)
            .is_some_and(|table| table.keys().any(|name| !APART.contains(&name.as_str())));
        Self {
            open: Fields::new(),
            closed: others(CLOSED).then(|| LookSettings::default().when_closed),
            peek: others(PEEK).then(Fields::new),
        }
    }

    pub(crate) fn pending(snapshot: &LookSnapshot) -> Result<Option<Self>, LookError> {
        let raw = snapshot.original()?;
        let original = Self::capture(raw)?;
        Ok((original != Self::defaults(raw)).then_some(original))
    }

    fn put(&self, raw: &mut Fields) {
        for name in names() {
            raw.remove(name);
        }
        raw.extend(self.open.clone());
        for (key, target) in [(CLOSED, &self.closed), (PEEK, &self.peek)] {
            let mut table = match raw.remove(key) {
                Some(Value::Object(mut table)) => {
                    table.retain(|name, _| !APART.contains(&name.as_str()));
                    table
                }
                _ => Fields::new(),
            };
            if let Some(fields) = target {
                table.extend(fields.clone());
            } else if table.is_empty() {
                continue;
            } else if key == CLOSED {
                table.extend(LookSettings::default().when_closed);
            }
            raw.insert(key.into(), Value::Object(table));
        }
    }

    fn apply(&self, parts: &mut Fields, restore: Option<&Self>) -> Result<Option<Self>, LookError> {
        let Some(value) = parts.get_mut(LOOK) else { return Err(LookError::Conflict) };
        let raw = value.as_object_mut().ok_or(LookError::InvalidData)?;
        if Self::capture(raw)? != *self {
            return Err(LookError::Conflict);
        }
        let target = restore.cloned().unwrap_or_else(|| Self::defaults(raw));
        if target == *self {
            return Ok(None);
        }
        target.put(raw);
        Ok(Some(target))
    }

    pub(crate) fn run(self, source: &dyn Source, restore: Option<Self>) -> Outcome {
        let Some(desk) = source.review_desk() else { return Outcome::Rejected(LookError::Unavailable) };
        let applied = desk.kept.edit(|parts| Ok(self.apply(parts, restore.as_ref())));
        let after = match applied {
            Err(_) => return Outcome::Rejected(LookError::WriteFailed),
            Ok(Err(error)) => return Outcome::Rejected(error),
            Ok(Ok(None)) => return Outcome::Same,
            Ok(Ok(Some(after))) => after,
        };
        let latest = desk.kept.edit(|parts| {
            let Some(value) = parts.get(LOOK) else { return Ok(None) };
            let raw = value.as_object().ok_or("invalid look")?;
            Self::capture(raw).map(Some).map_err(|_| "invalid appearance".into())
        });
        match latest {
            Err(_) => Outcome::Unverified,
            Ok(now) if now.as_ref() != Some(&after) => Outcome::Changed,
            Ok(_) if restore.is_some() => Outcome::Undone,
            Ok(_) => Outcome::Saved(Box::new(Restore { before: self, after })),
        }
    }
}

impl Restore {
    pub(crate) fn current(&self, snapshot: &LookSnapshot) -> bool {
        Original::of(snapshot).is_ok_and(|now| now == self.after)
    }

    pub(crate) fn undo(self, source: &dyn Source) -> Outcome {
        self.after.run(source, Some(self.before))
    }
}
