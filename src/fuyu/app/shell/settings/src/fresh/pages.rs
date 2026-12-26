use app_kit::{
    Lang,
    form::Field,
    icon::IconSource,
    side_nav::{NavItem, NavSection},
};
use gpui::SharedString;

use super::known::Known;
use crate::{
    Card, Word,
    pages::{self as old, CHANGED, DESKTOP, GENERAL, LOOK, MARKET, NETWORK, OVERVIEW, PERMISSIONS, PLUGIN_SETTINGS, PLUGINS, SHORTCUTS, TRAY, TROUBLE, UPDATES, WINGS},
    spec::said,
    window::hits,
};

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
const PLACES: [(&str, &[&str]); 4] = [
    ("general", &[GENERAL, NETWORK, PERMISSIONS, UPDATES, TROUBLE]),
    ("look", &[LOOK, "motion", "bar", "panel"]),
    ("behavior", &["opening", "tuck", "yielding", WINGS, DESKTOP, TRAY]),
    ("shortcuts", &["keys", SHORTCUTS]),
];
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

struct Find {
    page: String,
    key: String,
    label: SharedString,
}

pub(super) fn page_of(found: &str) -> &str {
    found.split_once('|').map_or(found, |(page, _)| page)
}

fn place(page: &str) -> Option<&'static str> {
    let mut places = PLACES.iter();
    places.find(|(_, all)| all.contains(&page)).map(|(id, _)| *id)
}

fn of_plugin(plugin: &str, cards: &[Card]) -> String {
    match cards.iter().find(|card| card.plugin == plugin) {
        Some(card) if card.settings => format!("{PLUGIN}{plugin}"),
        Some(card) if card.official => "core-plugins".into(),
        Some(_) => "other-plugins".into(),
        None => "general".into(),
    }
}

fn icon(id: &str, cards: &[Card]) -> IconSource {
    if let Some(plugin) = id.strip_prefix(PLUGIN) {
        let card = cards.iter().find(|card| card.plugin == plugin);
        return card.and_then(|card| card.icon.clone()).unwrap_or_else(|| "puzzle".into());
    }
    let mut pages = PAGES.into_iter().chain([ABOUT]);
    pages.find(|page| page.0 == id).map_or("puzzle", |page| page.1).into()
}

fn grouped(finds: Vec<Find>, cards: &[Card], lang: Lang) -> Vec<NavSection> {
    let mut groups: Vec<(String, Vec<NavItem>)> = Vec::new();
    for Find { page, key, label } in finds {
        let item = NavItem::new(format!("{page}|{key}"), label);
        match groups.iter_mut().find(|(id, _)| *id == page) {
            Some((_, items)) if items.iter().any(|one| one.id == item.id) => {}
            Some((_, items)) => items.push(item),
            None => groups.push((page, vec![item])),
        }
    }
    let made = groups.into_iter().map(|(page, items)| {
        NavSection::new(items)
            .titled(title(&page, cards, lang))
            .icon(icon(&page, cards))
    });
    made.collect()
}

pub(super) fn changed(known: &Known, lang: Lang) -> Vec<NavSection> {
    let (now, cards) = (known.now(lang), &known.facts.cards);
    let mut finds = Vec::new();
    for page in old::all().filter(|page| page.id != CHANGED) {
        let sections: Vec<_> = if page.id == PLUGIN_SETTINGS {
            let made = old::by_plugin(&now).into_iter();
            made.map(|(plugin, section)| (of_plugin(&plugin, cards), section)).collect()
        } else {
            let Some(id) = place(page.id) else { continue };
            page.sections(&now).into_iter().map(|section| (id.to_owned(), section)).collect()
        };
        for (page, section) in sections {
            finds.extend(section.fields.into_iter().filter(Field::changed).map(|field| Find {
                page: page.clone(),
                key: field.key.to_string(),
                label: field.title,
            }));
        }
    }
    let first = |find: &Find| PAGES.iter().position(|page| page.0 == find.page).unwrap_or(PAGES.len());
    finds.sort_by_key(first);
    grouped(finds, cards, lang)
}

pub(super) fn search(query: &str, known: &Known, lang: Lang) -> Vec<NavSection> {
    let words: Vec<_> = query.to_lowercase().split_whitespace().map(str::to_owned).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let cards = &known.facts.cards;
    let named = |word: Word| {
        let names = [Lang::Zh, Lang::En].map(|lang| word.text(lang).to_lowercase());
        words.iter().all(|word| names.iter().any(|name| name.contains(word)))
    };
    let pages = PAGES.into_iter().chain([ABOUT]).filter(|page| named(page.2));
    let mut finds: Vec<_> = pages
        .map(|(id, _, word)| Find {
            page: id.to_owned(),
            key: String::new(),
            label: word.shared(lang),
        })
        .collect();
    for hit in hits::look(query, &known.now(lang)) {
        let page = match (hit.page, &hit.plugin) {
            (MARKET | OVERVIEW, _) => continue,
            (PLUGINS | PLUGIN_SETTINGS, Some(plugin)) => of_plugin(plugin, cards),
            (PLUGINS | PLUGIN_SETTINGS, None) => continue,
            (page, _) => match place(page) {
                Some(page) => page.to_owned(),
                None => continue,
            },
        };
        let key = hit.field.map_or_else(|| format!("{}:{}", hit.page, hit.title), String::from);
        if hit.title != title(&page, cards, lang) || page.starts_with(PLUGIN) {
            finds.push(Find { page, key, label: hit.title });
        }
    }
    grouped(finds, cards, lang)
}
