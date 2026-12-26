use std::collections::HashMap;

use app_kit::{
    Keys, Lang,
    form::{Control, Field},
};
use fuyu_api::SettingKind;
use gpui::SharedString;
use pinyin_pro::{
    options::{PinyinOptions, PinyinOutput, ToneType, TypeMode},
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

const MOST: usize = 80;
pub(super) type Ranked = (u8, Hit);

pub(super) struct Query<'a> {
    words: Vec<String>,
    exact: String,
    initials: &'a mut HashMap<String, String>,
}

fn spell(title: &str) -> String {
    let options = PinyinOptions {
        tone_type: ToneType::None,
        type_mode: TypeMode::Array,
        remove_non_zh: true,
        ..PinyinOptions::default()
    };
    let PinyinOutput::Arr(syllables) = pinyin(title, options) else {
        return String::new();
    };
    syllables.iter().filter_map(|syllable| syllable.chars().next()).collect()
}

impl Query<'_> {
    pub(super) fn rank(&mut self, zh: &str, en: &str, other: &[&str]) -> Option<u8> {
        let (zh, en) = (zh.to_lowercase(), en.to_lowercase());
        if self.exact == zh || self.exact == en {
            return Some(0);
        }
        let mut rank = 1;
        for word in &self.words {
            if zh.contains(word) || en.contains(word) {
                continue;
            }
            if word.len() >= 2 && word.bytes().all(|byte| byte.is_ascii_lowercase())
                && !zh.is_ascii()
                && self.initials.entry(zh.clone()).or_insert_with(|| spell(&zh)).contains(word)
            {
                continue;
            }
            if !other.iter().any(|text| text.to_lowercase().contains(word)) {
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
    }))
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
        }))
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

fn searchable(field: &Field) -> bool {
    !matches!(field.control, Control::Secret { .. })
        && !field.key.starts_with(phones::PREFIX)
        && !field.key.starts_with("island/scenes.apps.")
        && field.key != "update-trouble"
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
    for (section, same) in sections.iter().zip(page.sections(&other)) {
        for (field, twin) in section.fields.iter().zip(&same.fields) {
            if !searchable(field) {
                continue;
            }
            let mut texts: Vec<&str> = vec![
                &field.key, &field.help, &twin.help, &section.title, &same.title,
            ];
            texts.extend(options(field).iter().chain(options(twin)).map(|opt| opt.label.as_ref()));
            let mut plugin = None;
            if page.id == PLUGINS && let Some((id, key)) = spec::parts(&field.key) {
                let entry = now.facts.entries.iter().find(|entry| entry.plugin == id);
                if entry.and_then(|entry| entry.settings.iter().find(|item| item.key == key))
                    .is_some_and(|item| item.kind == SettingKind::Password)
                {
                    continue;
                }
                plugin = Some(id.to_owned());
                texts.push(id);
                if let Some(card) = now.facts.card(id) {
                    let label = Word::runtime(card.runtime);
                    texts.extend([label.text(Lang::Zh), label.text(Lang::En)]);
                }
            }
            if let Some((id, command)) = commands::parts(&field.key) {
                texts.extend([id, command]);
            }
            let shown;
            if let Control::Shortcut { value, .. } = &field.control {
                shown = Keys::system_wide(value).shown();
                texts.extend([value.as_ref(), shown.as_ref()]);
            }
            let (zh, en) = if now.lang == Lang::Zh { (field, twin) } else { (twin, field) };
            if let Some(rank) = query.rank(&zh.title, &en.title, &texts) {
                let toggle = match field.control {
                    Control::Toggle(on) if field.blocked.is_empty() && field.key != "tray/visible" => Some(on),
                    _ => None,
                };
                let help = caption(field);
                let help = if plugin.is_some() && !section.title.is_empty() {
                    if help.is_empty() { section.title.clone() } else { format!("{} · {help}", section.title).into() }
                } else {
                    help
                };
                hits.push((rank, Hit {
                    page: page.id,
                    field: Some(field.key.clone()),
                    plugin,
                    title: field.title.clone(),
                    help,
                    toggle,
                }));
            }
        }
    }
    hits
}

pub fn look(text: &str, now: &Now, initials: &mut HashMap<String, String>) -> Vec<Hit> {
    let exact = text.trim().to_lowercase();
    if exact.is_empty() {
        return Vec::new();
    }
    let mut query = Query {
        words: exact.split_whitespace().map(str::to_owned).collect(),
        exact,
        initials,
    };
    let mut found = Vec::new();
    for page in pages::all().filter(|page| page.is_listed(now.facts)) {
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
            }));
        }
        match page.id {
            PLUGINS => {
                hits.extend(now.facts.cards.iter().filter_map(|card| {
                    plugin(&mut query, now.lang, Listing::Installed(card))
                }));
                hits.extend(fields(page, &mut query, now));
                hits.extend(conditions::plugins(&mut query, now));
            }
            MARKET => {
                for good in now.facts.shop.iter().flat_map(|shop| &shop.goods) {
                    hits.extend(plugin(&mut query, now.lang, Listing::Catalog(good)));
                }
            }
            CHANGED => {}
            TROUBLE => hits.extend(blocks(&mut query, now.lang)),
            _ => hits.extend(fields(page, &mut query, now)),
        }
        hits.sort_by_key(|(rank, _)| *rank);
        if let Some((best, _)) = hits.first() {
            found.push((*best, hits));
        }
    }
    found.sort_by_key(|(best, _)| *best);
    found.into_iter().flat_map(|(_, hits)| hits).take(MOST).map(|(_, hit)| hit).collect()
}
