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

use super::{ABOUT, INSIDE, SettingsLayout, category, item, listed, plugin_of, plugin_page};
use crate::{
    Facts, Word,
    fresh::{appearance, known::Known},
    pages::{self as old, PLUGINS},
    spec,
    window::hits,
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
    parents: HashMap<usize, SharedString>,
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

fn path(pages: &[NavItem], page: &NavItem) -> SharedString {
    INSIDE.iter().find(|(_, inner)| inner.0 == page.id.as_ref())
        .and_then(|(above, _)| pages.iter().find(|page| page.id.as_ref() == *above))
        .map_or_else(|| page.label.clone(), |above| format!("{} › {}", above.label, page.label).into())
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

    fn finish(self, pages: &[NavItem]) -> Vec<NavSection> {
        let mut items: Vec<_> = self.items.into_iter().collect();
        items.sort_by_key(|&(at, _)| {
            let above = INSIDE.iter().find(|(_, inner)| inner.0 == pages[at].id.as_ref()).map(|(above, _)| above);
            (above.and_then(|above| pages.iter().position(|page| page.id == *above)).unwrap_or(at), at)
        });
        items.into_iter().map(|(at, items)| {
            let page = &pages[at];
            let mut section = NavSection::new(items).titled(path(pages, page));
            section.icon = page.icon.clone();
            section
        }).collect()
    }
}

fn plugin_pages(facts: &Facts, lang: Lang) -> BTreeMap<&str, (&'static str, NavItem)> {
    let mut pages = BTreeMap::new();
    for card in &facts.cards {
        let page = NavItem::new(plugin_page(&card.plugin), spec::said(&card.title, lang))
            .icon(card.icon.clone().unwrap_or_else(|| "puzzle".into()));
        pages.entry(card.plugin.as_str()).or_insert((category(Some(card)), page));
    }
    for entry in &facts.entries {
        pages.entry(&entry.plugin).or_insert_with(|| {
            let page = NavItem::new(plugin_page(&entry.plugin), spec::said(&entry.title, lang));
            (category(None), page.icon("puzzle"))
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

    fn finish(self, pages: &[NavItem], redirects: &mut HashMap<SharedString, SharedString>) -> Vec<NavSection> {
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
                let mut section = NavSection::default().titled(path(pages, page));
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
        let plugins = plugin_pages(now.facts, lang);
        let menu = layout.menu.iter().chain(&layout.more).filter_map(|id| listed(id));
        for page @ (id, _, word, sources) in menu.chain([ABOUT]).chain(INSIDE.into_iter().map(|(_, page)| page)) {
            let at = index.pages.len();
            index.pages.push(item(page, lang, layout));
            let names = [Lang::Zh, Lang::En].map(|lang| layout.label(id, word, lang));
            index.names.push((at, names));
            if id == super::OPEN_PANEL && let Some(look) = old::find(old::LOOK) {
                for mut section in look.sections(&now) {
                    section.fields.retain(|field| super::is_corner(&field.key));
                    index.rows(old::LOOK, at, section, &mut changes);
                }
            }
            for source in sources.iter().filter_map(|id| old::find(id)) {
                if !source.is_listed(now.facts) {
                    continue;
                }
                index.sources.entry(source.id).or_default().push(at);
                if id == old::LOOK {
                    if source.id == old::LOOK {
                        let sections = [Lang::Zh, Lang::En].map(|lang| known.look.index_sections(lang));
                        index.ordinary_rows(source.id, at, sections, lang, &mut changes);
                    }
                    continue;
                }
                if source.id == PLUGINS {
                    for (&plugin, (parent, page)) in &plugins {
                        if *parent == id && !plugin.is_empty() && !plugin.contains('|') {
                            index.plugins.insert(plugin.to_owned(), index.pages.len());
                            index.parents.insert(index.pages.len(), index.pages[at].label.clone());
                            index.pages.push(page.clone());
                        }
                    }
                    continue;
                }
                if let Some(sections) = ordinary::sections(source.id, known) {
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
                    let paging = Section { title: section.title.clone(), fields: section.fields.extract_if(.., |field| super::is_paging(&field.key)).collect(), ..Section::default() };
                    if let Some(behavior) = index.pages.iter().position(|page| page.id == super::BEHAVIOR) {
                        index.rows(source.id, behavior, paging, &mut changes);
                    }
                    index.rows(source.id, at, section, &mut changes);
                }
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
        let changes = changes.finish(&index.pages);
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
                let apart = facts.card(id).and_then(|card| facts.told_apart(card, |_| true, lang)).unwrap_or_else(|| id.to_owned().into());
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
            let mut section = NavSection::new([NavItem::new(format!("{}|{key}", page.id), row.title.clone())]).titled(path(&self.pages, page));
            section.icon = page.icon.clone();
            Some(section)
        }).collect()
    }

    pub(in crate::fresh) fn usual(&self, id: &str) -> Vec<(SharedString, [Value; 2])> {
        let one = [SharedString::from(id.to_owned())];
        let ids = self.together.get(id).map_or(&one[..], Vec::as_slice);
        ids.iter().filter_map(|id| {
            Some((super::field_of(id)?.to_owned().into(), self.values.get(id)?.clone()))
        }).collect()
    }

    pub(in crate::fresh) fn turn(&self, id: &str) -> Option<&SharedString> {
        self.turns.get(id)
    }

    pub(in crate::fresh) fn can_restore(&self, id: &str) -> bool {
        self.together.contains_key(id) || self.values.contains_key(id)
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
        found.finish(&self.pages, &mut self.redirects)
    }
}

#[cfg(test)]
mod tests {
    use app_kernel::Status;
    use fuyu_api::{PluginRuntime, SettingKind};
    use serde_json::json;

    use super::*;
    use crate::tests::{entry, setting, source::{card, command, offer}, words};

    fn results(known: &Known, lang: Lang, text: &str) -> Vec<NavItem> {
        let mut index = Index::read(known, lang, &SettingsLayout::default()).0;
        index.search(text, known, lang).into_iter().flat_map(|group| group.items).collect()
    }

    #[test]
    fn titles_and_system_fields_win_even_after_rearranging_the_menu() {
        let known = Known::default();
        for lang in [Lang::Zh, Lang::En] {
            let mut layout = SettingsLayout::default();
            let mut index = Index::read(&known, lang, &layout).0;
            for (query, first) in [
                (" behavior ", "behavior"), ("行为", "behavior"), ("behaviorMotion", "motion"),
                ("界面语言", "general|language"), ("App language", "general|language"),
                ("显示浮屿", "general|show-island"), ("Show Fuyu", "general|show-island"),
            ] {
                assert_eq!(index.search(query, &known, lang)[0].items[0].id, first, "{query}");
            }
            let mut file: serde_json::Value = serde_json::from_slice(include_bytes!("../../../live.json")).unwrap();
            file["labels"]["home"] = json!(["语言", "Language"]);
            layout = SettingsLayout::parse(&serde_json::to_vec(&file).unwrap()).unwrap();
            let mut index = Index::read(&known, lang, &layout).0;
            for query in ["语言", "language"] {
                let groups = index.search(query, &known, lang);
                assert_eq!(groups[0].items[0].id, "general|language");
                assert!(groups.iter().flat_map(|group| &group.items).any(|row| row.id == "home"));
            }
        }
    }

    #[test]
    fn exact_fields_survive_the_limit_and_duplicate_routes_only_count_once() {
        let mut known = Known::default();
        for i in 0..60 {
            let id = format!("sample/{i}");
            let mut plugin = card(&id, Status::Running);
            plugin.title = words("语言", "Language");
            let mut field = setting("locale", SettingKind::Toggle, json!(false));
            field.title = plugin.title.clone();
            known.facts.entries.push(entry(&id, vec![field]));
            known.facts.cards.push(plugin);
        }
        for (lang, query) in [(Lang::Zh, "language"), (Lang::En, "语言")] {
            let rows = results(&known, lang, query);
            assert_eq!(rows[0].id, "general|language");
            assert_eq!(rows.len(), 80);
            assert_eq!(rows.iter().map(|row| &row.id).collect::<HashSet<_>>().len(), 80);
            assert!(rows.iter().any(|row| row.id == "plugin:sample/59|sample/59 locale"));
        }
    }

    #[test]
    fn translated_blocks_follow_the_owner_and_fall_back_when_the_target_disappears() {
        let mut known = Known::default();
        for (id, owner, title) in [
            ("cloud", words("云", "Zen"), words("云端归档", "Cloud archive")),
            ("star", words("星", "Atlas"), words("本地备份", "Local backup")),
        ] {
            let mut source = entry(id, vec![]);
            source.title = owner;
            source.values.blocks.push(serde_json::from_value(json!({
                "id": "same", "kind": "note", "title": title, "target": "shared"
            })).unwrap());
            known.facts.entries.push(source);
        }
        known.facts.entries.push(entry("shared", vec![]));
        for (lang, query) in [(Lang::Zh, "Cloud archive"), (Lang::En, "云端归档")] {
            let rows = results(&known, lang, query);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].id, "plugin:shared|cloud block same");
        }
        known.facts.entries.pop();
        assert_eq!(results(&known, Lang::Zh, "Cloud archive")[0].id, "plugin:cloud|cloud block same");
    }

    #[test]
    fn two_matches_can_point_to_one_switch_and_two_identical_titles_keep_their_context() {
        let mut known = Known::default();
        let mut settings = vec![setting("power", SettingKind::Toggle, json!(false))];
        for key in ["copies", "photos"] {
            let mut child = setting(key, SettingKind::Toggle, json!(false));
            child.title = words(&format!("归档{key}"), &format!("Archive {key}"));
            child.extra.insert("show_if".into(), json!({"key": "power", "is": true}));
            settings.push(child);
        }
        known.facts.entries.push(entry("sample", settings));
        known.facts.pages.push(offer("clipboard"));
        for lang in [Lang::Zh, Lang::En] {
            let mut index = Index::read(&known, lang, &SettingsLayout::default()).0;
            let groups = index.search("archive", &known, lang);
            let children = &groups[0].items;
            assert_eq!(children.len(), 2);
            assert_ne!(children[0].id, children[1].id);
            for row in children {
                assert_eq!(index.target(&row.id), Some("sample power"));
                assert!(row.label.contains("power"));
            }
            let rows = results(&known, lang, "clipboard");
            assert_eq!(rows.len(), 2);
            assert_ne!(rows[0].label, rows[1].label);
        }
    }

    #[test]
    fn match_static_metadata_and_shortcuts_without_searching_private_values() {
        let mut known = Known::default();
        let mut plugin = card("sample", Status::Running);
        plugin.runtime = PluginRuntime::Node;
        known.facts.cards.push(plugin);
        let mut dynamic = setting("device", SettingKind::Choice, json!("private-value"));
        dynamic.options = vec![json!({"value": "private-value", "zh": "private-label", "en": "private-label"})];
        dynamic.extra.insert("options_from".into(), json!("devices"));
        known.facts.entries.push(entry("sample", vec![
            dynamic, setting("private-field", SettingKind::Password, json!(null)),
            setting("folder", SettingKind::Folder, json!("private-path")),
        ]));
        known.facts.commands.push(command("launch", "Ctrl+Shift+W"));
        known.facts.commands.push(command("send", "Cmd+K"));
        assert!(results(&known, Lang::Zh, "private-").is_empty());
        assert_eq!(results(&known, Lang::En, "node device")[0].id, "plugin:sample|sample device");
        assert!(results(&known, Lang::Zh, "rust device").is_empty());
        assert_eq!(results(&known, Lang::Zh, "Ctrl+Shift+W")[0].id, "shortcuts|command/first launch");
        let displayed = if cfg!(target_os = "macos") { "⌘K" } else { "Win+K" };
        assert_eq!(results(&known, Lang::En, displayed)[0].id, "shortcuts|command/first send");
    }

    #[test]
    fn items_on_the_island_are_one_change_that_restores_each_of_them() {
        use app_shell_core::bar::items::{Placement, Zone};
        let mut known = Known::default();
        for key in ["a#one", "a#two"] {
            known.facts.bar.push(offer(key));
            known.island.bar_items.push(Placement::new(key, Zone::Left));
        }
        let (index, changes) = Index::read(&known, Lang::Zh, &SettingsLayout::default());
        let ids: Vec<_> = changes.iter().flat_map(|group| &group.items).map(|row| row.id.as_ref()).collect();
        assert_eq!(ids, ["home|bar"]);
        assert!(index.can_restore("home|bar"));
        assert_eq!(index.usual("home|bar").len(), 2);
    }

    #[test]
    fn every_field_of_the_old_window_has_a_place_here() {
        let known = Known::default();
        let index = Index::read(&known, Lang::Zh, &SettingsLayout::default()).0;
        let now = known.now(Lang::Zh);
        for page in old::all().filter(|page| ![old::GENERAL, old::NOTICES, PLUGINS].contains(&page.id)) {
            for field in page.sections(&now).into_iter().flat_map(|section| section.fields).filter(searchable) {
                assert!(index.fields.keys().any(|(_, key)| *key == field.key), "{} on {}", field.key, page.id);
            }
        }
    }
}
