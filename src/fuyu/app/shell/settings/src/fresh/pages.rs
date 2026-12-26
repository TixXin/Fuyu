use app_kit::{
    Lang,
    side_nav::{NavItem, NavSection},
};
use gpui::SharedString;

use crate::{Card, Word, spec::said};

pub(super) const HOME: &str = "home";
const PLUGIN: &str = "plugin:";
const PAGES: [(&str, &str, Word); 8] = [
    (HOME, "house", Word::TabHome),
    ("general", "sliders-horizontal", Word::TabGeneral),
    ("look", "palette", Word::TabLook),
    ("behavior", "mouse-pointer-click", Word::TabBehavior),
    ("notices", "bell", Word::TabNotices),
    ("shortcuts", "keyboard", Word::TabShortcuts),
    ("core-plugins", "blocks", Word::TabCorePlugins),
    ("other-plugins", "puzzle", Word::TabOtherPlugins),
];
const CORE_SETTINGS: &str = "core-settings";
const OTHER_SETTINGS: &str = "other-settings";
const ABOUT: (&str, &str, Word) = ("about", "info", Word::TabAbout);

fn item((id, icon, word): (&'static str, &'static str, Word), lang: Lang) -> NavItem {
    NavItem::new(id, word.shared(lang)).icon(icon)
}

fn of_plugins(cards: &[Card], official: bool, lang: Lang) -> NavSection {
    let (id, word, icon) = if official {
        (CORE_SETTINGS, Word::TabCorePlugins, "blocks")
    } else {
        (OTHER_SETTINGS, Word::TabOtherPlugins, "puzzle")
    };
    let mut items: Vec<_> = cards
        .iter()
        .filter(|card| card.settings && card.official == official)
        .map(|card| {
            let made = NavItem::new(format!("{PLUGIN}{}", card.plugin), said(&card.title, lang));
            made.icon(card.icon.clone().unwrap_or_else(|| "puzzle".into()))
        })
        .collect();
    items.sort_by_key(|item| item.label.to_lowercase());
    NavSection::new(items)
        .titled(word.shared(lang))
        .icon(icon)
        .picks(id)
        .empty(Word::NoPluginSettings.shared(lang))
}

pub(super) fn sections(cards: &[Card], lang: Lang) -> [NavSection; 3] {
    [
        NavSection::new(PAGES.map(|page| item(page, lang))),
        of_plugins(cards, true, lang),
        of_plugins(cards, false, lang),
    ]
}

pub(super) fn about(lang: Lang) -> NavItem {
    item(ABOUT, lang)
}

pub(super) fn title(id: &str, cards: &[Card], lang: Lang) -> SharedString {
    if let Some(plugin) = id.strip_prefix(PLUGIN) {
        let card = cards.iter().find(|card| card.plugin == plugin);
        return card.map_or_else(|| plugin.to_owned().into(), |card| said(&card.title, lang));
    }
    match id {
        CORE_SETTINGS => return Word::TabCoreSettings.shared(lang),
        OTHER_SETTINGS => return Word::TabOtherSettings.shared(lang),
        _ => {}
    }
    let mut pages = PAGES.into_iter().chain([ABOUT]);
    let page = pages.find(|page| page.0 == id);
    page.map_or(Word::TabHome, |page| page.2).shared(lang)
}
