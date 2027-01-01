use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub const MOST_ITEMS: usize = 4;
pub const BORROW_SECONDS: [u8; 3] = [3, 5, 8];
const USUAL_BORROW: u8 = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Content {
    #[default]
    Auto,
    Fixed,
    Borrow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mark {
    #[default]
    Dot,
    Glow,
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClosedBar {
    pub content: Content,
    pub items: Vec<String>,
    pub borrow_seconds: u8,
    pub mark: Mark,
}

impl Default for ClosedBar {
    fn default() -> Self {
        Self { content: Content::Auto, items: Vec::new(), borrow_seconds: USUAL_BORROW, mark: Mark::Dot }
    }
}

impl ClosedBar {
    pub fn cleaned(mut self) -> Self {
        let mut seen = BTreeSet::new();
        self.items.retain(|id| !id.trim().is_empty() && seen.insert(id.clone()));
        self.items.truncate(MOST_ITEMS);
        if !BORROW_SECONDS.contains(&self.borrow_seconds) {
            self.borrow_seconds = USUAL_BORROW;
        }
        self
    }

    pub fn acts_as(&self) -> Content {
        if self.items.is_empty() { Content::Auto } else { self.content }
    }

    pub fn is_fixed(&self) -> bool {
        self.acts_as() != Content::Auto
    }

    pub fn shows(&self, item: &str) -> bool {
        !self.is_fixed() || self.items.iter().any(|id| id == item)
    }

    pub fn borrow_ms(&self) -> f64 {
        f64::from(self.borrow_seconds) * 1_000.0
    }

    pub fn pick(&mut self, item: &str, on: bool) -> bool {
        let at = self.items.iter().position(|id| id == item);
        match (at, on) {
            (Some(at), false) => {
                self.items.remove(at);
            }
            (None, true) if self.items.len() < MOST_ITEMS => self.items.push(item.to_owned()),
            (None, true) => return false,
            _ => {}
        }
        true
    }
}
