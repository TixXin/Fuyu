use serde::{Deserialize, Serialize};

use super::cards::Cards;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopSettings {
    pub on: bool,
    pub locked: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    #[serde(flatten)]
    pub settings: DesktopSettings,
    #[serde(flatten)]
    pub cards: Cards,
}

impl Saved {
    pub fn cleaned(self) -> Self {
        Self {
            cards: self.cards.cleaned(),
            ..self
        }
    }

    pub const fn is_untouched(&self) -> bool {
        self.cards.made == 0
    }
}
