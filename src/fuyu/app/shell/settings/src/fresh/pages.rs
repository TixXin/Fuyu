mod index;

use app_kit::{
    Lang,
    side_nav::{NavItem, NavSection},
};
use gpui::SharedString;

use super::SettingsLayout;
#[cfg(test)]
use super::known::Known;
use crate::{
    Card, Word,
    pages::{
        DESKTOP, DEVELOPER, GENERAL, LAYOUT, LOOK, NETWORK, NOTICES, OVERVIEW, PERMISSIONS,
        PLUGINS, PROVIDERS, SHORTCUTS, TRAY, TROUBLE, UPDATES, WINGS,
    },
    spec::said,
};

pub(super) use index::Index;

pub(super) const HOME: &str = "home";
const PLUGIN: &str = "plugin:";
pub(super) const CORE: &str = "core-plugins";
pub(super) const OTHER: &str = "other-plugins";
type Page = (&'static str, &'static str, Word, &'static [&'static str]);
pub(super) const PAGES: [Page; 8] = [
    (HOME, "house", Word::TabHome, &[OVERVIEW, LAYOUT]),
    (GENERAL, "sliders-horizontal", Word::TabGeneral, &[GENERAL, NETWORK, PERMISSIONS, PROVIDERS, DEVELOPER, TROUBLE]),
    (LOOK, "palette", Word::TabLook, &[LOOK, "motion", "bar", "panel"]),
    ("behavior", "mouse-pointer-click", Word::TabBehavior, &["opening", "tuck", "yielding", WINGS, DESKTOP, TRAY]),
    (NOTICES, "bell", Word::TabNotices, &[NOTICES]),
    (SHORTCUTS, "keyboard", Word::TabShortcuts, &[SHORTCUTS]),
    (CORE, "blocks", Word::TabCorePlugins, &[PLUGINS]),
    (OTHER, "puzzle", Word::TabOtherPlugins, &[PLUGINS]),
];
pub(super) const ABOUT: Page = ("about", "info", Word::TabAbout, &[UPDATES]);

fn item((id, icon, word, _): Page, lang: Lang, layout: &SettingsLayout) -> NavItem {
    NavItem::new(id, layout.label(id, word, lang)).icon(layout.icon(id, icon))
}

fn listed(id: &str) -> Option<Page> {
    PAGES.iter().find(|page| page.0 == id).copied()
}

pub(super) fn menu(lang: Lang, layout: &SettingsLayout) -> Vec<NavSection> {
    let row = |id: &String| listed(id).map(|page| item(page, lang, layout));
    vec![
        NavSection::new(layout.menu.iter().filter_map(row)),
        NavSection::new(layout.more.iter().filter_map(row))
            .titled(layout.label("more", Word::GroupMore, lang))
            .icon(layout.icon("more", "ellipsis"))
            .empty(layout.label("empty", Word::MoreEmpty, lang)),
    ]
}

pub(super) fn plugin_page(plugin: &str) -> String {
    format!("{PLUGIN}{plugin}")
}

pub(super) fn plugin_of(page: &str) -> Option<&str> {
    page.strip_prefix(PLUGIN)
}

fn category(card: Option<&Card>) -> &'static str {
    if card.is_some_and(|card| card.official) { CORE } else { OTHER }
}

pub(super) fn above(page: &str, cards: &[Card]) -> Option<&'static str> {
    let plugin = plugin_of(page)?;
    let card = cards.iter().find(|card| card.plugin == plugin);
    Some(category(card))
}

pub(super) fn trail(page: &str, cards: &[Card], lang: Lang, layout: &SettingsLayout) -> Vec<(SharedString, SharedString)> {
    let mut trail = vec![(HOME.into(), layout.label("settings", Word::Settings, lang))];
    trail.extend(above(page, cards).map(|above| (above.into(), title(above, cards, lang, layout))));
    trail.push((page.to_owned().into(), title(page, cards, lang, layout)));
    trail
}

pub(super) fn about(lang: Lang, layout: &SettingsLayout) -> NavItem {
    item(ABOUT, lang, layout)
}

pub(super) fn title(id: &str, cards: &[Card], lang: Lang, layout: &SettingsLayout) -> SharedString {
    if let Some(plugin) = id.strip_prefix(PLUGIN) {
        let card = cards.iter().find(|card| card.plugin == plugin);
        return card.map_or_else(|| plugin.to_owned().into(), |card| said(&card.title, lang));
    }
    let mut pages = PAGES.into_iter().chain([ABOUT]);
    let page = pages.find(|page| page.0 == id);
    layout.label(id, page.map_or(Word::TabHome, |page| page.2), lang)
}

pub(super) fn page_of(found: &str) -> &str {
    found.split_once('|').map_or(found, |(page, _)| page)
}

pub(super) fn field_of(found: &str) -> Option<&str> {
    found.split_once('|').map(|(_, field)| field).filter(|field| !field.is_empty())
}

#[cfg(test)]
pub(super) fn changed(known: &Known, lang: Lang, layout: &SettingsLayout) -> Vec<NavSection> {
    Index::read(known, lang, layout).1
}

#[cfg(test)]
pub(super) fn search(query: &str, known: &Known, lang: Lang, layout: &SettingsLayout) -> Vec<NavSection> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    Index::read(known, lang, layout).0.search(query, known, lang)
}
