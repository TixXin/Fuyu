use std::{cell::RefCell, collections::HashMap};

use app_kit::{
    Keys, Lang,
    form::{Control, Field, Section},
};
use fuyu_api::SettingKind;
use gpui::SharedString;
use pinyin_pro::{
    options::{PinyinOptions, PinyinOutput, ToneType, TypeMode, VMode},
    pinyin,
};

use super::conditions;
use crate::{
    Card, Good, Word, commands,
    pages::{self, CHANGED, MARKET, Now, PLUGINS, Page, TROUBLE},
    phones,
    spec::{self, said},
    trouble::BLOCKS,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub page: &'static str,
    pub field: Option<SharedString>,
    pub plugin: Option<String>,
    pub title: SharedString,
    pub help: SharedString,
    pub toggle: Option<bool>,
}

pub(crate) const MOST: usize = 80;
pub(crate) const CACHE_LIMIT: usize = 2048;
pub(crate) type Ranked = (u8, Hit, Option<Hidden>);

pub(crate) fn cached<'a>(cache: &'a mut HashMap<String, String>, key: &str, make: impl FnOnce() -> String) -> &'a str {
    if !cache.contains_key(key) {
        if cache.len() >= CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(key.to_owned(), make());
    }
    cache.get(key).map_or("", String::as_str)
}

pub(crate) struct Hidden {
    pub key: SharedString,
    pub section: SharedString,
}

pub(crate) struct Query<'a> {
    words: Vec<String>,
    exact: String,
    initials: &'a mut HashMap<String, String>,
    pub(super) indexed: bool,
}

fn spell(title: &str) -> String {
    let options = PinyinOptions {
        tone_type: ToneType::None,
        type_mode: TypeMode::Array,
        remove_non_zh: true,
        v: VMode::V,
        ..PinyinOptions::default()
    };
    let PinyinOutput::Arr(syllables) = pinyin(title, options) else {
        return String::new();
    };
    let initials: String = syllables.iter().filter_map(|syllable| syllable.chars().next()).collect();
    format!("{initials} {}", syllables.join(" ").to_lowercase())
}

fn is_spelled(spelling: &str, word: &str) -> bool {
    let whole = spelling.split_once(' ').map_or("", |(_, whole)| whole);
    word.len() >= 3 && std::iter::once(0).chain(whole.match_indices(' ').map(|(at, _)| at + 1)).any(|at| whole[at..].replace(' ', "").starts_with(word))
}

pub(crate) fn sound(title: &str) -> String {
    let options = PinyinOptions { tone_type: ToneType::None, type_mode: TypeMode::Array, v: VMode::V, ..PinyinOptions::default() };
    match pinyin(title, options) {
        PinyinOutput::Arr(syllables) => syllables.concat().to_lowercase(),
        _ => title.to_lowercase(),
    }
}

pub(crate) fn sounds_like(title: &str, word: &str) -> bool {
    thread_local! {
        static SPELLED: RefCell<HashMap<String, String>> = RefCell::default();
    }
    if word.len() < 2 || title.is_ascii() || !word.bytes().all(|byte| byte.is_ascii_lowercase()) {
        return false;
    }
    SPELLED.with_borrow_mut(|spelled| {
        let spelling = cached(spelled, title, || spell(title));
        spelling.split(' ').next().is_some_and(|initials| initials.contains(word)) || is_spelled(spelling, word)
    })
}

fn is_old_id(text: &str) -> bool {
    text.is_ascii() && !text.contains(' ') && text.starts_with(|first: char| first.is_ascii_lowercase()) && text.contains(|one: char| one.is_ascii_uppercase())
}

impl<'a> Query<'a> {
    pub(crate) fn new(text: &str, initials: &'a mut HashMap<String, String>, indexed: bool) -> Option<Self> {
        let exact = text.trim().to_lowercase();
        (!exact.is_empty()).then(|| Self {
            words: exact.split_whitespace().map(str::to_owned).collect(),
            exact,
            initials,
            indexed,
        })
    }

