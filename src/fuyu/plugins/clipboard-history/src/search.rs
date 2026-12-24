use std::sync::Arc;

use fuyu_contracts_clipboard::Only;
use fuyu_contracts_search::source::{Asks, Found, Item, MAX_FOUND, Ran, SearchSourceV1, Source};
use fuyu_plugin::Cx;

use crate::Act;
use crate::book::Book;
use crate::find::{Query, select};
use crate::item::head;

pub const ME: &str = "@fuyu/clipboard-history";
pub const SOURCE: &str = "history";

const TITLE_BYTES: usize = 200;
const ICON: &str = "clipboard";

pub fn register(cx: &mut Cx<Act>) {
    let source = Source {
        id: SOURCE.into(),
        title: cx.t("search.title").to_owned(),
        icon: ICON.into(),
        asks: Some(Asks { min_chars: 1, wait_ms: 0 }),
        order: 200,
        ..Source::default()
    };
    let search = cx.service::<SearchSourceV1>();
    cx.send(async move { search.register(Default::default(), source).await.map(drop) });
}

pub fn found(book: &Book, typed: &str, now: i64) -> Vec<Found> {
    let query = Query::read(typed);
    select(&book.items, Only::All, &query, now, book.offset_ms)
        .into_iter()
        .take(MAX_FOUND)
        .enumerate()
        .map(|(place, item)| {
            let mut shown = Item::new(&item.id, head(&item.preview, TITLE_BYTES));
            shown.subtitle = item.source.as_ref().map(|source| source.name.clone()).unwrap_or_default();
            Found::new(shown, 0.6 - place as f32 * 0.001)
        })
        .collect()
}

pub fn report(run: u64, problem: Option<String>, cx: &mut Cx<Act>) -> impl Future<Output = ()> + use<> {
    let search = Arc::clone(&cx.service::<SearchSourceV1>());
    async move {
        let ran = Ran { run, problem, ..Ran::default() };
        if let Err(failure) = search.ran(Default::default(), ran).await {
            eprintln!("the search was not told: {}", failure.code);
        }
    }
}
