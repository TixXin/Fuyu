use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use fuyu_contracts_media::lyrics::{Lookup, Lyrics as Words, LyricsService, Source};
use fuyu_contracts_media::lyrics_source::{Answer, Id, LyricsSource, Put};
use fuyu_plugin::Failure;
use fuyu_plugin::api::{BoxFuture, Caller};

use crate::Act;
use crate::cache::Hit;
use crate::find::{Finder, KUGOU_LOCAL, LOCAL, Site, Wanted};
use crate::sources::{Added, Book, lock};

pub const BUILT_IN: [&str; 7] = [LOCAL, KUGOU_LOCAL, "apple-music", "kugou", "qq", "netease", "lrclib"];
pub const PURE: &str = "pure";

const PURE_MS: u64 = 60 * 60 * 1_000;

pub struct Server(pub Finder);

fn plugin(caller: &Caller) -> Result<String, Failure> {
    caller.plugin().map(str::to_owned).ok_or_else(|| Failure::new(Failure::BAD_PARAMS, "only a plugin adds a source"))
}

pub fn shown(hit: Hit, book: &Book) -> Words {
    let is_pure = hit.lines.is_pure_music();
    let mut lines = hit.lines.lines;
    if let (true, Some(line), Some(name)) = (is_pure, lines.first_mut(), book.name_of(PURE)) {
        line.text.clone_from(name);
        line.until_ms = Some(PURE_MS);
    }
    Words::new().with_source(hit.source).with_lines(lines)
}

fn listed(book: &Book) -> Vec<Source> {
    let wishes = &book.wishes;
    let added = |first: bool| {
        let sources = book.added.iter().filter(move |source| source.first == first);
        sources.map(|source: &Added| Source::new().with_id(source.full_id()).with_name(source.name.clone()).with_on(true))
    };
    let built_in = BUILT_IN.iter().filter(|id| wishes.on_windows || **id != KUGOU_LOCAL).map(|id| {
        let on = match *id {
            LOCAL => !wishes.folder.trim().is_empty(),
            id if id == Site::Lrclib.id() => wishes.online,
            id if id == Site::Apple.id() => wishes.online && wishes.apple,
            _ => wishes.online && wishes.chinese,
        };
        Source::new().with_id((*id).to_owned()).with_name(book.name_of(id).cloned().unwrap_or_default()).with_on(on)
    });
    added(true).chain(built_in).chain(added(false)).collect()
}

impl LyricsService for Server {
    fn lookup(&self, _: Caller, request: Lookup) -> BoxFuture<'_, Result<Option<Words>, Failure>> {
        Box::pin(async move {
            let wishes = lock(&self.0.book).wishes.clone();
            let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64);
            let wanted = Wanted { song: request.song, app: request.app, offline: request.offline, again: false, now_ms };
            let search = self.0.find(&wishes, &wanted).await;
            match search.hit {
                Some(hit) => Ok(Some(shown(hit, &lock(&self.0.book)))),
                None if search.troubles.is_empty() => Ok(None),
                None => Err(Failure::new("unreachable", "a source of lyrics could not be asked")),
            }
        })
    }

    fn sources(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Vec<Source>, Failure>> {
        let sources = listed(&lock(&self.0.book));
        Box::pin(std::future::ready(Ok(sources)))
    }
}

pub struct SourceServer(pub Arc<Server>);

impl LyricsSource for SourceServer {
    fn put(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        let Finder { book, handle, .. } = &self.0.0;
        let outcome = plugin(&caller).and_then(|plugin| lock(book).put(&plugin, request));
        if outcome.is_ok() {
            handle.post(Act::SourcesChanged);
        }
        Box::pin(std::future::ready(outcome))
    }

    fn remove(&self, caller: Caller, request: Id) -> BoxFuture<'_, Result<bool, Failure>> {
        let Finder { book, handle, .. } = &self.0.0;
        let outcome = plugin(&caller).map(|plugin| lock(book).remove(&plugin, &request.id));
        if outcome.as_ref().is_ok_and(|gone| *gone) {
            handle.post(Act::SourcesChanged);
        }
        Box::pin(std::future::ready(outcome))
    }

    fn answer(&self, caller: Caller, request: Answer) -> BoxFuture<'_, Result<(), Failure>> {
        let Finder { book, handle, .. } = &self.0.0;
        let outcome = plugin(&caller).and_then(|plugin| lock(book).answer(&plugin, request));
        handle.post(Act::Nothing);
        Box::pin(std::future::ready(outcome))
    }
}
