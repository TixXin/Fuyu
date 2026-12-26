use std::sync::Arc;

use fuyu_contracts_clipboard::Only;
use fuyu_contracts_search::source::{Answer, Asks, Found, Item, Look, MAX_FOUND, Ran, SearchSourceV1, Source};
use fuyu_plugin::Cx;
use fuyu_system_data::text::Text;

use crate::Act;
use crate::book::{Book, Shared, lock};
use crate::find::{Query, select};
use crate::item::head;
use crate::spell;

pub const ME: &str = "@fuyu/clipboard-history";
pub const SOURCE: &str = "history";

const TITLE_BYTES: usize = 200;
const ICON: &str = "clipboard";

pub fn register(cx: &mut Cx<Act>) {
    let source = Source::new(SOURCE.into(), cx.t("search.title").to_owned())
        .with_icon(ICON.into())
        .with_asks(Some(Asks::new().with_min_chars(1).with_wait_ms(0)))
        .with_order(200);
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

pub async fn look(book: Shared, text: Arc<dyn Text>, look: Look, now: i64) -> Answer {
    if spell::needs(&look.text) {
        spell::spell(Arc::clone(&book), text).await;
    }
    let items = found(&lock(&book), &look.text, now);
    Answer::new(look.query, SOURCE.into(), items)
}

pub fn report(run: u64, problem: Option<String>, cx: &mut Cx<Act>) -> impl Future<Output = ()> + use<> {
    let search = Arc::clone(&cx.service::<SearchSourceV1>());
    async move {
        let ran = Ran::new(run).with_problem(problem);
        if let Err(failure) = search.ran(Default::default(), ran).await {
            eprintln!("the search was not told: {}", failure.code);
        }
    }
}
