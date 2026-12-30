use std::collections::HashMap;

use app_kit::{
    Keys, Lang,
    form::{Control, Field, Section},
};
use fuyu_api::SettingKind;
use gpui::SharedString;

use super::{conditions, text::{Query, Spells, Text}};
use crate::{
    Card, Entry, Word, commands,
    pages::{self, CHANGED, MARKET, Now, PLUGINS, Page, TROUBLE},
    phones,
    spec::{self, said},
    trouble::BLOCKS,
};

pub(crate) struct Hit {
    pub page: &'static str,
    pub field: Option<SharedString>,
    pub plugin: Option<String>,
    pub title: SharedString,
    pub help: SharedString,
}

pub(crate) struct Hidden {
    pub key: SharedString,
    pub section: SharedString,
}

pub(crate) struct Line {
    pub text: Text,
    pub hit: Hit,
    pub hidden: Option<Hidden>,
    keys: Vec<String>,
}

pub(crate) const MOST: usize = 80;
pub(crate) const CACHE_LIMIT: usize = 2048;

pub(crate) fn cached<'a>(cache: &'a mut HashMap<String, String>, key: &str, make: impl FnOnce() -> String) -> &'a str {
    if !cache.contains_key(key) {
        if cache.len() >= CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(key.to_owned(), make());
    }
    cache.get(key).map_or("", String::as_str)
}

impl Line {
    pub(super) fn new(text: Text, hit: Hit, hidden: Option<Hidden>) -> Self {
        Self { text, hit, hidden, keys: Vec::new() }
    }

    pub(crate) fn weigh(&self, query: &Query, loosely: bool) -> Option<u8> {
        if self.keys.iter().any(|key| query.is(key)) {
            return Some(0);
        }
        if loosely { query.weigh_loosely(&self.text) } else { query.weigh(&self.text) }
    }
}

fn plugin(card: &Card, lang: Lang, spells: &Spells) -> Line {
    let label = Word::runtime(card.runtime);
    let (title, summary) = (&card.title, &card.summary);
    let text = Text::new(&title.zh, &title.en, &[
        &summary.zh, &summary.en, &card.plugin, label.text(Lang::Zh), label.text(Lang::En),
    ], spells);
    Line::new(text, Hit {
        page: PLUGINS,
        field: None,
        plugin: Some(card.plugin.clone()),
        title: said(title, lang),
        help: SharedString::default(),
    }, None)
}

fn blocks(lang: Lang, spells: &Spells) -> impl Iterator<Item = Line> {
    BLOCKS.iter().map(move |(title, help)| {
        let text = Text::new(title.text(Lang::Zh), title.text(Lang::En), &[help.text(Lang::Zh), help.text(Lang::En)], spells);
        Line::new(text, Hit {
            page: TROUBLE,
            field: None,
            plugin: None,
            title: title.shared(lang),
            help: help.shared(lang),
        }, None)
    })
}

fn options(field: &Field) -> &[app_kit::Opt] {
    if matches!(field.key.as_ref(), "island/layout.pages" | "island/fixed_page" | "look/font") {
        return &[];
    }
    match &field.control {
        Control::Choice { options, .. } | Control::Select { options, .. }
        | Control::Multi { options, .. } | Control::Switches { options, .. } => options,
        _ => &[],
    }
}

pub(crate) fn searchable(field: &Field) -> bool {
    !matches!(field.control, Control::Secret { .. })
        && !field.key.starts_with(phones::PREFIX)
        && !field.key.starts_with("island/scenes.apps.")
        && field.key != "update-trouble"
}

pub(super) fn translations(sections: &[Section]) -> HashMap<&SharedString, (&Section, &Field)> {
    sections.iter().flat_map(|section| {
        section.fields.iter().map(move |field| (&field.key, (section, field)))
    }).collect()
}

