use std::sync::Arc;

use fuyu_contracts_search::source::{Action, Answer, Asks, Found, Item, MAX_FOUND, Ran, SearchSourceV1, Source};
use fuyu_plugin::Cx;

use crate::Act;
use crate::model::{Bookmark, cut, host_of, inner_folder, tokens_of};

pub const ME: &str = "@fuyu/bookmarks";
pub const SOURCE: &str = "bookmarks";
pub const KEYWORD: &str = "bm";
pub const ORDER: i32 = 80;
pub const ACTION_DETAILS: &str = "details";
pub const ACTION_COPY_URL: &str = "copy-url";
pub const ACTION_COPY_MARKDOWN: &str = "copy-markdown";

const WAIT_MS: u32 = 1_200;
const TITLE_CHARS: usize = 200;
const SUBTITLE_CHARS: usize = 300;

pub fn register(cx: &mut Cx<Act>) {
    let source = Source::new(SOURCE.into(), cx.t("search.title").to_owned())
        .with_icon("bookmark".into())
        .with_keyword(KEYWORD.into())
        .with_order(ORDER)
        .with_asks(Some(Asks::new().with_min_chars(1).with_wait_ms(WAIT_MS)))
        .with_actions(vec![
            Action::new().with_id(ACTION_DETAILS.into()).with_title(cx.t("action.details").to_owned()).with_icon("info".into()),
            Action::new().with_id(ACTION_COPY_URL.into()).with_title(cx.t("action.copyUrl").to_owned()).with_icon("copy".into()),
            Action::new().with_id(ACTION_COPY_MARKDOWN.into()).with_title(cx.t("action.copyMarkdown").to_owned()).with_icon("file-text".into()),
        ]);
    let search = cx.service::<SearchSourceV1>();
    cx.send(async move { search.register(Default::default(), source).await.map(drop) });
}

fn normalized_score(raw_score: u32, token_count: usize, rank: usize) -> f32 {
    let max_score = (token_count.max(1) * 6) as f32;
    let ratio = (raw_score as f32 / max_score).clamp(0.0, 1.0);
    let base = 0.25 + ratio * 0.70;
    (base - rank as f32 * 0.001).clamp(0.05, 0.99)
}

pub fn found(bookmarks: &[Bookmark], ranked: &[(usize, u32)], query: &str) -> Vec<Found> {
    let token_count = tokens_of(query).len();
    ranked
        .iter()
        .take(MAX_FOUND)
        .enumerate()
        .map(|(rank, &(idx, raw_score))| {
            let bookmark = &bookmarks[idx];
            let host = host_of(&bookmark.url);
            let subtitle = match inner_folder(bookmark) {
                Some(folder) => format!("{host} · {folder}"),
                None => host,
            };
            let mut item = Item::new(&bookmark.id, cut(&bookmark.title, TITLE_CHARS));
            item.subtitle = cut(&subtitle, SUBTITLE_CHARS);
            item.icon = "star".into();
            Found::new(item, normalized_score(raw_score, token_count, rank))
        })
        .collect()
}

pub fn answer(query: u64, items: Vec<Found>, problem: Option<String>, cx: &mut Cx<Act>) {
    let search = Arc::clone(&cx.service::<SearchSourceV1>());
    let answer = Answer::new(query, SOURCE.into(), items).with_problem(problem);
    cx.send(async move { search.answer(Default::default(), answer).await.map(drop) });
}

pub fn report(ran: Ran, cx: &mut Cx<Act>) {
    let search = Arc::clone(&cx.service::<SearchSourceV1>());
    cx.send(async move { search.ran(Default::default(), ran).await.map(drop) });
}
