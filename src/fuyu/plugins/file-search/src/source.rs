use std::sync::Arc;

use fuyu_contracts_search::source::{Answer, Asks, Found, Item, Ran, SearchSourceV1, Source};
use fuyu_plugin::Cx;

use crate::Act;
use crate::model::{Hit, item_id, native, score};

pub const ME: &str = "@fuyu/file-search";
pub const SOURCE: &str = "files";
pub const LIMIT: usize = 6;
pub const SETTLE_MS: u64 = 150;
pub const TIMEOUT_MS: u64 = 1_200;

const WAIT_MS: u32 = 1_800;
const MIN_CHARS: u32 = 2;
const ORDER: i32 = 70;
const TITLE_CHARS: usize = 200;
const SUBTITLE_CHARS: usize = 300;

fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

pub fn register(cx: &mut Cx<Act>) {
    let source = Source {
        id: SOURCE.into(),
        title: cx.t("search.title").to_owned(),
        icon: "file".into(),
        keyword: "f".into(),
        order: ORDER,
        asks: Some(Asks { min_chars: MIN_CHARS, wait_ms: WAIT_MS }),
        ..Source::default()
    };
    let search = cx.service::<SearchSourceV1>();
    cx.send(async move { search.register(Default::default(), source).await.map(drop) });
}

pub fn found(hits: &[Hit], typed: &str, windows: bool) -> Vec<Found> {
    let item = |hit: &Hit| {
        let mut shown = Item::new(item_id(&hit.path), cut(hit.name(), TITLE_CHARS));
        shown.subtitle = cut(&native(hit.folder(), windows), SUBTITLE_CHARS);
        shown.icon = match crate::page::picture(hit) {
            fuyu_plugin::view::IconSource::FileType(ending) => format!("file:{ending}"),
            fuyu_plugin::view::IconSource::Name(name) => name,
            _ => String::new(),
        };
        shown.same_as = hit.path.to_lowercase();
        Found::new(shown, score(typed, hit.name()))
    };
    hits.iter().take(LIMIT).map(item).collect()
}

pub fn answer(query: u64, items: Vec<Found>, cx: &mut Cx<Act>) {
    let search = Arc::clone(&cx.service::<SearchSourceV1>());
    let answer = Answer { query, source: SOURCE.into(), items, problem: None };
    cx.send(async move { search.answer(Default::default(), answer).await.map(drop) });
}

pub fn report(ran: Ran, cx: &mut Cx<Act>) {
    let search = Arc::clone(&cx.service::<SearchSourceV1>());
    cx.send(async move { search.ran(Default::default(), ran).await.map(drop) });
}
