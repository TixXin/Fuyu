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
    pages::{self as old, CHANGED, DESKTOP, GENERAL, LOOK, MARKET, NETWORK, OVERVIEW, PERMISSIONS, PLUGINS, PROVIDERS, SHORTCUTS, TRAY, TROUBLE, UPDATES, WINGS},
    spec::said,
    window::hits,
};

pub(super) const HOME: &str = "home";
pub(super) const MORE: &str = "more";
const PLUGIN: &str = "plugin:";
const PAGES: [(&str, &str, Word); 9] = [
    (HOME, "house", Word::TabHome),
    ("general", "sliders-horizontal", Word::TabGeneral),
    ("look", "palette", Word::TabLook),
    ("behavior", "mouse-pointer-click", Word::TabBehavior),
    ("notices", "bell", Word::TabNotices),
    ("shortcuts", "keyboard", Word::TabShortcuts),
    (CORE, "blocks", Word::TabCorePlugins),
    (OTHER, "puzzle", Word::TabOtherPlugins),
    (MORE, "ellipsis", Word::TabMore),
];
pub(super) const CORE: &str = "core-plugins";
pub(super) const OTHER: &str = "other-plugins";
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

pub(super) fn menu(lang: Lang) -> NavSection {
    NavSection::new(PAGES.map(|page| item(page, lang)))
}

pub(super) fn plugin_page(plugin: &str) -> String {
    format!("{PLUGIN}{plugin}")
}

pub(super) fn plugin_of(page: &str) -> Option<&str> {
    page.strip_prefix(PLUGIN)
}

pub(super) fn above<'a>(page: &str, cards: &[Card]) -> Option<&'a str> {
    let plugin = plugin_of(page)?;
    let card = cards.iter().find(|card| card.plugin == plugin);
    Some(if card.is_some_and(|card| card.official) { CORE } else { OTHER })
}

pub(super) fn trail(page: &str, cards: &[Card], lang: Lang) -> Vec<(SharedString, SharedString)> {
    let mut trail = vec![(HOME.into(), Word::Settings.shared(lang))];
    trail.extend(above(page, cards).map(|above| (above.into(), title(above, cards, lang))));
    trail.push((page.to_owned().into(), title(page, cards, lang)));
    trail
}

pub(super) fn about(lang: Lang) -> NavItem {
    item(ABOUT, lang)
}

pub(super) fn title(id: &str, cards: &[Card], lang: Lang) -> SharedString {
    if let Some(plugin) = id.strip_prefix(PLUGIN) {
        let card = cards.iter().find(|card| card.plugin == plugin);
        return card.map_or_else(|| plugin.to_owned().into(), |card| said(&card.title, lang));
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

pub(super) fn field_of(found: &str) -> Option<&str> {
    found.split_once('|').map(|(_, field)| field)
}

fn place(page: &str) -> Option<&'static str> {
    let mut places = PLACES.iter();
    places.find(|(_, all)| all.contains(&page)).map(|(id, _)| *id)
}

fn of_plugin(plugin: &str, cards: &[Card]) -> String {
    match cards.iter().find(|card| card.plugin == plugin) {
        Some(_) => plugin_page(plugin),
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
        let sections: Vec<_> = if page.id == PLUGINS {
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
    for (key, word) in [("sidebar-open", Word::ShowSidebar), ("sidebar-right", Word::SidebarOnRight)] {
        if named(word) {
            finds.push(Find { page: MORE.into(), key: key.into(), label: word.shared(lang) });
        }
    }
    for hit in hits::look(query, &known.now(lang), &mut Default::default()) {
        let page = match (hit.page, &hit.plugin) {
            (MARKET | OVERVIEW, _) => continue,
            (PLUGINS, Some(plugin)) => of_plugin(plugin, cards),
            (PLUGINS, None) => continue,
            (PROVIDERS, _) if hit.field.is_some() => "general".into(),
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
