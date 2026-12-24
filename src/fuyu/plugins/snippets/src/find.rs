use std::sync::Arc;

use fuyu_contracts_search::source::{Item, Items, SearchSource, Source};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Env, Failure};

use crate::address::host;
use crate::book::Book;
use crate::phrase::cut;

pub const ME: &str = "@fuyu/snippets";
pub const PHRASES: &str = "phrases";
pub const LINKS: &str = "links";
const TITLE_CHARS: usize = 200;
const SUBTITLE_CHARS: usize = 300;
const WORD_CHARS: usize = 64;

pub fn lists(book: &Book, env: &Env) -> Vec<(Source, Vec<Item>)> {
    let source = |id: &str, title: &str, icon: &str| Source {
        id: id.to_owned(),
        title: env.t(title).to_owned(),
        icon: icon.to_owned(),
        ..Source::default()
    };
    let phrases = book.phrases.iter().map(|phrase| Item {
        subtitle: phrase.preview(),
        ..Item::new(&phrase.id, &phrase.title)
    });
    let links = book.links.iter().map(|link| Item {
        subtitle: cut(&link.url, SUBTITLE_CHARS),
        words: vec![cut(&host(&link.url), WORD_CHARS)],
        ..Item::new(&link.id, cut(&link.shown(), TITLE_CHARS))
    });
    vec![
        (source(PHRASES, "tab.phrases", "text"), phrases.collect()),
        (source(LINKS, "tab.links", "bookmark"), links.collect()),
    ]
}

pub async fn hand_over(search: Arc<dyn SearchSource>, lists: Vec<(Source, Vec<Item>)>) -> Result<(), Failure> {
    for (source, items) in lists {
        let id = source.id.clone();
        search.register(Caller::default(), source).await?;
        search.put(Caller::default(), Items { source: id, items, ..Items::default() }).await?;
    }
    Ok(())
}
