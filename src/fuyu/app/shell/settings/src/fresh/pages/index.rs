mod nicknames;
mod ordinary;

use std::collections::{BTreeMap, HashMap, HashSet, hash_map::Entry};

use app_kit::{
    Lang,
    form::{Control, Field, Section, Value},
    side_nav::{NavItem, NavSection},
};
use gpui::SharedString;

pub(in crate::fresh) use nicknames::asks_to_reset;

use super::{ABOUT, INSIDE, SettingsLayout, item, plugin_of, plugin_page, visible};
use crate::{
    Facts, Word,
    fresh::{appearance, known::Known},
    pages::{self as old, PLUGINS},
    spec,
    search::hits,
};

#[derive(Default)]
pub(in crate::fresh) struct Index {
    pages: Vec<NavItem>,
    names: Vec<(usize, [SharedString; 2])>,
    sources: HashMap<&'static str, Vec<usize>>,
    plugins: HashMap<String, usize>,
    fields: HashMap<(&'static str, SharedString), Row>,
    ordinary: Vec<ordinary::Names>,
    prerequisites: HashMap<SharedString, SharedString>,
    redirects: HashMap<SharedString, SharedString>,
    initials: HashMap<String, String>,
    parents: Parents,
    values: HashMap<SharedString, [Value; 2]>,
    together: HashMap<SharedString, Vec<SharedString>>,
    turns: HashMap<SharedString, SharedString>,
    lang: Lang,
}

struct Row {
    at: usize,
    title: SharedString,
    group: SharedString,
    off: bool,
    hint: SharedString,
}

const BAR: &str = "bar";
const COMMON: [&str; 9] = [
    "at-login", "language", "look/font_scale", "island/trigger", "island/collapse", "notices/paused",
    "island/motion.reduced", "island/arrow_keys", "proxy/mode",
];

type Parents = HashMap<usize, SharedString>;

fn path(pages: &[NavItem], parents: &Parents, at: usize) -> SharedString {
    let page = &pages[at];
    let above = INSIDE.iter().find(|(_, inner)| inner.0 == page.id.as_ref())
        .and_then(|(above, _)| pages.iter().position(|page| page.id.as_ref() == *above))
        .map(|above| path(pages, parents, above))
        .or_else(|| parents.get(&at).cloned());
    above.map_or_else(|| page.label.clone(), |above| format!("{above} › {}", page.label).into())
}

fn searchable(field: &Field) -> bool {
    !field.key.is_empty() && hits::searchable(field) && !matches!(field.control, Control::Credential { .. })
}

#[derive(Default)]
struct Changes {
    items: BTreeMap<usize, Vec<NavItem>>,
    seen: HashSet<SharedString>,
}

impl Changes {
    fn push(&mut self, at: usize, page: &NavItem, key: &str, label: SharedString) {
        let id: SharedString = format!("{}|{key}", page.id).into();
        if self.seen.insert(id.clone()) {
            self.items.entry(at).or_default().push(NavItem::new(id, label));
        }
    }