    pub(crate) fn rank(&mut self, zh: &str, en: &str, other: &[&str]) -> Option<u8> {
        let (zh, en) = (zh.to_lowercase(), en.to_lowercase());
        if self.exact == zh || self.exact == en {
            return Some(0);
        }
        let mut rank = 1;
        for word in &self.words {
            if zh.contains(word) || en.contains(word) {
                continue;
            }
            if word.len() >= 2 && word.bytes().all(|byte| byte.is_ascii_lowercase()) && !zh.is_ascii() {
                let spelling = cached(self.initials, &zh, || spell(&zh));
                if spelling.split(' ').next().is_some_and(|initials| initials.contains(word)) {
                    continue;
                }
                if is_spelled(spelling, word) {
                    rank = 2;
                    continue;
                }
            }
            if !other.iter().any(|text| if is_old_id(text) { text.to_lowercase() == *word } else { text.to_lowercase().contains(word) }) {
                return None;
            }
            rank = 2;
        }
        Some(rank)
    }
}

enum Listing<'a> {
    Installed(&'a Card),
    Catalog(&'a Good),
}

fn plugin(query: &mut Query, lang: Lang, listing: Listing) -> Option<Ranked> {
    let (page, id, runtime, title, summary, publisher) = match listing {
        Listing::Installed(card) => (PLUGINS, &card.plugin, card.runtime, &card.title, &card.summary, ""),
        Listing::Catalog(good) => (MARKET, &good.id, good.runtime, &good.title, &good.summary, good.publisher.as_str()),
    };
    let label = Word::runtime(runtime);
    let rank = query.rank(&title.zh, &title.en, &[
        &summary.zh, &summary.en, id, publisher, label.text(Lang::Zh), label.text(Lang::En),
    ])?;
    Some((rank, Hit {
        page,
        field: None,
        plugin: Some(id.to_owned()),
        title: said(title, lang),
        help: format!("{} · {}", label.text(lang), said(summary, lang)).into(),
        toggle: None,
    }, None))
}

fn blocks(query: &mut Query, lang: Lang) -> Vec<Ranked> {
    BLOCKS.iter().filter_map(|(title, help)| {
        let [zh, en] = [Lang::Zh, Lang::En].map(|lang| (title.text(lang), help.text(lang)));
        let rank = query.rank(zh.0, en.0, &[zh.1, en.1])?;
        Some((rank, Hit {
            page: TROUBLE,
            field: None,
            plugin: None,
            title: title.shared(lang),
            help: help.shared(lang),
            toggle: None,
        }, None))
    }).collect()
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

fn caption(field: &Field) -> SharedString {
    if !field.blocked.is_empty() {
        return field.blocked.clone();
    }
    match &field.control {
        Control::Choice { value, .. } | Control::Select { value, .. } => {
            options(field).iter().find(|opt| opt.id == *value)
                .map_or_else(|| field.help.clone(), |opt| opt.label.clone())
        }
        Control::Number { value, .. } => value.to_string().into(),
        Control::Slider { value, unit, .. } => format!("{value}{unit}").into(),
        Control::Shortcut { value, .. } if !value.is_empty() => Keys::system_wide(value).shown(),
        _ => field.help.clone(),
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

fn fields(page: &'static Page, query: &mut Query, now: &Now) -> Vec<Ranked> {
    let other = Now {
        lang: match now.lang {
            Lang::Zh => Lang::En,
            Lang::En => Lang::Zh,
        },
        ..*now
    };
    let sections = page.sections(now);
    let mut hits = conditions::island(query, page, &sections, now);
    hits.extend(conditions::additional(query, page, &sections, now));
    let other = page.sections(&other);
    let keyed = query.indexed.then(|| translations(&other));
    for (i, section) in sections.iter().enumerate() {
        for (j, field) in section.fields.iter().enumerate() {
            if !searchable(field) || query.indexed && matches!(field.control, Control::Credential { .. }) {
                continue;
            }
            let (same, twin) = if let Some(keyed) = &keyed {
                keyed.get(&field.key).copied().unwrap_or((section, field))
            } else {
                let Some(same) = other.get(i) else { continue };
                let Some(twin) = same.fields.get(j) else { continue };
                (same, twin)
            };
            let mut texts: Vec<&str> = vec![&field.key, &section.title, &same.title];
            if !query.indexed || !field.key.starts_with("desktop/click_through/") {
                texts.extend([field.help.as_ref(), twin.help.as_ref()]);
            }
            let mut dynamic = page.id == pages::PROVIDERS;
            let mut plugin = None;
            if page.id == PLUGINS && let Some((id, key)) = spec::parts(&field.key) {
                let entry = now.facts.entries.iter().find(|entry| entry.plugin == id);
                let setting = entry.and_then(|entry| entry.settings.iter().find(|item| item.key == key));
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
            if !query.indexed || !dynamic {
                texts.extend(options(field).iter().chain(options(twin)).map(|opt| opt.label.as_ref()));
            }
            if let Some((id, command)) = commands::parts(&field.key) {
                texts.extend([id, command]);
            }
            let mut exact_shortcut = false;
            let shown;
            if let Control::Shortcut { value, .. } = &field.control {
                shown = Keys::system_wide(value).shown();
                exact_shortcut = query.indexed && (query.exact == value.to_lowercase() || query.exact == shown.to_lowercase());
                texts.extend([value.as_ref(), shown.as_ref()]);
            }
            let (zh, en) = if now.lang == Lang::Zh { (field, twin) } else { (twin, field) };
            if let Some(rank) = query.rank(&zh.title, &en.title, &texts) {
                let rank = if exact_shortcut { 0 } else { rank };
                let toggle = match field.control {
                    Control::Toggle(on) if !query.indexed && field.blocked.is_empty() && field.key != "tray/visible" => Some(on),
                    _ => None,
                };
                let help = if query.indexed {
                    SharedString::default()
                } else if plugin.is_some() && !section.title.is_empty() {
                    let help = caption(field);
                    if help.is_empty() { section.title.clone() } else { format!("{} · {help}", section.title).into() }
                } else {
                    caption(field)
                };
                hits.push((rank, Hit {
                    page: page.id,
                    field: Some(field.key.clone()),
                    plugin,
                    title: field.title.clone(),
                    help,
                    toggle,
                }, None));
            }
        }
    }
    hits
}

pub(crate) fn candidates<'a>(query: &'a mut Query<'_>, now: &'a Now) -> impl Iterator<Item = Vec<Ranked>> + 'a {
    pages::all().filter_map(move |page| {
        if !page.is_listed(now.facts) || query.indexed && matches!(page.id, MARKET | CHANGED) {
            return None;
        }
        let mut hits = Vec::new();
        let (zh, en) = (page.title(Lang::Zh), page.title(Lang::En));
        let (group_zh, group_en) = (page.group().title(Lang::Zh), page.group().title(Lang::En));
        let mut words = vec![page.id, group_zh.as_ref(), group_en.as_ref()];
        words.extend_from_slice(page.aliases());
        if let Some(rank) = query.rank(&zh, &en, &words) {
            hits.push((rank, Hit {
                page: page.id,
                field: None,
                plugin: None,
                title: page.title(now.lang),
                help: page.group().title(now.lang),
                toggle: None,
            }, None));
        }
        match page.id {
            PLUGINS => {
                hits.extend(now.facts.cards.iter().filter_map(|card| {
                    plugin(query, now.lang, Listing::Installed(card))
                }));
                hits.extend(fields(page, query, now));
                hits.extend(conditions::plugins(query, now));
            }
            MARKET => {
                for good in now.facts.shop.iter().flat_map(|shop| &shop.goods) {
                    hits.extend(plugin(query, now.lang, Listing::Catalog(good)));
                }
            }
            CHANGED => {}
            TROUBLE => hits.extend(blocks(query, now.lang)),
            _ => hits.extend(fields(page, query, now)),
        }
        Some(hits)
    })
}

#[cfg(test)]
mod spelling {
    use super::*;

    #[test]
    fn a_name_is_found_by_its_first_letters_or_by_whole_syllables() {
        let mut initials = HashMap::new();
        let mut rank = |text: &str| Query::new(text, &mut initials, true).unwrap().rank("计算器", "Calculator", &[]);
        assert_eq!(rank("计算器"), Some(0));
        assert_eq!(rank("jsq"), Some(1));
        assert_eq!(rank("jisuan"), Some(2));
        assert_eq!(rank("suanqi"), Some(2));
        assert_eq!(rank("uan"), None);
        assert_eq!(rank("ji"), None);
        assert!(sounds_like("过滤", "guolv"));
        assert!(sounds_like("计算器", "jsq") && sounds_like("计算器", "jisuan"));
        assert!(!sounds_like("计算器", "ji") && !sounds_like("Calculator", "cal"));
    }

    #[test]
    fn spelling_cache_stays_within_limit() {
        let mut cache = HashMap::new();
        for index in 0..(CACHE_LIMIT + 100) {
            let key = format!("词条{index}");
            assert_eq!(cached(&mut cache, &key, || format!("v{index}")), format!("v{index}"));
            assert!(cache.len() <= CACHE_LIMIT);
        }
        assert!(cache.len() <= CACHE_LIMIT);
    }
}
