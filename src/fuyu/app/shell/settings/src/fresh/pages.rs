use app_kit::{
    Lang,
    form::Field,
    icon::IconSource,
    side_nav::{NavItem, NavSection},
};
use gpui::SharedString;

use super::{SettingsLayout, known::Known};
use crate::{
    Card, Word,
    pages::{self as old, CHANGED, DESKTOP, GENERAL, LOOK, MARKET, NETWORK, OVERVIEW, PERMISSIONS, PLUGINS, PROVIDERS, SHORTCUTS, TRAY, TROUBLE, UPDATES, WINGS},
    spec::said,
    window::hits,
};

pub(super) const HOME: &str = "home";
const PLUGIN: &str = "plugin:";
pub(super) const PAGES: [(&str, &str, Word); 8] = [
    (HOME, "house", Word::TabHome),
    ("general", "sliders-horizontal", Word::TabGeneral),
    ("look", "palette", Word::TabLook),
    ("behavior", "mouse-pointer-click", Word::TabBehavior),
    ("notices", "bell", Word::TabNotices),
    ("shortcuts", "keyboard", Word::TabShortcuts),
    (CORE, "blocks", Word::TabCorePlugins),
    (OTHER, "puzzle", Word::TabOtherPlugins),
];
pub(super) const CORE: &str = "core-plugins";
pub(super) const OTHER: &str = "other-plugins";
const PLACES: [(&str, &[&str]); 4] = [
    ("general", &[GENERAL, NETWORK, PERMISSIONS, UPDATES, TROUBLE]),
    ("look", &[LOOK, "motion", "bar", "panel"]),
    ("behavior", &["opening", "tuck", "yielding", WINGS, DESKTOP, TRAY]),
    ("shortcuts", &["keys", SHORTCUTS]),
];
pub(super) const ABOUT: (&str, &str, Word) = ("about", "info", Word::TabAbout);

fn item((id, icon, word): (&'static str, &'static str, Word), lang: Lang, layout: &SettingsLayout) -> NavItem {
    NavItem::new(id, layout.label(id, word, lang)).icon(layout.icon(id, icon))
}

pub(super) fn menu(lang: Lang, layout: &SettingsLayout) -> Vec<NavSection> {
    let row = |id: &String| PAGES.iter().find(|page| page.0 == id).map(|page| item(*page, lang, layout));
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

pub(super) fn above<'a>(page: &str, cards: &[Card]) -> Option<&'a str> {
    let plugin = plugin_of(page)?;
    let card = cards.iter().find(|card| card.plugin == plugin);
    Some(if card.is_some_and(|card| card.official) { CORE } else { OTHER })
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

fn icon(id: &str, cards: &[Card], layout: &SettingsLayout) -> IconSource {
    if let Some(plugin) = id.strip_prefix(PLUGIN) {
        let card = cards.iter().find(|card| card.plugin == plugin);
        return card.and_then(|card| card.icon.clone()).unwrap_or_else(|| "puzzle".into());
    }
    let mut pages = PAGES.into_iter().chain([ABOUT]);
    layout.icon(id, pages.find(|page| page.0 == id).map_or("puzzle", |page| page.1))
}

fn grouped(finds: Vec<Find>, cards: &[Card], lang: Lang, layout: &SettingsLayout) -> Vec<NavSection> {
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
            .titled(title(&page, cards, lang, layout))
            .icon(icon(&page, cards, layout))
    });
    made.collect()
}

pub(super) fn changed(known: &Known, lang: Lang, layout: &SettingsLayout) -> Vec<NavSection> {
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
    let first = |find: &Find| layout.menu.iter().chain(&layout.more).position(|page| *page == find.page).unwrap_or(PAGES.len());
    finds.sort_by_key(first);
    grouped(finds, cards, lang, layout)
}

pub(super) fn search(query: &str, known: &Known, lang: Lang, layout: &SettingsLayout) -> Vec<NavSection> {
    let words: Vec<_> = query.to_lowercase().split_whitespace().map(str::to_owned).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let cards = &known.facts.cards;
    let named = |id: &str, word: Word| {
        let names = [Lang::Zh, Lang::En].map(|lang| layout.label(id, word, lang).to_lowercase());
        words.iter().all(|word| names.iter().any(|name| name.contains(word)))
    };
    let pages = PAGES.into_iter().chain([ABOUT]).filter(|page| named(page.0, page.2));
    let mut finds: Vec<_> = pages
        .map(|(id, _, word)| Find {
            page: id.to_owned(),
            key: String::new(),
            label: layout.label(id, word, lang),
        })
        .collect();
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
        if hit.title != title(&page, cards, lang, layout) || page.starts_with(PLUGIN) {
            finds.push(Find { page, key, label: hit.title });
        }
    }
    grouped(finds, cards, lang, layout)
}
