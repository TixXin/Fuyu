use serde::{Deserialize, Serialize};

use super::book::Book;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StartPage {
    #[default]
    Last,
    Home,
    Fixed,
    Active,
}

impl StartPage {
    pub fn from_name(name: &str) -> Self {
        match name {
            "home" => Self::Home,
            "fixed" => Self::Fixed,
            "active" => Self::Active,
            _ => Self::Last,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Opening<'a> {
    pub start: StartPage,
    pub home: Option<&'a str>,
    pub fixed: Option<&'a str>,
    pub active: Option<&'a str>,
    pub urgent: Option<&'a str>,
    pub last: Option<&'a str>,
}

impl<'a> Opening<'a> {
    pub fn page(&self, book: &Book<'a>) -> Option<&'a str> {
        let shown = |page: Option<&'a str>| page.filter(|id| book.is_shown(id));
        let chosen = match self.start {
            StartPage::Last => shown(self.last),
            StartPage::Fixed => shown(self.fixed),
            StartPage::Active => shown(self.active),
            StartPage::Home => None,
        };
        self.urgent
            .filter(|id| book.is_enabled(id))
            .or(chosen)
            .or_else(|| shown(self.home))
            .or_else(|| book.order().first().copied())
            .or(self.last)
    }
}

pub fn active_page<'a>(
    book: &Book<'_>,
    lines: impl IntoIterator<Item = Option<&'a str>>,
    live: impl IntoIterator<Item = Option<&'a str>>,
    asked: impl IntoIterator<Item = Option<&'a str>>,
) -> Option<&'a str> {
    lines
        .into_iter()
        .chain(live)
        .chain(asked)
        .flatten()
        .find(|page| book.is_shown(page))
}
