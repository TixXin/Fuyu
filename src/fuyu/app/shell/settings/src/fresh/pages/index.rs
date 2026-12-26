use std::collections::{BTreeMap, HashMap, HashSet};

use app_kit::{
    Lang,
    form::{Control, Section},
    side_nav::{NavItem, NavSection},
};
use fuyu_api::SettingKind;
use gpui::SharedString;
use serde_json::{Value, json};

use super::{ABOUT, SettingsLayout, category, item, listed, plugin_of, plugin_page};
use crate::{
    Facts, Word,
    fresh::{general, known::Known},
    language, startup,
    pages::{self as old, Now, PLUGINS},
    phones, spec,
    window::hits,
};

#[derive(Default)]
pub(in crate::fresh) struct Index {
    pages: Vec<NavItem>,
    names: Vec<(usize, [String; 2])>,
    sources: HashMap<&'static str, Vec<usize>>,
    plugins: HashMap<String, usize>,
    fields: HashMap<(&'static str, SharedString), usize>,
    general: Vec<(usize, SharedString, SharedString, String)>,
    initials: HashMap<String, String>,
    dynamic_options: bool,
}

#[derive(Default)]
struct Groups {
    items: BTreeMap<usize, Vec<NavItem>>,
    seen: HashSet<SharedString>,
}

impl Groups {
    fn push(&mut self, at: usize, page: &NavItem, key: Option<&str>, label: SharedString) {
        let id = key.map_or_else(|| page.id.clone(), |key| format!("{}|{key}", page.id).into());
        if self.seen.insert(id.clone()) {
            self.items.entry(at).or_default().push(NavItem::new(id, label));
        }
    }