fn fields(page: &'static Page, now: &Now, spells: &Spells) -> Vec<Line> {
    let other = Now {
        lang: match now.lang {
            Lang::Zh => Lang::En,
            Lang::En => Lang::Zh,
        },
        ..*now
    };
    let sections = page.sections(now);
    let mut lines = conditions::island(page, &sections, now, spells);
    lines.extend(conditions::additional(page, &sections, now, spells));
    let other = page.sections(&other);
    let keyed = translations(&other);
    let entries: HashMap<&str, &Entry> = if page.id == PLUGINS { now.facts.entries.iter().map(|entry| (entry.plugin.as_str(), entry)).collect() } else { HashMap::new() };
    for section in &sections {
        for field in &section.fields {
            if !searchable(field) || matches!(field.control, Control::Credential { .. }) {
                continue;
            }
            let (same, twin) = keyed.get(&field.key).copied().unwrap_or((section, field));
            let mut texts: Vec<&str> = vec![&field.key, &section.title, &same.title];
            if !field.key.starts_with("desktop/click_through/") {
                texts.extend([field.help.as_ref(), twin.help.as_ref()]);
            }
            let mut dynamic = page.id == pages::PROVIDERS;
            let mut plugin = None;
            if page.id == PLUGINS && let Some((id, key)) = spec::parts(&field.key) {
                let setting = entries.get(id).and_then(|entry| entry.settings.iter().find(|item| item.key == key));
                if setting.is_some_and(|item| item.kind == SettingKind::Password) {
                    continue;
                }
                dynamic = setting.is_some_and(|item| item.extra.contains_key("options_from"));
                plugin = Some(id.to_owned());
                texts.push(id);
                if let Some(card) = now.facts.card(id) {
                    let label = Word::runtime(card.runtime);
                    texts.extend([label.text(Lang::Zh), label.text(Lang::En)]);
                }
            }
            if !dynamic {
                texts.extend(options(field).iter().chain(options(twin)).map(|opt| opt.label.as_ref()));
            }
            if let Some((id, command)) = commands::parts(&field.key) {
                texts.extend([id, command]);
            }
            let shown;
            let mut keys = Vec::new();
            if let Control::Shortcut { value, .. } = &field.control && !value.is_empty() {
                shown = Keys::system_wide(value).shown();
                keys = vec![value.to_lowercase(), shown.to_lowercase()];
                texts.extend([value.as_ref(), shown.as_ref()]);
            }
            let (zh, en) = if now.lang == Lang::Zh { (field, twin) } else { (twin, field) };
            let hit = Hit {
                page: page.id,
                field: Some(field.key.clone()),
                plugin,
                title: field.title.clone(),
                help: SharedString::default(),
            };
            lines.push(Line { text: Text::new(&zh.title, &en.title, &texts, spells), hit, hidden: None, keys });
        }
    }
    lines
}

pub(crate) fn lines(now: &Now, spells: &Spells) -> Vec<Line> {
    let mut lines = Vec::new();
    for page in pages::all().filter(|page| page.is_listed(now.facts) && !matches!(page.id, MARKET | CHANGED)) {
        let (group_zh, group_en) = (page.group().title(Lang::Zh), page.group().title(Lang::En));
        let mut words = vec![page.id, group_zh.as_ref(), group_en.as_ref()];
        words.extend_from_slice(page.aliases());
        lines.push(Line::new(Text::new(&page.title(Lang::Zh), &page.title(Lang::En), &words, spells), Hit {
            page: page.id,
            field: None,
            plugin: None,
            title: page.title(now.lang),
            help: page.group().title(now.lang),
        }, None));
        match page.id {
            PLUGINS => {
                lines.extend(now.facts.cards.iter().map(|card| plugin(card, now.lang, spells)));
                lines.extend(fields(page, now, spells));
                lines.extend(conditions::plugins(now, spells));
            }
            TROUBLE => lines.extend(blocks(now.lang, spells)),
            _ => lines.extend(fields(page, now, spells)),
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_cache_stays_within_limit() {
        let mut cache = HashMap::new();
        for index in 0..(CACHE_LIMIT + 100) {
            let key = format!("词条{index}");
            assert_eq!(cached(&mut cache, &key, || format!("v{index}")), format!("v{index}"));
            assert!(cache.len() <= CACHE_LIMIT);
        }
    }
}
