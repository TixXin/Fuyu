use std::collections::BTreeMap;

use fuyu_contracts_search::source::{Item, Who};
use serde::{Deserialize, Serialize};

pub const MAX_PINS: usize = 9;
pub const MAX_USES: usize = 300;
pub const MAX_FALLBACKS: usize = 20;
pub const WEB: &str = "web";
pub const WEB_SEARCH: &str = "https://www.bing.com/search?q={{query}}";

const DAY_MS: i64 = 86_400_000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Place {
    pub who: Who,
    pub id: String,
}

impl Place {
    pub fn new(who: &Who, id: &str) -> Self {
        Self { who: who.clone(), id: id.to_owned() }
    }

    pub fn key(&self) -> String {
        format!("{}\n{}\n{}", self.who.plugin, self.who.source, self.id)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Use {
    pub count: u32,
    pub at: i64,
}

impl Use {
    pub fn boost(self, now: i64) -> f64 {
        f64::from(self.count.min(10)) * 2.0 + if now - self.at < DAY_MS { 5.0 } else { 0.0 }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Uses(BTreeMap<Who, BTreeMap<String, Use>>);

#[derive(Serialize, Deserialize)]
struct Line {
    plugin: String,
    source: String,
    id: String,
    count: u32,
    at: i64,
}

impl Uses {
    pub fn of(&self, who: &Who) -> Option<&BTreeMap<String, Use>> {
        self.0.get(who)
    }

    pub fn note(&mut self, place: &Place, now: i64) {
        let of = self.0.entry(place.who.clone()).or_default();
        let used = of.entry(place.id.clone()).or_default();
        *used = Use { count: used.count.saturating_add(1), at: now };
        while self.0.values().map(BTreeMap::len).sum::<usize>() > MAX_USES {
            let all = self.0.iter().flat_map(|(who, of)| of.iter().map(move |(id, used)| (used.at, who, id)));
            let Some((_, who, id)) = all.min() else { return };
            let (who, id) = (who.clone(), id.clone());
            if let Some(of) = self.0.get_mut(&who) {
                of.remove(&id);
            }
        }
    }

    pub fn write(&self) -> String {
        let lines = self.0.iter().flat_map(|(who, of)| {
            of.iter().map(|(id, used)| Line {
                plugin: who.plugin.clone(),
                source: who.source.clone(),
                id: id.clone(),
                count: used.count,
                at: used.at,
            })
        });
        serde_json::to_string(&lines.collect::<Vec<_>>()).unwrap_or_default()
    }

    pub fn read(text: &str) -> Self {
        let mut uses = Self::default();
        for line in lines::<Line>(text) {
            let used = Use { count: line.count, at: line.at };
            uses.0.entry(Who::new(line.plugin, line.source)).or_default().insert(line.id, used);
        }
        uses
    }
}

fn lines<T: serde::de::DeserializeOwned>(text: &str) -> Vec<T> {
    let all: Vec<serde_json::Value> = serde_json::from_str(text).unwrap_or_default();
    all.into_iter().filter_map(|line| serde_json::from_value(line).ok()).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    pub place: Place,
    pub title: String,
    pub subtitle: String,
    pub icon: String,
    pub at: i64,
}

impl Pin {
    pub fn of(place: Place, item: &Item, at: i64) -> Self {
        Self { place, title: item.title.clone(), subtitle: item.subtitle.clone(), icon: item.icon.clone(), at }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pins(pub Vec<Pin>);

impl Pins {
    pub fn has(&self, place: &Place) -> bool {
        self.0.iter().any(|pin| pin.place == *place)
    }

    pub fn put(&mut self, pin: Pin) -> bool {
        if let Some(known) = self.0.iter_mut().find(|known| known.place == pin.place) {
            *known = Pin { at: known.at, ..pin };
            return true;
        }
        let room = self.0.len() < MAX_PINS;
        if room {
            self.0.push(pin);
        }
        room
    }

    pub fn remove(&mut self, place: &Place) {
        self.0.retain(|pin| pin.place != *place);
    }

    pub fn shift(&mut self, place: &Place, left: bool) {
        let Some(at) = self.0.iter().position(|pin| pin.place == *place) else { return };
        let to = if left { at.checked_sub(1) } else { Some(at + 1).filter(|to| *to < self.0.len()) };
        if let Some(to) = to {
            self.0.swap(at, to);
        }
    }

    pub fn write(&self) -> String {
        serde_json::to_string(&self.0).unwrap_or_default()
    }

    pub fn read(text: &str) -> Self {
        let mut pins = Self::default();
        for pin in lines::<Pin>(text) {
            let whole = !pin.place.id.is_empty() && !pin.place.who.source.is_empty() && !pin.title.is_empty();
            if whole && !pins.has(&pin.place) {
                pins.put(pin);
            }
        }
        pins
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Fallback {
    Builtin { id: String },
    Entry { place: Place, title: String, subtitle: String, icon: String },
    Url { id: String, title: String, template: String },
}

impl Fallback {
    pub fn key(&self) -> String {
        match self {
            Self::Builtin { id } => format!("builtin:{id}"),
            Self::Entry { place, .. } => format!("entry:{}", place.key()),
            Self::Url { id, .. } => format!("url:{id}"),
        }
    }

    pub fn address(&self, text: &str) -> Option<String> {
        match self {
            Self::Builtin { id } if id == WEB => Some(web_address(WEB_SEARCH, text)),
            Self::Url { template, .. } => Some(web_address(template, text)),
            _ => None,
        }
    }

    pub fn shows(&self) -> bool {
        !matches!(self, Self::Builtin { id } if id != WEB)
    }
}

fn is_web(template: &str) -> bool {
    let rest = template.strip_prefix("https://").or_else(|| template.strip_prefix("http://"));
    template.len() <= 500 && rest.is_some_and(|rest| !rest.is_empty() && !rest.starts_with(['/', '?', '#']))
}

pub fn escaped(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn web_address(template: &str, text: &str) -> String {
    let template = Some(template.trim()).filter(|template| is_web(template)).unwrap_or(WEB_SEARCH);
    let text = escaped(text.trim());
    for hole in ["{{query}}", "{query}"] {
        if template.contains(hole) {
            return template.replace(hole, &text);
        }
    }
    let joint = if template.contains('?') { '&' } else { '?' };
    format!("{template}{joint}q={text}")
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fallbacks(Option<Vec<Fallback>>);

impl Fallbacks {
    pub fn list(&self) -> Vec<Fallback> {
        self.0.clone().unwrap_or_else(|| vec![Fallback::Builtin { id: WEB.to_owned() }])
    }

    pub fn has(&self, place: &Place) -> bool {
        let entries = self.0.iter().flatten();
        entries.into_iter().any(|one| matches!(one, Fallback::Entry { place: known, .. } if known == place))
    }

    pub fn toggle(&mut self, place: Place, item: &Item) -> Option<bool> {
        let mut all = self.list();
        let before = all.len();
        all.retain(|one| !matches!(one, Fallback::Entry { place: known, .. } if *known == place));
        let adds = all.len() == before;
        if adds && before >= MAX_FALLBACKS {
            return None;
        }
        if adds {
            let (title, subtitle, icon) = (item.title.clone(), item.subtitle.clone(), item.icon.clone());
            all.push(Fallback::Entry { place, title, subtitle, icon });
        }
        self.0 = Some(all);
        Some(adds)
    }

    pub fn remove(&mut self, key: &str) -> Option<Fallback> {
        let mut all = self.list();
        let at = all.iter().position(|one| one.key() == key)?;
        let gone = all.remove(at);
        self.0 = Some(all);
        Some(gone)
    }

    pub fn restore(&mut self) {
        self.0 = None;
    }

    pub fn write(&self) -> String {
        self.0.as_ref().and_then(|all| serde_json::to_string(all).ok()).unwrap_or_default()
    }

    pub fn read(text: &str) -> Self {
        if text.is_empty() {
            return Self(None);
        }
        let mut all: Vec<Fallback> = Vec::new();
        for one in lines::<Fallback>(text) {
            let sound = !matches!(&one, Fallback::Url { template, .. } if !is_web(template.trim()));
            if sound && all.len() < MAX_FALLBACKS && all.iter().all(|known| known.key() != one.key()) {
                all.push(one);
            }
        }
        Self(Some(all))
    }
}
