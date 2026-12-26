use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

pub const NAME_MAX: usize = 16;
const ICON_NAME_MAX: usize = 40;
const ENTRIES_MAX: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Dock {
    #[default]
    Top,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sides {
    pub left: bool,
    pub right: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Back,
    Forward,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageLayout {
    pub order: Vec<String>,
    pub hidden: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub names: BTreeMap<String, String>,
    pub docks: BTreeMap<String, Dock>,
}

fn distinct(ids: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    ids.into_iter()
        .filter(|id| !id.is_empty() && seen.insert(id.clone()))
        .collect()
}

fn capped<Value>(
    entries: BTreeMap<String, Value>,
    keep: impl Fn(Value) -> Option<Value>,
) -> BTreeMap<String, Value> {
    entries
        .into_iter()
        .filter(|(id, _)| !id.is_empty())
        .filter_map(|(id, value)| Some((id, keep(value)?)))
        .take(ENTRIES_MAX)
        .collect()
}

pub fn clean_name(name: &str) -> Option<String> {
    let flat = name
        .split(|letter: char| letter.is_control() || letter.is_whitespace())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let cut: String = flat.chars().take(NAME_MAX).collect();
    let name = cut.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

pub fn arrange<Id: AsRef<str>>(defaults: &[Id], saved: &[String]) -> Vec<String> {
    let mut order = saved.to_vec();
    for (index, id) in defaults.iter().enumerate() {
        let id = id.as_ref();
        if order.iter().any(|known| known == id) {
            continue;
        }
        let at = defaults[..index]
            .iter()
            .rev()
            .find_map(|before| order.iter().position(|known| known == before.as_ref()))
            .map_or(0, |found| found + 1);
        order.insert(at, id.to_owned());
    }
    order
}

impl PageLayout {
    pub fn cleaned(self) -> Self {
        let mut docks = self.docks;
        docks.retain(|_, dock| *dock != Dock::Top);
        Self {
            order: distinct(self.order),
            hidden: distinct(self.hidden),
            icons: capped(self.icons, |icon| {
                (!icon.is_empty() && icon.chars().count() <= ICON_NAME_MAX).then_some(icon)
            }),
            names: capped(self.names, |name| clean_name(&name)),
            docks: capped(docks, Some),
        }
    }

    pub fn is_hidden(&self, id: &str) -> bool {
        self.hidden.iter().any(|hidden| hidden == id)
    }

    pub fn name(&self, id: &str) -> Option<&str> {
        self.names.get(id).map(String::as_str)
    }

    pub fn icon(&self, id: &str) -> Option<&str> {
        self.icons.get(id).map(String::as_str)
    }

    pub fn dock(&self, id: &str, sides: Sides) -> Dock {
        match self.docks.get(id) {
            Some(Dock::Left) if sides.left => Dock::Left,
            Some(Dock::Right) if sides.right => Dock::Right,
            _ => Dock::Top,
        }
    }

    pub fn step(&mut self, listed: &[&str], id: &str, step: Step) -> bool {
        let mut order = arrange(listed, &self.order);
        let Some(index) = order.iter().position(|known| known == id) else {
            return false;
        };
        let is_listed = |known: &String| listed.contains(&known.as_str());
        let target = match step {
            Step::Back => order[..index].iter().rposition(is_listed),
            Step::Forward => order[index + 1..]
                .iter()
                .position(is_listed)
                .map(|found| found + index + 1),
        };
        let Some(target) = target else {
            return false;
        };
        order.swap(index, target);
        self.order = order;
        true
    }

    pub fn place(&mut self, listed: &[&str], id: &str, before: Option<&str>) -> bool {
        let mut order = arrange(listed, &self.order);
        if before == Some(id) || !order.iter().any(|known| known == id) {
            return false;
        }
        order.retain(|known| known != id);
        let at = match before {
            None => order.len(),
            Some(before) => match order.iter().position(|known| known == before) {
                Some(at) => at,
                None => return false,
            },
        };
        order.insert(at, id.to_owned());
        self.order = order;
        true
    }

    pub fn set_hidden(&mut self, id: &str, hidden: bool) {
        self.hidden.retain(|known| known != id);
        if hidden {
            self.hidden.push(id.to_owned());
        }
    }

    pub fn set_icon(&mut self, id: &str, icon: Option<&str>) {
        match icon {
            Some(icon) => self.icons.insert(id.to_owned(), icon.to_owned()),
            None => self.icons.remove(id),
        };
    }

    pub fn set_name(&mut self, id: &str, name: Option<&str>) {
        match name.and_then(clean_name) {
            Some(name) => self.names.insert(id.to_owned(), name),
            None => self.names.remove(id),
        };
    }

    pub fn set_dock(&mut self, id: &str, dock: Dock) {
        match dock {
            Dock::Top => self.docks.remove(id),
            side => self.docks.insert(id.to_owned(), side),
        };
    }

    pub fn reset_order(&mut self) {
        self.order.clear();
        self.hidden.clear();
        self.docks.clear();
    }
}