    fn finish(self, pages: &[NavItem], parents: &Parents) -> Vec<NavSection> {
        let mut items: Vec<_> = self.items.into_iter().collect();
        items.sort_by_key(|&(at, _)| {
            let above = |page: &str| INSIDE.iter().find(|(_, inner)| inner.0 == page).map(|(above, _)| *above);
            let mut top = pages[at].id.as_ref();
            while let Some(next) = above(top) {
                top = next;
            }
            (pages.iter().position(|page| page.id == top).unwrap_or(at), at)
        });
        items.into_iter().map(|(at, items)| {
            let page = &pages[at];
            let mut section = NavSection::new(items).titled(path(pages, parents, at));
            section.icon = page.icon.clone();
            section
        }).collect()
    }
}

fn plugin_pages(facts: &Facts, lang: Lang) -> BTreeMap<&str, NavItem> {
    let mut pages = BTreeMap::new();
    for card in &facts.cards {
        let page = NavItem::new(plugin_page(&card.plugin), spec::said(&card.title, lang))
            .icon(card.icon.clone().unwrap_or_else(|| "puzzle".into()));
        pages.entry(card.plugin.as_str()).or_insert(page);
    }
    for entry in &facts.entries {
        pages.entry(&entry.plugin).or_insert_with(|| {
            let page = NavItem::new(plugin_page(&entry.plugin), spec::said(&entry.title, lang));
            page.icon("puzzle")
        });
    }
    pages
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    SystemField,
    PluginField,
    Page,
    Plugin,
    TitlePart,
    Related,
}

impl Rank {
    fn from_match(score: u8, exact: Self) -> Self {
        match score {
            0 => exact,
            1 => Self::TitlePart,
            _ => Self::Related,
        }
    }
}

struct Match {
    at: usize,
    rank: Rank,
    label: SharedString,
    group: SharedString,
    hint: SharedString,
    redirect: Option<SharedString>,
}

#[derive(Default)]
struct Matches {
    seen: HashMap<SharedString, usize>,
    rows: Vec<(SharedString, Match)>,
}

impl Matches {
    fn push(&mut self, id: SharedString, item: Match) {
        if item.label.trim().is_empty() {
            return;
        }
        match self.seen.entry(id.clone()) {
            Entry::Occupied(entry) => {
                let previous = &mut self.rows[*entry.get()].1;
                if item.rank < previous.rank {
                    *previous = item;
                }
            }
            Entry::Vacant(entry) => {
                entry.insert(self.rows.len());
                self.rows.push((id, item));
            }
        }
    }

    fn page(&mut self, at: usize, page: &NavItem, rank: u8, hint: SharedString) {
        let kind = if plugin_of(&page.id).is_some() { Rank::Plugin } else { Rank::Page };
        self.push(page.id.clone(), Match {
            at, rank: Rank::from_match(rank, kind), label: page.label.clone(),
            group: SharedString::default(), hint, redirect: None,
        });
    }

    fn field(&mut self, page: &NavItem, row: &Row, key: &SharedString, rank: u8, hidden: Option<(hits::Hidden, hits::Hit)>, lang: Lang) {
        let kind = if plugin_of(&page.id).is_some() { Rank::PluginField } else { Rank::SystemField };
        let (source, label, group, hint, redirect) = if let Some((origin, hit)) = hidden {
            let hint = match (row.off, lang) {
                (true, Lang::Zh) => format!("先开启「{}」", row.title).into(),
                (true, Lang::En) => format!("Turn on “{}” first", row.title).into(),
                _ => hit.help,
            };
            (origin.key, hit.title, origin.section, hint, Some(key.clone()))
        } else {
            (key.clone(), row.title.clone(), row.group.clone(), row.hint.clone(), None)
        };
        let id = format!("{}|{source}", page.id).into();
        self.push(id, Match { at: row.at, rank: Rank::from_match(rank, kind), label, group, hint, redirect });
    }

