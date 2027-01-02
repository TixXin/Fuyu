mod nicknames;
mod ordinary;
mod restore;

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
    Facts, Good, Word,
    fresh::{appearance, known::Known, topics::{gestures, wheel}},
    pages::{self as old, PLUGINS},
    spec,
    search::{hits, text::{Query, Spells, Text}},
};

#[derive(Default)]
pub(in crate::fresh) struct Index {
    pages: Vec<NavItem>,
    names: Vec<(usize, Text)>,
    sources: HashMap<&'static str, Vec<usize>>,
    plugins: HashMap<String, usize>,
    fields: HashMap<(&'static str, SharedString), Row>,
    ordinary: Vec<ordinary::Names>,
    prerequisites: HashMap<SharedString, SharedString>,
    redirects: HashMap<SharedString, SharedString>,
    lines: Vec<hits::Line>,
    goods: Vec<Offered>,
    common: Vec<NavSection>,
    spells: Spells,
    parents: Parents,
    look: Option<std::sync::Arc<crate::LookSnapshot>>,
    look_rows: HashSet<SharedString>,
    values: HashMap<SharedString, [Value; 2]>,
    together: HashMap<SharedString, Vec<SharedString>>,
    bar_items: Vec<app_shell_core::bar::items::Placement>,
    pub(in crate::fresh) sidebar_bar: Option<bool>,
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

struct Offered {
    at: usize,
    id: SharedString,
    title: SharedString,
    hint: SharedString,
    text: Text,
}

const GOOD: &str = "good/";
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
    Loose,
    Offered,
}

impl Rank {
    fn from_match(score: u8, exact: Self) -> Self {
        match score {
            0 => exact,
            1 => Self::TitlePart,
            2 => Self::Related,
            _ => Self::Loose,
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

    fn field(&mut self, page: &NavItem, row: &Row, key: &SharedString, rank: u8, hidden: Option<(&hits::Hidden, &hits::Hit)>, lang: Lang) {
        let kind = if plugin_of(&page.id).is_some() || page.id == super::PLUGIN_KEYS { Rank::PluginField } else { Rank::SystemField };
        let (source, label, group, hint, redirect) = if let Some((origin, hit)) = hidden {
            let hint = match (row.off, lang) {
                (true, Lang::Zh) => format!("先开启「{}」", row.title).into(),
                (true, Lang::En) => format!("Turn on “{}” first", row.title).into(),
                _ => hit.help.clone(),
            };
            (origin.key.clone(), hit.title.clone(), origin.section.clone(), hint, Some(key.clone()))
        } else {
            (key.clone(), row.title.clone(), row.group.clone(), row.hint.clone(), None)
        };
        let id = format!("{}|{source}", page.id).into();
        self.push(id, Match { at: row.at, rank: Rank::from_match(rank, kind), label, group, hint, redirect });
    }

    fn finish(self, pages: &[NavItem], parents: &Parents, lang: Lang, redirects: &mut HashMap<SharedString, SharedString>) -> Vec<NavSection> {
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
            let is_offered = row.rank == Rank::Offered;
            let at = *positions.entry((row.at, is_offered)).or_insert_with(|| {
                let page = &pages[row.at];
                let mut title = path(pages, parents, row.at);
                if is_offered {
                    title = format!("{title} › {}", Word::ShopMissing.text(lang)).into();
                }
                let mut section = NavSection::default().titled(title);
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
    pub(in crate::fresh) fn read(known: &Known, lang: Lang, layout: &SettingsLayout, spells: &Spells) -> (Self, Vec<NavSection>) {
        let now = known.now(lang);
        let look = known.look.snapshot().cloned().map(std::sync::Arc::new);
        let mut index = Self { lang, look, spells: spells.clone(), ..Self::default() };
        let mut changes = Changes::default();
        let mut moved = Vec::new();
        let plugins = plugin_pages(now.facts, lang);
        let menu = visible(&layout.menu, now.facts).chain(visible(&layout.more, now.facts));
        for page @ (id, _, word, sources) in menu.chain([ABOUT]).chain(INSIDE.into_iter().map(|(_, page)| page)) {
            let at = index.pages.len();
            index.pages.push(item(page, lang, layout));
            let [zh, en] = [Lang::Zh, Lang::En].map(|lang| layout.label(id, word, lang));
            index.names.push((at, Text::new(&zh, &en, &[], spells)));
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
                let missing = shop.goods.iter().filter(|good| good.installed.is_none() && now.facts.card(&good.id).is_none());
                index.goods.extend(missing.map(|good| Offered::new(at, good, lang, spells)));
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
                    if source.id == BAR {
                        wheel::describe(&mut section, known, lang);
                    }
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
                index.names.push((at, Text::new(&entry.title.zh, &entry.title.en, &[], spells)));
            }
        }
        index.bar_items.clone_from(&now.island.bar_items);
        index.distinguish_plugins(now.facts, lang);
        index.common = index.listed_first();
        index.lines = hits::lines(&now, spells);
        let mut changes = changes.finish(&index.pages, &index.parents);
        index.include_bar(known, &mut changes);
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
                let apart = facts.told_apart(card, lang).unwrap_or_else(|| card.author(lang));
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
        let appearance = source == old::LOOK && super::is_look(&self.pages[at].id);
        let changed = if appearance {
            self.look.as_ref().is_some_and(|raw| raw.is_explicit(&field.key) == Ok(true))
        } else {
            field.changed()
        };
        if changed {
            let mut reason = hint.clone();
            if appearance && field.key == "look/opacity" && self.look.as_ref().is_some_and(|raw| {
                raw.settings().material() == app_shell_core::settings::Material::Solid
            }) {
                let id = format!("{}|{}", self.pages[at].id, field.key);
                self.prerequisites.insert(id.into(), crate::look::MATERIAL.into());
                reason = Word::LookSolidFirst.shared(self.lang);
            }
            let label = if source == BAR && wheel::handles(&field.key) {
                wheel::sidebar_title(&field.key, self.lang)
            } else if reason.is_empty() {
                field.title.clone()
            } else {
                format!("{}\n{reason}", field.title).into()
            };
            if super::is_on_bar(&field.key) {
                let id: SharedString = format!("{}|{BAR}", self.pages[at].id).into();
                self.together.entry(id).or_default().push(format!("{}|{}", self.pages[at].id, field.key).into());
                changes.push(at, &self.pages[at], BAR, group.clone());
            } else {
                changes.push(at, &self.pages[at], &field.key, label);
            }
            if appearance {
                let id: SharedString = format!("{}|{}", self.pages[at].id, field.key).into();
                let turn = if field.changed() { field.turn(self.lang) } else { None };
                self.turns.insert(id.clone(), turn.map(Into::into).unwrap_or_else(|| Word::LookClearOverride.shared(self.lang)));
                self.look_rows.insert(id);
            } else if source != old::NOTICES && let (Some(usual), Some(now)) = (field.default.clone(), field.control.value()) {
                let id: SharedString = format!("{}|{}", self.pages[at].id, field.key).into();
                if let Some(turn) = field.turn(self.lang) {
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
        self.common.clone()
    }

    fn listed_first(&self) -> Vec<NavSection> {
        COMMON.iter().filter_map(|key| {
            let (_, row) = self.fields.iter().find(|((_, field), _)| field.as_ref() == *key)?;
            let page = &self.pages[row.at];
            let mut section = NavSection::new([NavItem::new(format!("{}|{key}", page.id), row.title.clone())]).titled(path(&self.pages, &self.parents, row.at));
            section.icon = page.icon.clone();
            Some(section)
        }).collect()
    }

    pub(in crate::fresh) fn is_bar_group(&self, id: &str) -> bool {
        self.together.contains_key(id)
    }

    pub(in crate::fresh) fn include_bar(&mut self, known: &Known, changes: &mut Vec<NavSection>) {
        let stored = known.gestures.as_ref().and_then(|snapshot| snapshot.raw.as_ref().ok())
            .and_then(|raw| raw.get("bar_items"));
        if self.bar_items.is_empty() && stored.is_none_or(|items| items.as_array().is_some_and(Vec::is_empty)) {
            return;
        }
        let id: SharedString = format!("{}|{BAR}", super::HOME).into();
        if self.is_bar_group(&id) {
            return;
        }
        let Some(at) = self.pages.iter().position(|page| page.id == super::HOME) else { return };
        self.together.insert(id.clone(), Vec::new());
        let row = NavItem::new(id, Word::BarItems.shared(self.lang));
        if let Some(home) = changes.iter_mut().find(|group| {
            group.items.iter().any(|item| super::page_of(&item.id) == super::HOME)
        }) {
            home.items.push(row);
        } else {
            let mut home = NavSection::new([row]).titled(path(&self.pages, &self.parents, at));
            home.icon = self.pages[at].icon.clone();
            changes.insert(0, home);
        }
    }

    pub(in crate::fresh) fn bar_scope(&self, id: &str) -> Option<&[app_shell_core::bar::items::Placement]> {
        let keys = self.together.get(id)?;
        let mut members = HashSet::new();
        for key in keys {
            let item = super::field_of(key)?.strip_prefix(crate::row::PREFIX)?.strip_prefix("bar_items.")?;
            if !self.values.contains_key(key) || !members.insert(item) {
                return None;
            }
        }
        let saved = &self.bar_items;
        (!saved.is_empty() && saved.len() == members.len()
            && saved.iter().all(|item| members.remove(item.id.as_str()))).then_some(saved)
    }

    pub(in crate::fresh) fn usual(&self, id: &str) -> Vec<(SharedString, [Value; 2])> {
        if Self::on_page_only(id) || self.sidebar_bar.is_some() && self.is_bar_group(id) {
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
            (super::GESTURES, Some(key)) if wheel::handles(key) || crate::TurnField::from_key(key).is_some() => true,
            (old::DESKTOP, Some(key)) => crate::desktop::is_card(key),
            (crate::fresh::open_apps::PAGE, Some("island/scenes.apps" | "island/scenes.never_fullscreen")) => true,
            _ => false,
        }
    }

    pub(in crate::fresh) fn can_restore(&self, id: &str) -> bool {
        if self.look_rows.contains(id) {
            return !self.prerequisites.contains_key(id);
        }
        if self.is_bar_group(id) {
            return self.sidebar_bar != Some(false) && self.bar_scope(id).is_some();
        }
        !Self::on_page_only(id) && self.values.contains_key(id)
    }

    pub(in crate::fresh) fn look_row(&self, id: &str) -> Option<&std::sync::Arc<crate::LookSnapshot>> {
        self.look.as_ref().filter(|_| self.look_rows.contains(id))
    }

    pub(in crate::fresh) fn target<'a>(&'a self, id: &'a str) -> Option<&'a str> {
        self.redirects.get(id).map(AsRef::as_ref).or_else(|| self.changed_target(id))
    }

    pub(in crate::fresh) fn changed_target<'a>(&'a self, id: &'a str) -> Option<&'a str> {
        if id == Self::RESTORATION {
            return None;
        }
        self.prerequisites.get(id).map(AsRef::as_ref).or_else(|| super::field_of(id))
    }

    #[cfg(test)]
    pub(in crate::fresh) fn search(&mut self, text: &str) -> Vec<NavSection> {
        self.search_in(text, false)
    }

    pub(in crate::fresh) fn search_in(&mut self, text: &str, restoration: bool) -> Vec<NavSection> {
        self.redirects.clear();
        let Some(query) = Query::new(text, &self.spells) else { return Vec::new() };
        let mut found = self.matches(&query, false);
        if restoration {
            self.match_restoration(&query, &mut found);
        }
        self.nicknamed(text, &mut found);
        if found.rows.is_empty() {
            found = self.matches(&query, true);
        }
        if text.trim().eq_ignore_ascii_case("wheel") || text.trim() == "滚轮" {
            found.rows.retain(|(id, _)| !gestures::in_sidebar(id));
        }
        found.finish(&self.pages, &self.parents, self.lang, &mut self.redirects)
    }

    fn matches(&self, query: &Query, loosely: bool) -> Matches {
        let mut found = Matches::default();
        let weigh = |text: &Text| if loosely { query.weigh_loosely(text) } else { query.weigh(text) };
        for (key, title, terms) in wheel::SEARCH {
            let key = SharedString::from(key);
            if let Some(row) = self.fields.get(&(BAR, key.clone()))
                && let Some(rank) = weigh(&query.text(title.0, title.1, terms))
            {
                found.field(&self.pages[row.at], row, &key, rank, None, self.lang);
            }
        }
        for (at, text) in &self.names {
            if let Some(rank) = weigh(text) {
                found.page(*at, &self.pages[*at], rank, self.parents.get(at).cloned().unwrap_or_default());
            }
        }
        for names in &self.ordinary {
            if let Some(rank) = names.rank(weigh)
                && let Some(row) = self.fields.get(&names.field)
            {
                found.field(&self.pages[row.at], row, &names.field.1, rank, None, self.lang);
            }
        }
        for line in &self.lines {
            if let Some(rank) = line.weigh(query, loosely) {
                self.lead(line, rank, &mut found);
            }
        }
        for good in &self.goods {
            if weigh(&good.text).is_some() {
                found.push(good.id.clone(), Match {
                    at: good.at, rank: Rank::Offered, label: good.title.clone(),
                    group: SharedString::default(), hint: good.hint.clone(), redirect: None,
                });
            }
        }
        found
    }

    fn lead(&self, line: &hits::Line, rank: u8, found: &mut Matches) {
        let hit = &line.hit;
        if let Some(key) = &hit.field {
            let block_key = (hit.page == PLUGINS)
                .then(|| spec::parts(key))
                .flatten()
                .and_then(|(owner, name)| name.strip_prefix(spec::RESULT).map(|id| spec::key(owner, &format!("{}{id}", spec::BLOCK))))
                .filter(|target| self.fields.contains_key(&(hit.page, target.clone())));
            let target = block_key.as_ref().unwrap_or(key);
            if let Some(row) = self.fields.get(&(hit.page, target.clone())) {
                found.field(&self.pages[row.at], row, target, rank, line.hidden.as_ref().map(|origin| (origin, hit)), self.lang);
            }
        } else if let Some(plugin) = &hit.plugin {
            if hit.page == PLUGINS && let Some(&at) = self.plugins.get(plugin) {
                found.page(at, &self.pages[at], rank, self.parents.get(&at).cloned().unwrap_or_default());
            }
        } else if let Some(destinations) = self.sources.get(hit.page) {
            for &at in destinations {
                found.page(at, &self.pages[at], rank, SharedString::default());
            }
        }
    }

    fn nicknamed(&self, text: &str, found: &mut Matches) {
        for target in nicknames::targets(text) {
            match target.split_once('|') {
                Some((_, key)) => {
                    if let Some(((_, key), row)) = self.fields.iter().find(|((_, field), _)| field.as_ref() == key) {
                        found.field(&self.pages[row.at], row, key, 2, None, self.lang);
                    } else if let Some(line) = self.lines.iter().find(|line| line.hidden.as_ref().is_some_and(|hidden| hidden.key == key)) {
                        self.lead(line, 2, found);
                    }
                }
                None => {
                    if let Some(at) = self.pages.iter().position(|page| page.id == target) {
                        found.page(at, &self.pages[at], 2, SharedString::default());
                    }
                }
            }
        }
    }
}

pub(in crate::fresh) fn good_of(id: &str) -> Option<&str> {
    super::field_of(id)?.strip_prefix(GOOD).filter(|_| super::page_of(id) == old::MARKET)
}

impl Offered {
    fn new(at: usize, good: &Good, lang: Lang, spells: &Spells) -> Self {
        let (title, summary, label) = (&good.title, &good.summary, Word::runtime(good.runtime));
        Self {
            at,
            id: format!("{}|{GOOD}{}", old::MARKET, good.id).into(),
            title: spec::said(title, lang),
            hint: spec::said(summary, lang),
            text: Text::new(&title.zh, &title.en, &[
                &summary.zh, &summary.en, &good.id, &good.publisher, label.text(Lang::Zh), label.text(Lang::En),
            ], spells),
        }
    }
}

#[cfg(test)]
mod tests;
