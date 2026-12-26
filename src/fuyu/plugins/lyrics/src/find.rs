use std::sync::Arc;

use fuyu_contracts_media::lyrics::Song;
use fuyu_plugin::Handle;
use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::Timer;
use fuyu_system_machine::secrets::List;

use crate::cache::{self, Hit, Known};
use crate::found::Found;
use crate::matching::{cache_key, title_fallback_eligible};
use crate::online::{Outcome, Query, Trouble, apple, kugou, lrclib, netease, qq};
use crate::simple::Simple;
use crate::sources::{self, Added, Shared, lock};
use crate::uses::{Fs, Net, Secrets, Text};
use crate::{Act, kugou_cache, local};

const APPLE_KEY: &str = "\u{1f}am";
const CHINESE_KEY: &str = "\u{1f}cn";

pub const LOCAL: &str = "local";
pub const KUGOU_LOCAL: &str = "kugou-local";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    Apple,
    Kugou,
    Qq,
    Netease,
    Lrclib,
}

impl Site {
    pub fn id(self) -> &'static str {
        match self {
            Self::Apple => "apple-music",
            Self::Kugou => "kugou",
            Self::Qq => "qq",
            Self::Netease => "netease",
            Self::Lrclib => "lrclib",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wishes {
    pub folder: String,
    pub online: bool,
    pub chinese: bool,
    pub apple: bool,
    pub on_windows: bool,
}

#[derive(Clone)]
pub struct Finder {
    pub net: Arc<dyn Net>,
    pub fs: Arc<dyn Fs>,
    pub secrets: Arc<dyn Secrets>,
    pub timer: Arc<dyn Timer>,
    pub text: Arc<dyn Text>,
    pub book: Shared,
    pub developer: apple::Developer,
    pub handle: Handle<Act>,
}

#[derive(Clone, Debug, Default)]
pub struct Wanted {
    pub song: Song,
    pub app: String,
    pub offline: bool,
    pub again: bool,
    pub now_ms: u64,
}

#[derive(Debug, Default)]
pub struct Search {
    pub hit: Option<Hit>,
    pub answered: bool,
    pub troubles: Vec<Trouble>,
    apple_failed: bool,
    line_timed: Option<Hit>,
}

impl Search {
    pub fn failed(&self) -> bool {
        self.hit.is_none() && !self.answered && !self.troubles.is_empty()
    }

    fn worth_keeping(&self) -> bool {
        !self.apple_failed && (self.hit.is_some() || self.troubles.is_empty())
    }
}

fn names_han(song: &Query) -> bool {
    song.title.chars().chain(song.artist.chars()).any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
}

pub fn order(query: &Query, chinese: bool, apple: bool) -> Vec<Site> {
    let mut sites = if apple { vec![Site::Apple] } else { Vec::new() };
    sites.extend(match (chinese, netease::track_id(query.track.as_deref()).is_some(), names_han(query)) {
        (false, _, _) => vec![Site::Lrclib],
        (true, true, _) => vec![Site::Netease, Site::Kugou, Site::Qq, Site::Lrclib],
        (true, false, true) => vec![Site::Kugou, Site::Qq, Site::Netease, Site::Lrclib],
        (true, false, false) => vec![Site::Lrclib, Site::Kugou, Site::Qq, Site::Netease],
    });
    sites
}

pub fn key_of(query: &Query, chinese: bool, apple: bool) -> String {
    let mut key = cache_key(&query.title, &query.artist, query.duration_ms);
    if let Some(id) = netease::track_id(query.track.as_deref()).filter(|_| chinese) {
        key.push_str(&format!("\u{1f}{id}"));
    }
    key.push_str(if apple { APPLE_KEY } else { "" });
    key.push_str(if chinese { CHINESE_KEY } else { "" });
    key
}

fn query_of(song: &Song) -> Query {
    Query {
        title: song.title.trim().to_owned(),
        artist: song.artist.trim().to_owned(),
        album: song.album.trim().to_owned(),
        duration_ms: i64::try_from(song.duration_ms).unwrap_or(0),
        track: song.track.clone(),
    }
}

impl Finder {
    async fn at(&self, simple: &Simple, site: Site, query: &Query, by_title: bool) -> Outcome<Option<Found>> {
        match site {
            Site::Apple => apple::fetch(&self.net, simple, query, &self.developer).await,
            Site::Kugou => kugou::fetch(&self.net, simple, query, by_title).await,
            Site::Qq => qq::fetch(&self.net, simple, query, by_title).await,
            Site::Netease => netease::fetch(&self.net, simple, query, by_title).await,
            Site::Lrclib => lrclib::fetch(&self.net, simple, query, by_title).await,
        }
    }

    async fn ask(&self, simple: &Simple, search: &mut Search, sites: Vec<Site>, query: &Query, words_first: bool, by_title: bool) -> bool {
        for site in sites {
            match self.at(simple, site, query, by_title).await {
                Ok(Some(lines)) => {
                    simple.rest(lines.bytes()).await;
                    let (has_words, pure_music) = (lines.has_words(), lines.is_pure_music());
                    let hit = Hit { source: site.id().to_owned(), lines };
                    if !words_first || has_words {
                        search.hit = Some(hit);
                        return true;
                    }
                    search.line_timed.get_or_insert(hit);
                    if pure_music {
                        break;
                    }
                }
                Ok(None) => search.answered = true,
                Err(trouble) => {
                    search.apple_failed |= site == Site::Apple;
                    search.troubles.push(trouble);
                }
            }
        }
        search.hit = search.line_timed.take();
        search.hit.is_some()
    }

    async fn has_apple_token(&self) -> bool {
        let names = self.secrets.list(Caller::default(), List::default()).await;
        names.is_ok_and(|names| names.names.iter().any(|name| name == apple::TOKEN))
    }

    async fn online(&self, simple: &Simple, search: &mut Search, wishes: &Wishes, wanted: &Wanted, query: &Query) {
        let apple = wishes.apple && apple::plays(&wanted.app) && self.has_apple_token().await;
        let key = key_of(query, wishes.chinese, apple);
        let kept = cache::get(&*self.fs, &key, wanted.now_ms).await;
        match &kept {
            Known::Found(hit) if !wanted.again || wanted.offline => {
                search.hit = Some(hit.clone());
                return;
            }
            Known::Missing if !wanted.again => {
                search.answered = true;
                return;
            }
            _ if wanted.offline => return,
            _ => {}
        }
        let mut asked = Search::default();
        let found = self.ask(simple, &mut asked, order(query, wishes.chinese, apple), query, wishes.chinese, false).await;
        if !found && !query.artist.is_empty() && title_fallback_eligible(&query.title) {
            self.ask(simple, &mut asked, order(query, wishes.chinese, false), query, wishes.chinese, true).await;
        }
        if let (None, Known::Found(hit)) = (&asked.hit, kept) {
            search.hit = Some(hit);
            return;
        }
        if asked.worth_keeping()
            && let Err(failure) = cache::put(&*self.fs, &key, asked.hit.clone(), wanted.now_ms).await
        {
            eprintln!("the lyrics could not be kept: {failure}");
        }
        search.hit = asked.hit;
        search.answered |= asked.answered;
        search.troubles.append(&mut asked.troubles);
    }

    async fn ask_plugins(&self, search: &mut Search, wanted: &Wanted, first: bool) {
        if wanted.offline || search.hit.is_some() {
            return;
        }
        let sources: Vec<Added> = lock(&self.book).added.iter().filter(|source| source.first == first).cloned().collect();
        for source in sources {
            match sources::ask(&self.book, &self.handle, &*self.timer, &source, &wanted.song).await {
                Ok(Some(lines)) => {
                    search.hit = Some(Hit { source: source.full_id(), lines });
                    return;
                }
                Ok(None) => search.answered = true,
                Err(trouble) => search.troubles.push(trouble),
            }
        }
    }

    pub async fn find(&self, wishes: &Wishes, wanted: &Wanted) -> Search {
        let mut search = Search::default();
        let query = query_of(&wanted.song);
        if query.title.is_empty() {
            return search;
        }
        let simple = Simple::new(Arc::clone(&self.text), Arc::clone(&self.timer));
        self.ask_plugins(&mut search, wanted, true).await;
        let (title, artist) = (query.title.as_str(), query.artist.as_str());
        if search.hit.is_none() && !wishes.folder.trim().is_empty() {
            let found = local::find(&*self.fs, &simple, &wishes.folder, title, artist).await;
            search.hit = found.map(|lines| Hit { source: LOCAL.to_owned(), lines });
        }
        if search.hit.is_none() && wishes.online && wishes.chinese && wishes.on_windows {
            let found = kugou_cache::find(&*self.fs, &simple, query.playing()).await;
            search.hit = found.map(|lines| Hit { source: KUGOU_LOCAL.to_owned(), lines });
        }
        if search.hit.is_none() && wishes.online {
            self.online(&simple, &mut search, wishes, wanted, &query).await;
        }
        self.ask_plugins(&mut search, wanted, false).await;
        if let Some(hit) = &mut search.hit {
            simple.rest(hit.lines.bytes()).await;
            simple.show(&mut hit.lines.lines, title, artist).await;
        }
        for trouble in &search.troubles {
            eprintln!("{trouble}");
        }
        search
    }
}