    fn finish(self, pages: &[NavItem], parents: &Parents, redirects: &mut HashMap<SharedString, SharedString>) -> Vec<NavSection> {
        let mut rows = self.rows;
        rows.sort_by_key(|(_, row)| (row.rank, row.at));
        rows.truncate(hits::MOST);
        let mut labels = HashSet::new();
        let mut repeated = HashSet::new();
        for (_, row) in &rows {
            if !labels.insert((row.at, row.label.clone())) {
                repeated.insert((row.at, row.label.clone()));
            }
        }
        let mut groups = Vec::new();
        let mut positions = HashMap::new();
        for (id, row) in rows {
            let at = *positions.entry(row.at).or_insert_with(|| {
                let page = &pages[row.at];
                let mut section = NavSection::default().titled(path(pages, parents, row.at));
                section.icon = page.icon.clone();
                groups.push(section);
                groups.len() - 1
            });
            if let Some(key) = row.redirect {
                redirects.insert(id.clone(), key);
            }
            let mut label = row.label.to_string();
            if !row.group.is_empty() && row.group != row.label && repeated.contains(&(row.at, row.label)) {
                label.push('\n');
                label.push_str(&row.group);
            }
            if !row.hint.is_empty() {
                label.push('\n');
                label.push_str(&row.hint);
            }
            groups[at].items.push(NavItem::new(id, label));
        }
        groups
    }
}

impl Index {
    pub(in crate::fresh) fn read(known: &Known, lang: Lang, layout: &SettingsLayout) -> (Self, Vec<NavSection>) {
        let now = known.now(lang);
        let mut index = Self { lang, ..Self::default() };
        let mut changes = Changes::default();
        let mut moved = Vec::new();
        let plugins = plugin_pages(now.facts, lang);
        let menu = visible(&layout.menu, now.facts).chain(visible(&layout.more, now.facts));
        for page @ (id, _, word, sources) in menu.chain([ABOUT]).chain(INSIDE.into_iter().map(|(_, page)| page)) {
            let at = index.pages.len();
            index.pages.push(item(page, lang, layout));
            let names = [Lang::Zh, Lang::En].map(|lang| layout.label(id, word, lang));
            index.names.push((at, names));
            if id == super::OPEN_PANEL && let Some(look) = old::find(old::LOOK) {
                for mut section in look.sections(&now) {
                    section.fields.retain(|field| super::moved(&field.key) == Some(id));
                    index.rows(old::LOOK, at, section, &mut changes);
                }
            }
            if super::is_look(id) {
                let sections = [Lang::Zh, Lang::En].map(|lang| known.look.index_sections(id, lang));
                index.ordinary_rows(old::LOOK, at, sections, lang, &mut changes);
            }
            if id == old::MARKET && let Some(shop) = &now.facts.shop {
                let by_itself = Field::new(crate::fresh::market::BY_ITSELF, Word::ShopByItself.shared(lang), Control::Toggle(shop.by_itself))
                    .default(Value::Flag(true))
                    .help(Word::ShopByItselfHelp.shared(lang));
                index.rows(old::MARKET, at, Section { fields: vec![by_itself], ..Section::default() }, &mut changes);
            }
            for source in sources.iter().filter_map(|id| old::find(id)) {
                if !source.is_listed(now.facts) {
                    continue;
                }
                index.sources.entry(source.id).or_default().push(at);
                if id == old::LOOK {
                    continue;
                }
                if source.id == PLUGINS {
                    for (&plugin, page) in &plugins {
                        if !plugin.is_empty() && !plugin.contains('|') {
                            index.plugins.insert(plugin.to_owned(), index.pages.len());
                            index.parents.insert(index.pages.len(), index.pages[at].label.clone());
                            index.pages.push(page.clone());
                        }
                    }
                    continue;
                }
                if let Some(mut sections) = ordinary::sections(source.id, known) {
                    for section in sections.iter_mut().flatten() {
                        section.fields.retain(|field| super::stays(id, &field.key));
                    }
                    index.ordinary_rows(source.id, at, sections, lang, &mut changes);
                    continue;
                }
                for mut section in source.sections(&now) {
                    section.fields.retain(|field| super::stays(id, &field.key));
                    let placed = section.fields.extract_if(.., |field| super::is_placed_at_home(&field.key)).collect();
                    let at_home = Section { title: Word::BarItems.shared(lang), fields: placed, ..Section::default() };
                    if let Some(home) = index.pages.iter().position(|page| page.id == super::HOME) {
                        index.rows(source.id, home, at_home, &mut changes);
                    }
                    for (to, title) in [(super::HOME, Word::BarLooks.shared(lang)), (super::BEHAVIOR, section.title.clone()), (super::GESTURES, section.title.clone()), (super::OPENING, section.title.clone()), (super::CLOSING, section.title.clone()), (super::TUCK, section.title.clone()), (super::PLACE, section.title.clone())] {
                        let fields = section.fields.extract_if(.., |field| super::moved(&field.key) == Some(to)).collect();
                        moved.push((source.id, to, Section { title, fields, ..Section::default() }));
                    }
                    index.rows(source.id, at, section, &mut changes);
                }
            }
        }
        for (source, to, section) in moved {
            if let Some(at) = index.pages.iter().position(|page| page.id == to) {
                index.rows(source, at, section, &mut changes);
            }
        }
        for (plugin, section) in spec::sections(&now.facts.entries, lang) {
            if let Some(&at) = index.plugins.get(&plugin) {
                index.rows(PLUGINS, at, section, &mut changes);
            }
        }
        for entry in &now.facts.entries {
            if let Some(&at) = index.plugins.get(&entry.plugin) && now.facts.card(&entry.plugin).is_none() {
                index.names.push((at, [Lang::Zh, Lang::En].map(|lang| spec::said(&entry.title, lang))));
            }
        }
        index.distinguish_plugins(now.facts, lang);
        let changes = changes.finish(&index.pages, &index.parents);
        (index, changes)
    }