    fn finish(self, pages: &[NavItem]) -> Vec<NavSection> {
        self.items.into_iter().map(|(at, items)| {
            let page = &pages[at];
            let mut section = NavSection::new(items).titled(page.label.clone());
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

fn dynamic(setting: &fuyu_api::Setting) -> bool {
    matches!(setting.kind, SettingKind::Choice | SettingKind::Select | SettingKind::Multi)
        && setting.extra.contains_key("options_from")
}

fn without_dynamic_labels(facts: &Facts) -> Facts {
    let mut entries = facts.entries.clone();
    for entry in &mut entries {
        for setting in entry.settings.iter_mut().filter(|setting| dynamic(setting)) {
            let selected = entry.values.get(&setting.key).unwrap_or(&setting.default);
            let values = match (setting.kind, selected) {
                (SettingKind::Multi, Value::Array(many)) => many.as_slice(),
                _ => std::slice::from_ref(selected),
            };
            setting.options = values.iter().map(|value| json!({"value": value, "zh": "", "en": ""})).collect();
        }
    }
    Facts {
        entries,
        cards: facts.cards.clone(),
        commands: facts.commands.clone(),
        pages: facts.pages.clone(),
        bar: facts.bar.clone(),
        widgets: facts.widgets.clone(),
        deputy: facts.deputy.clone(),
        hooks: facts.hooks.clone(),
        at_login: facts.at_login,
        permissions: facts.permissions.clone(),
        updates: facts.updates.clone(),
        ..Facts::default()
    }
}

impl Index {
    pub(in crate::fresh) fn read(known: &Known, lang: Lang, layout: &SettingsLayout) -> (Self, Vec<NavSection>) {
        let now = known.now(lang);
        let mut index = Self {
            dynamic_options: now.facts.entries.iter().flat_map(|entry| &entry.settings).any(dynamic),
            ..Self::default()
        };
        let mut changes = Groups::default();
        let plugins = plugin_pages(now.facts, lang);
        let menu = layout.menu.iter().chain(&layout.more).filter_map(|id| listed(id));
        for page @ (id, _, word, sources) in menu.chain([ABOUT]) {
            let at = index.pages.len();
            index.pages.push(item(page, lang, layout));
            let names = [Lang::Zh, Lang::En].map(|lang| layout.label(id, word, lang).to_lowercase());
            index.names.push((at, names));
            for source in sources.iter().filter_map(|id| old::find(id)) {
                if !source.is_listed(now.facts) {
                    continue;
                }
                index.sources.entry(source.id).or_default().push(at);
                if source.id == PLUGINS {
                    for (&plugin, (parent, page)) in &plugins {
                        if *parent == id && !plugin.is_empty() && !plugin.contains('|') {
                            index.plugins.insert(plugin.to_owned(), index.pages.len());
                            index.pages.push(page.clone());
                        }
                    }
                    continue;
                }
                let sections = if source.id == old::GENERAL {
                    general::sections(known, lang)
                } else {
                    source.sections(&now)
                };
                for section in sections {
                    index.rows(source.id, at, section, &mut changes);
                }
            }
        }
        for (plugin, section) in spec::sections(&now.facts.entries, lang) {
            if let Some(&at) = index.plugins.get(&plugin) {
                index.rows(PLUGINS, at, section, &mut changes);
            }
        }
        index.distinguish_plugins();
        let changes = changes.finish(&index.pages);
        (index, changes)
    }

    fn distinguish_plugins(&mut self) {
        let mut names = HashSet::new();
        let mut repeated = HashSet::new();
        for page in &self.pages {
            if !names.insert(page.label.clone()) {
                repeated.insert(page.label.clone());
            }
        }
        for page in &mut self.pages {
            if let Some(id) = plugin_of(&page.id) && repeated.contains(&page.label) {
                page.label = format!("{} · {id}", page.label).into();
            }
        }
    }

    fn rows(&mut self, source: &'static str, at: usize, section: Section, changes: &mut Groups) {
        for field in section.fields {
            if field.key.is_empty() || field.key.starts_with(phones::PREFIX)
                || field.key.starts_with("island/scenes.apps.") || field.key == "update-trouble"
                || matches!(field.control, Control::Secret { .. } | Control::Credential { .. })
            {
                continue;
            }
            if source == old::GENERAL {
                let (name, aliases) = match field.key.as_ref() {
                    general::SHOW => (Word::ShowFuyu, "显示岛屿 隐藏岛屿 隐藏浮屿 关闭岛 开启岛 后台运行 托盘 show island hide island hide fuyu visibility island_off tray"),
                    startup::KEY => (Word::AtLogin, "开机自启 自动启动 登录启动 启动应用 login startup launch autostart"),
                    language::KEY => (Word::AppLanguage, "英文"),
                    _ => continue,
                };
                let mut terms = format!("{} {aliases} {} {}", field.key, name.text(Lang::Zh), name.text(Lang::En));
                if field.key != language::KEY {
                    for lang in [Lang::Zh, Lang::En] {
                        terms.push(' ');
                        terms.push_str(Word::StartupDisplay.text(lang));
                    }
                }
                self.general.push((at, field.key.clone(), field.title.clone(), terms.to_lowercase()));
            }
            if field.changed() {
                changes.push(at, &self.pages[at], Some(&field.key), field.title);
            }
            self.fields.insert((source, field.key), at);
        }
    }

    pub(in crate::fresh) fn search(&mut self, query: &str, known: &Known, lang: Lang) -> Vec<NavSection> {
        let query = query.trim();
        if query.is_empty() {
            return Vec::new();
        }
        let lower = query.to_lowercase();
        let mut found = Groups::default();
        for (at, names) in &self.names {
            if lower.split_whitespace().all(|word| names.iter().any(|name| name.contains(word))) {
                let page = &self.pages[*at];
                found.push(*at, page, None, page.label.clone());
            }
        }
        for (at, key, title, terms) in &self.general {
            if lower.split_whitespace().all(|word| terms.contains(word)) {
                found.push(*at, &self.pages[*at], Some(key), title.clone());
            }
        }
        let now = known.now(lang);
        let filtered = self.dynamic_options.then(|| without_dynamic_labels(now.facts));
        let now = Now { facts: filtered.as_ref().unwrap_or(now.facts), ..now };
        for hit in hits::look(query, &now, &mut self.initials) {
            if let Some(key) = hit.field {
                if let Some(&at) = self.fields.get(&(hit.page, key.clone())) {
                    found.push(at, &self.pages[at], Some(&key), hit.title);
                }
            } else if let Some(plugin) = hit.plugin {
                if hit.page == PLUGINS && let Some(&at) = self.plugins.get(&plugin) {
                    found.push(at, &self.pages[at], None, hit.title);
                }
            } else if let Some(destinations) = self.sources.get(hit.page) {
                for &at in destinations {
                    let page = &self.pages[at];
                    found.push(at, page, None, page.label.clone());
                }
            }
        }
        found.finish(&self.pages)
    }
}
