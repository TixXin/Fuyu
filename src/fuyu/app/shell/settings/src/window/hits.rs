use app_kit::{Lang, form::Section};
use gpui::SharedString;

use crate::{
    pages::{self, CHANGED, MARKET, Now, PLUGIN_SETTINGS, PLUGINS, Page, TROUBLE},
    spec::said,
    trouble::BLOCKS,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub page: &'static str,
    pub field: Option<SharedString>,
    pub plugin: Option<String>,
    pub title: SharedString,
    pub help: SharedString,
}

const MOST: usize = 80;

struct Query(Vec<String>);

impl Query {
    fn is_in(&self, texts: &[&str]) -> bool {
        let texts: Vec<String> = texts.iter().map(|text| text.to_lowercase()).collect();
        self.0
            .iter()
            .all(|word| texts.iter().any(|text| text.contains(word)))
    }
}

fn other(lang: Lang) -> Lang {
    match lang {
        Lang::Zh => Lang::En,
        Lang::En => Lang::Zh,
    }
}

fn plugins(query: &Query, now: &Now) -> Vec<(bool, Hit)> {
    let hits = now.facts.cards.iter().filter_map(|card| {
        let (title, about) = (&card.title, &card.summary);
        let by_title = query.is_in(&[&title.zh, &title.en]);
        let texts = [
            &title.zh,
            &title.en,
            &about.zh,
            &about.en,
            card.plugin.as_str(),
        ];
        query.is_in(&texts).then(|| {
            let hit = Hit {
                page: PLUGINS,
                field: None,
                plugin: Some(card.plugin.clone()),
                title: said(title, now.lang),
                help: said(about, now.lang),
            };
            (by_title, hit)
        })
    });
    hits.collect()
}

fn goods(query: &Query, now: &Now) -> Vec<(bool, Hit)> {
    let goods = now.facts.shop.iter().flat_map(|shop| &shop.goods);
    let hits = goods.filter(|good| good.installed.is_none()).filter_map(|good| {
        let (title, about) = (&good.title, &good.summary);
        let texts = [&title.zh, &title.en, &about.zh, &about.en, good.id.as_str()];
        query.is_in(&texts).then(|| {
            let hit = Hit {
                page: MARKET,
                field: None,
                plugin: Some(good.id.clone()),
                title: said(title, now.lang),
                help: said(about, now.lang),
            };
            (query.is_in(&[&title.zh, &title.en]), hit)
        })
    });
    hits.collect()
}

fn blocks(query: &Query, lang: Lang) -> Vec<(bool, Hit)> {
    let hits = BLOCKS.iter().filter_map(|(title, help)| {
        let [zh, en] = [Lang::Zh, Lang::En].map(|lang| (title.text(lang), help.text(lang)));
        query.is_in(&[zh.0, en.0, zh.1, en.1]).then(|| {
            let hit = Hit {
                page: TROUBLE,
                field: None,
                plugin: None,
                title: title.shared(lang),
                help: help.shared(lang),
            };
            (query.is_in(&[zh.0, en.0]), hit)
        })
    });
    hits.collect()
}

fn sections(page: &'static Page, now: &Now) -> Vec<(Option<String>, Section)> {
    if page.id == PLUGIN_SETTINGS {
        let made = pages::by_plugin(now).into_iter();
        return made.map(|(id, section)| (Some(id), section)).collect();
    }
    let made = page.sections(now).into_iter();
    made.map(|section| (None, section)).collect()
}

fn fields(page: &'static Page, query: &Query, now: &Now) -> Vec<(bool, Hit)> {
    let there = Now {
        lang: other(now.lang),
        ..*now
    };
    let mut hits = Vec::new();
    for ((plugin, section), (_, same)) in sections(page, now).iter().zip(sections(page, &there)) {
        for (field, twin) in section.fields.iter().zip(same.fields) {
            let has = |word: &String| {
                field.has(word)
                    || twin.has(word)
                    || section.title.to_lowercase().contains(word)
                    || same.title.to_lowercase().contains(word)
            };
            if query.0.iter().all(has) {
                let hit = Hit {
                    page: page.id,
                    field: Some(field.key.clone()),
                    plugin: plugin.clone(),
                    title: field.title.clone(),
                    help: field.help.clone(),
                };
                hits.push((query.is_in(&[&field.title, &twin.title]), hit));
            }
        }
    }
    hits
}

pub fn look(query: &str, now: &Now) -> Vec<Hit> {
    let lower = query.to_lowercase();
    let query = Query(lower.split_whitespace().map(str::to_owned).collect());
    if query.0.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(bool, Vec<Hit>)> = Vec::new();
    for page in pages::all().filter(|page| page.is_listed(now.facts)) {
        let mut hits = Vec::new();
        if query.is_in(&[&page.title(Lang::Zh), &page.title(Lang::En)]) {
            let hit = Hit {
                page: page.id,
                field: None,
                plugin: None,
                title: page.title(now.lang),
                help: page.help(now.lang),
            };
            hits.push((true, hit));
        }
        match page.id {
            PLUGINS => hits.extend(plugins(&query, now)),
            MARKET => hits.extend(goods(&query, now)),
            CHANGED => {}
            TROUBLE => hits.extend(blocks(&query, now.lang)),
            _ => hits.extend(fields(page, &query, now)),
        }
        hits.sort_by_key(|(by_title, _)| !by_title);
        if let Some((best, _)) = hits.first() {
            found.push((*best, hits.into_iter().map(|(_, hit)| hit).collect()));
        }
    }
    found.sort_by_key(|(best, _)| !best);
    found
        .into_iter()
        .flat_map(|(_, hits)| hits)
        .take(MOST)
        .collect()
}