    fn distinguish_plugins(&mut self, facts: &Facts, lang: Lang) {
        let mut names = HashSet::new();
        let mut repeated = HashSet::new();
        for page in &self.pages {
            if !names.insert(page.label.clone()) {
                repeated.insert(page.label.clone());
            }
        }
        for page in &mut self.pages {
            if let Some(id) = plugin_of(&page.id) && repeated.contains(&page.label) {
                let Some(card) = facts.card(id) else { continue };
                let apart = facts.told_apart(card, |_| true, lang).unwrap_or_else(|| card.author(lang));
                page.label = format!("{} · {apart}", page.label).into();
            }
        }
    }

    fn rows(&mut self, source: &'static str, at: usize, section: Section, changes: &mut Changes) {
        let mut group = section.title;
        for field in section.fields.into_iter().filter(searchable) {
            if matches!(field.control, Control::Group { .. }) {
                group = field.title.clone();
            }
            self.add_row(source, at, field, group.clone(), SharedString::default(), changes);
        }
    }

    fn add_row(
        &mut self, source: &'static str, at: usize, field: Field, group: SharedString,
        mut hint: SharedString, changes: &mut Changes,
    ) {
        if source == old::LOOK && !field.blocked.is_empty()
            && let Some(key) = appearance::prerequisite(&field.key)
        {
            let id = format!("{}|{}", self.pages[at].id, field.key);
            self.prerequisites.insert(id.into(), key.into());
            hint = field.blocked.clone();
        }
        if field.changed() {
            let turn = field.turn(self.lang);
            let label = if hint.is_empty() {
                field.title.clone()
            } else {
                format!("{}\n{hint}", field.title).into()
            };
            if super::is_on_bar(&field.key) {
                let id: SharedString = format!("{}|{BAR}", self.pages[at].id).into();
                self.together.entry(id).or_default().push(format!("{}|{}", self.pages[at].id, field.key).into());
                changes.push(at, &self.pages[at], BAR, group.clone());
            } else {
                changes.push(at, &self.pages[at], &field.key, label);
            }
            if source != old::NOTICES && let (Some(usual), Some(now)) = (field.default.clone(), field.control.value()) {
                let id: SharedString = format!("{}|{}", self.pages[at].id, field.key).into();
                if let Some(turn) = turn {
                    self.turns.insert(id.clone(), turn.into());
                }
                self.values.insert(id, [usual, now]);
            }
        }
        let off = matches!(field.control, Control::Toggle(false)) && field.blocked.is_empty();
        self.fields.insert((source, field.key), Row { at, title: field.title, group, off, hint });
    }

    pub(in crate::fresh) fn keys(&self) -> Vec<String> {
        let mut keys: Vec<_> = self.fields.iter().map(|((_, key), row)| format!("{}|{key}", self.pages[row.at].id)).collect();
        keys.sort();
        keys
    }

    pub(in crate::fresh) fn common(&self) -> Vec<NavSection> {
        COMMON.iter().filter_map(|key| {
            let (_, row) = self.fields.iter().find(|((_, field), _)| field.as_ref() == *key)?;
            let page = &self.pages[row.at];
            let mut section = NavSection::new([NavItem::new(format!("{}|{key}", page.id), row.title.clone())]).titled(path(&self.pages, &self.parents, row.at));
            section.icon = page.icon.clone();
            Some(section)
        }).collect()
    }

