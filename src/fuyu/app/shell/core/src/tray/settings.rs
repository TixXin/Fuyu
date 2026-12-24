use serde::{Deserialize, Deserializer, Serialize, de::IgnoredAny};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrayStyle {
    #[default]
    Entry,
    Status,
    Compact,
}

impl TrayStyle {
    pub const ALL: [Self; 3] = [Self::Entry, Self::Status, Self::Compact];
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TraySettings {
    #[serde(deserialize_with = "shown_unless_hidden")]
    pub visible: bool,
    #[serde(deserialize_with = "known_style")]
    pub style: TrayStyle,
    #[serde(deserialize_with = "known_plugins")]
    pub cards: Vec<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Read<T> {
    Fine(T),
    Odd(IgnoredAny),
}

impl<T> Read<T> {
    fn fine(self) -> Option<T> {
        match self {
            Self::Fine(value) => Some(value),
            Self::Odd(_) => None,
        }
    }
}

fn shown_unless_hidden<'de, D: Deserializer<'de>>(from: D) -> Result<bool, D::Error> {
    Ok(Read::deserialize(from)?.fine().unwrap_or(true))
}

fn known_style<'de, D: Deserializer<'de>>(from: D) -> Result<TrayStyle, D::Error> {
    Ok(Read::deserialize(from)?.fine().unwrap_or_default())
}

fn known_plugins<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<String>, D::Error> {
    let read: Option<Vec<Read<String>>> = Read::deserialize(from)?.fine();
    let names = read.unwrap_or_default().into_iter();
    Ok(names.filter_map(Read::fine).collect())
}

impl Default for TraySettings {
    fn default() -> Self {
        Self {
            visible: true,
            style: TrayStyle::Entry,
            cards: Vec::new(),
        }
    }
}

impl TraySettings {
    pub fn cleaned(self) -> Self {
        let mut cards: Vec<String> = Vec::new();
        for plugin in self.cards {
            if !plugin.trim().is_empty() && !cards.contains(&plugin) {
                cards.push(plugin);
            }
        }
        Self { cards, ..self }
    }
}