    pub(in crate::fresh) fn usual(&self, id: &str) -> Vec<(SharedString, [Value; 2])> {
        if Self::on_page_only(id) {
            return Vec::new();
        }
        let one = [SharedString::from(id.to_owned())];
        let ids = self.together.get(id).map_or(&one[..], Vec::as_slice);
        ids.iter().filter_map(|id| {
            Some((super::field_of(id)?.to_owned().into(), self.values.get(id)?.clone()))
        }).collect()
    }

    pub(in crate::fresh) fn turn(&self, id: &str) -> Option<&SharedString> {
        self.turns.get(id)
    }

    pub(in crate::fresh) fn on_page_only(id: &str) -> bool {
        match (super::page_of(id), super::field_of(id)) {
            (old::DESKTOP, Some(key)) => crate::desktop::is_card(key),
            (crate::fresh::open_apps::PAGE, Some("island/scenes.apps" | "island/scenes.never_fullscreen")) => true,
            _ => false,
        }
    }

    pub(in crate::fresh) fn can_restore(&self, id: &str) -> bool {
        !Self::on_page_only(id) && (self.together.contains_key(id) || self.values.contains_key(id))
    }

    pub(in crate::fresh) fn target<'a>(&'a self, id: &'a str) -> Option<&'a str> {
        self.redirects.get(id).map(AsRef::as_ref).or_else(|| self.changed_target(id))
    }

    pub(in crate::fresh) fn changed_target<'a>(&'a self, id: &'a str) -> Option<&'a str> {
        self.prerequisites.get(id).map(AsRef::as_ref).or_else(|| super::field_of(id))
    }

    pub(in crate::fresh) fn search(&mut self, text: &str, known: &Known, lang: Lang) -> Vec<NavSection> {
        self.redirects.clear();
        let Some(mut query) = hits::Query::new(text, &mut self.initials, true) else { return Vec::new() };
        let mut found = Matches::default();
        for (at, [zh, en]) in &self.names {
            if let Some(rank) = query.rank(zh, en, &[]) {
                found.page(*at, &self.pages[*at], rank, self.parents.get(at).cloned().unwrap_or_default());
            }
        }
        for names in &self.ordinary {
            if let Some(rank) = names.rank(&mut query)
                && let Some(row) = self.fields.get(&names.field)
            {
                found.field(&self.pages[row.at], row, &names.field.1, rank, None, lang);
            }
        }
        let now = known.now(lang);
        for (rank, hit, hidden) in hits::candidates(&mut query, &now).flatten() {
            if let Some(key) = hit.field.clone() {
                if let Some(row) = self.fields.get(&(hit.page, key.clone())) {
                    found.field(&self.pages[row.at], row, &key, rank, hidden.map(|origin| (origin, hit)), lang);
                }
            } else if let Some(plugin) = hit.plugin {
                if hit.page == PLUGINS && let Some(&at) = self.plugins.get(&plugin) {
                    found.page(at, &self.pages[at], rank, self.parents.get(&at).cloned().unwrap_or_default());
                }
            } else if let Some(destinations) = self.sources.get(hit.page) {
                for &at in destinations {
                    found.page(at, &self.pages[at], rank, SharedString::default());
                }
            }
        }
        for target in nicknames::targets(text) {
            match target.split_once('|') {
                Some((_, key)) => {
                    if let Some(((_, key), row)) = self.fields.iter().find(|((_, field), _)| field.as_ref() == key) {
                        found.field(&self.pages[row.at], row, key, 2, None, lang);
                    }
                }
                None => {
                    if let Some(at) = self.pages.iter().position(|page| page.id == target) {
                        found.page(at, &self.pages[at], 2, SharedString::default());
                    }
                }
            }
        }
        found.finish(&self.pages, &self.parents, &mut self.redirects)
    }
}

#[cfg(test)]
mod tests;
