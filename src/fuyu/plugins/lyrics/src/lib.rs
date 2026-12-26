pub mod bar;
pub mod cache;
pub mod cover;
pub mod disk;
pub mod encoding;
pub mod find;
pub mod format;
pub mod found;
pub mod inflate;
pub mod kugou_cache;
pub mod local;
mod markup;
pub mod matching;
pub mod offsets;
pub mod old;
pub mod online;
mod page;
pub mod playing;
pub mod serve;
pub mod sight;
pub mod simple;
pub mod sources;
mod uses;
pub mod wait;
pub mod widget;
pub mod wishes;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use fuyu_contracts_island::{Open, Settings};
use fuyu_contracts_media::lyrics::{Lyrics as Words, LyricsV1};
use fuyu_contracts_media::lyrics_source::{Asked, LyricsSourceV1};
use fuyu_contracts_media::media::{MediaV1, Now, Seek};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::Trail;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts};
use fuyu_system_base::timer::{TimerV1, Wait};
use fuyu_system_machine::secrets::{List, Remove, Set, value_fits};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::bar::Known;
use crate::find::{Finder, Search, Wanted, Wishes};
use crate::offsets::{Kept, MAX_PLAYERS, MAX_SONGS, STEP_MS, player_key, song_key};
use crate::online::apple::{Developer, TOKEN};
use crate::playing::{Playing, Reach};
use crate::serve::{BUILT_IN, PURE, Server, SourceServer, shown};
use crate::sources::{Added, Shared, lock};
use crate::uses::{FileCalls, IslandCalls, MediaCalls, NetCalls, SecretCalls, TextCalls};
use crate::wait::unless;

pub const PAGE: &str = "main";
pub const RETRY_MS: [u64; 2] = [5_000, 15_000];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    #[default]
    Song,
    Player,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    Looking,
    Here(Words),
    Missing,
    Failed {
        again: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    NotMoved,
    TokenKept,
    TokenGone,
    TokenRefused,
}

#[derive(Default)]
pub struct Screen {
    pub playing: Option<Playing>,
    pub outcome: Outcome,
    pub notice: Option<Notice>,
    pub token_kept: bool,
    pub cover: cover::Cover,
    wishes: Wishes,
    looks: Arc<AtomicU64>,
    failures: usize,
    wakes: Arc<AtomicU64>,
    line: Option<Trail>,
    published: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Lyrics {
    pub songs: Kept,
    pub players: Kept,
    pub scope: Scope,
    pub sources: Vec<Added>,
    pub old: old::State,
    #[serde(skip)]
    pub book: Shared,
    #[serde(skip)]
    pub screen: Screen,
    #[serde(skip)]
    developer: Developer,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Pick,
    Shift(bool),
    Reset,
    Forget(String),
    Scope,
    Again,
    Settings,
    Page,
    Token,
    #[serde(skip)]
    Playing(Now),
    #[serde(skip)]
    Found(u64, Option<Search>),
    #[serde(skip)]
    Retry(u64),
    #[serde(skip)]
    Woken(u64),
    #[serde(skip)]
    Cover(u64, Option<u64>),
    #[serde(skip)]
    Moved(Result<(), Failure>),
    #[serde(skip)]
    Tokens(bool),
    #[serde(skip)]
    TokenDone(bool, Result<(), Failure>),
    #[serde(skip)]
    Ask(Asked),
    #[serde(skip)]
    SourcesChanged,
    #[serde(skip)]
    OldMeta(old::Meta),
    #[serde(skip)]
    OldCache(old::Cache),
    #[serde(skip)]
    Nothing,
}

fn next(counter: &AtomicU64) -> u64 {
    counter.fetch_add(1, Ordering::Relaxed) + 1
}

impl Lyrics {
    fn finder(&self, cx: &Cx<Act>) -> Finder {
        Finder {
            net: cx.service::<NetCalls>(),
            fs: cx.service::<FileCalls>(),
            secrets: cx.service::<SecretCalls>(),
            timer: cx.service::<TimerV1>(),
            text: cx.service::<TextCalls>(),
            book: Arc::clone(&self.book),
            developer: self.developer.clone(),
            handle: cx.handle(),
        }
    }

    fn read_settings(&mut self, cx: &Cx<Act>) -> bool {
        let wishes = wishes::wishes(cx);
        let mut names: Vec<(&'static str, String)> = BUILT_IN.iter().map(|id| (*id, cx.t(&format!("source.{id}")).to_owned())).collect();
        names.push((PURE, cx.t("page.pure").to_owned()));
        let mut book = lock(&self.book);
        book.names = names;
        book.wishes = wishes.clone();
        let changed = self.screen.wishes != wishes;
        self.screen.wishes = wishes;
        changed
    }

    fn publish(&mut self, words: Option<Words>, cx: &mut Cx<Act>) {
        if words.is_some() || self.screen.published {
            self.screen.published = words.is_some();
            cx.publish(LyricsV1::now(), &words);
        }
    }

    fn look(&mut self, again: bool, cx: &mut Cx<Act>) {
        let mine = next(&self.screen.looks);
        let Some(playing) = &self.screen.playing else { return };
        let wanted = Wanted { song: playing.song.clone(), app: playing.player.app.clone(), offline: false, again, now_ms: cx.now_ms() };
        let (finder, wishes, looks) = (self.finder(cx), self.screen.wishes.clone(), Arc::clone(&self.screen.looks));
        let search = async move { unless(finder.find(&wishes, &wanted), || looks.load(Ordering::Relaxed) != mine).await };
        cx.run(search, move |search| Act::Found(mine, search));
    }

    fn start_over(&mut self, again: bool, cx: &mut Cx<Act>) {
        self.screen.outcome = Outcome::Looking;
        self.screen.failures = 0;
        self.publish(None, cx);
        self.look(again, cx);
        self.show_line(cx);
    }

    fn follow_cover(&mut self, cx: &mut Cx<Act>) {
        let wanted = self.screen.playing.as_ref().filter(|_| wishes::look(cx).of_cover);
        let Some(ask) = self.screen.cover.follow(wanted, cx.now_ms()) else { return };
        let media = cx.service::<MediaCalls>();
        let cover = async move { media.cover(Caller::default(), ()).await.ok().flatten() };
        cx.run(cover, move |cover| Act::Cover(ask, cover.map(|cover| cover.blob)));
    }

    fn played(&mut self, now: Now, cx: &mut Cx<Act>) {
        let playing = Playing::of(now);
        let before = std::mem::replace(&mut self.screen.playing, playing);
        self.follow_cover(cx);
        let song = |playing: &Option<Playing>| playing.as_ref().map(|playing| (playing.song.clone(), playing.player.app.clone()));
        let named = |playing: &Option<Playing>| playing.as_ref().map(|playing| (playing.name(), playing.player.app.clone()));
        if song(&before) == song(&self.screen.playing) {
            self.show_line(cx);
        } else if named(&before) == named(&self.screen.playing) && matches!(self.screen.outcome, Outcome::Here(_)) {
            self.screen.failures = 0;
            self.look(false, cx);
            self.show_line(cx);
        } else {
            self.screen.notice = None;
            self.start_over(false, cx);
        }
    }

    fn found(&mut self, search: Search, cx: &mut Cx<Act>) {
        let failed = search.failed();
        let words = search.hit.map(|hit| shown(hit, &lock(&self.book)));
        if !(failed && matches!(self.screen.outcome, Outcome::Here(_))) {
            self.publish(words.clone(), cx);
            self.screen.outcome = match words {
                Some(words) => Outcome::Here(words),
                None if failed => Outcome::Failed { again: self.screen.failures < RETRY_MS.len() },
                None => Outcome::Missing,
            };
        }
        if let (true, Some(millis)) = (failed, RETRY_MS.get(self.screen.failures).copied()) {
            self.screen.failures += 1;
            let mine = self.screen.looks.load(Ordering::Relaxed);
            let (timer, looks) = (cx.service::<TimerV1>(), Arc::clone(&self.screen.looks));
            let pause =
                async move { unless(timer.wait(Caller::default(), Wait { millis }), || looks.load(Ordering::Relaxed) != mine).await };
            cx.run(pause, move |over| if over.is_some_and(|over| over.is_ok()) { Act::Retry(mine) } else { Act::Nothing });
        }
        self.show_line(cx);
    }

    fn offset_ms(&self, env: &Env) -> i64 {
        self.screen.playing.as_ref().map_or(0, |playing| wishes::offset_ms(env, playing, &self.players, &self.songs))
    }

    fn show_line(&mut self, cx: &mut Cx<Act>) {
        let look = wishes::look(cx);
        let known = match &self.screen.outcome {
            Outcome::Here(words) => Known::Lines(&words.lines),
            Outcome::Missing | Outcome::Failed { again: false } => Known::None,
            Outcome::Looking | Outcome::Failed { again: true } => Known::NotYet,
        };
        let line = bar::at(self.screen.playing.as_ref(), known, &look, self.offset_ms(cx), cx.now_ms());
        let name = self.screen.playing.as_ref().map(|playing| cx.tf("bar.name", &[("song", &playing.name())])).unwrap_or_default();
        let wanted = line.text.map(|text| bar::trail(text, line.sung, name, &look, self.screen.cover.blob()));
        let same = match (&self.screen.line, &wanted) {
            (Some(old), Some(new)) => bar::is_same(old, new, cx.now_ms()),
            (old, new) => old.is_none() && new.is_none(),
        };
        if !same {
            match &wanted {
                Some(trail) => cx.trail(bar::ID, trail),
                None => cx.hide_trail(bar::ID),
            }
            self.screen.line = wanted;
        }
        let mine = next(&self.screen.wakes);
        if let Some(millis) = line.wake_ms {
            let (timer, wakes) = (cx.service::<TimerV1>(), Arc::clone(&self.screen.wakes));
            let pause =
                async move { unless(timer.wait(Caller::default(), Wait { millis }), || wakes.load(Ordering::Relaxed) != mine).await };
            cx.run(pause, move |over| if over.is_some_and(|over| over.is_ok()) { Act::Woken(mine) } else { Act::Nothing });
        }
    }

    fn pick(&mut self, from_ms: u64, cx: &mut Cx<Act>) {
        let Some(playing) = &self.screen.playing else { return };
        let seek_to = |playing: &Playing| {
            let offset_ms = wishes::offset_ms(cx, playing, &self.players, &self.songs);
            let target = i64::try_from(from_ms).unwrap_or(i64::MAX).saturating_add(offset_ms);
            Seek { player: Some(playing.player.id.clone()), position_ms: u64::try_from(target).unwrap_or(0) }
        };
        let seek = seek_to(playing);
        let told = seek_to(&playing.telling());
        let media = cx.service::<MediaCalls>();
        match playing.reach() {
            Reach::Seek => cx.run(async move { media.seek(Caller::default(), seek).await }, Act::Moved),
            Reach::Align => {
                let align = async move {
                    match media.align(Caller::default(), seek).await {
                        Err(failure) if failure.code == Failure::UNSUPPORTED => media.seek(Caller::default(), told).await,
                        done => done,
                    }
                };
                cx.run(align, Act::Moved);
            }
            Reach::Nothing => {}
        }
    }

    pub fn own_offset_ms(&self) -> i64 {
        self.screen.playing.as_ref().map_or(0, |playing| match self.scope {
            Scope::Song => self.songs.get(&song_key(&playing.song)),
            Scope::Player => self.players.get(&player_key(&playing.player)),
        })
    }

    fn set_offset(&mut self, ms: i64, cx: &mut Cx<Act>) {
        let Some(playing) = &self.screen.playing else { return };
        match self.scope {
            Scope::Song => self.songs.set(&song_key(&playing.song), ms, MAX_SONGS),
            Scope::Player => self.players.set(&player_key(&playing.player), ms, MAX_PLAYERS),
        }
        self.show_line(cx);
    }

    fn list_tokens(cx: &mut Cx<Act>) {
        let secrets = cx.service::<SecretCalls>();
        let names = async move { secrets.list(Caller::default(), List::default()).await };
        cx.run(names, |names| Act::Tokens(names.is_ok_and(|names| names.names.iter().any(|name| name == TOKEN))));
    }

    fn token(&mut self, field: Option<&str>, value: Option<Value>, cx: &mut Cx<Act>) {
        let secrets = cx.service::<SecretCalls>();
        let typed = value.as_ref().and_then(Value::as_str).unwrap_or_default().trim().to_owned();
        match field {
            Some(page::TOKEN_ROW) if value_fits(&typed) && typed.bytes().all(|byte| byte.is_ascii_graphic()) => {
                let set = Set { name: TOKEN.to_owned(), value: typed };
                cx.run(async move { secrets.set(Caller::default(), set).await }, |done| Act::TokenDone(true, done));
            }
            Some(page::TOKEN_ROW) => self.screen.notice = Some(Notice::TokenRefused),
            Some(page::FORGET_ROW) => {
                let gone = Remove { name: TOKEN.to_owned() };
                cx.run(async move { secrets.remove(Caller::default(), gone).await.map(|_| ()) }, |done| Act::TokenDone(false, done));
            }
            _ => {}
        }
    }

    fn token_done(&mut self, kept: bool, done: Result<(), Failure>, cx: &mut Cx<Act>) {
        self.screen.notice = Some(match (done, kept) {
            (Err(_), _) => Notice::TokenRefused,
            (Ok(()), true) => Notice::TokenKept,
            (Ok(()), false) => Notice::TokenGone,
        });
        Self::list_tokens(cx);
        self.start_over(true, cx);
    }
}

impl Plugin for Lyrics {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.hide_trail(bar::ID);
        lock(&self.book).added.clone_from(&self.sources);
        self.read_settings(cx);
        let server = Arc::new(Server(self.finder(cx)));
        cx.provide::<LyricsSourceV1>(Arc::new(SourceServer(Arc::clone(&server))));
        cx.provide::<LyricsV1>(server);
        cx.watch(MediaV1::now(), (), Act::Playing);
        Self::list_tokens(cx);
        self.import(cx);
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.point == Point::Widget { widget::widget(self, env) } else { page::page(self, env) }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.follow_cover(cx);
        if self.read_settings(cx) {
            self.start_over(false, cx);
        } else {
            self.show_line(cx);
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Pick => {
                if let Some(from_ms) = cx.value::<u64>() {
                    self.pick(from_ms, cx);
                }
            }
            Act::Shift(later) => self.set_offset(self.own_offset_ms() + if later { STEP_MS } else { -STEP_MS }, cx),
            Act::Reset => self.set_offset(0, cx),
            Act::Forget(player) => {
                self.players.set(&player, 0, MAX_PLAYERS);
                self.show_line(cx);
            }
            Act::Scope => self.scope = cx.value().unwrap_or(self.scope),
            Act::Again => self.start_over(true, cx),
            Act::Page => {
                let island = cx.service::<IslandCalls>();
                cx.send(async move { island.open(Caller::default(), Open { page: PAGE.to_owned() }).await });
            }
            Act::Settings => {
                let island = cx.service::<IslandCalls>();
                cx.send(async move { island.settings(Caller::default(), Settings::default()).await });
            }
            Act::Token => {
                let (field, value) = (cx.row().map(str::to_owned), cx.value::<Value>());
                self.token(field.as_deref(), value, cx);
            }
            Act::Playing(now) => self.played(now, cx),
            Act::Found(mine, Some(search)) if mine == self.screen.looks.load(Ordering::Relaxed) => self.found(search, cx),
            Act::Retry(mine) if mine == self.screen.looks.load(Ordering::Relaxed) => self.look(false, cx),
            Act::Woken(mine) if mine == self.screen.wakes.load(Ordering::Relaxed) => self.show_line(cx),
            Act::Cover(ask, blob) => {
                self.screen.cover.found(ask, blob);
                self.show_line(cx);
            }
            Act::Moved(done) => self.screen.notice = done.is_err().then_some(Notice::NotMoved),
            Act::Tokens(kept) => self.screen.token_kept = kept,
            Act::TokenDone(kept, done) => self.token_done(kept, done, cx),
            Act::Ask(asked) => cx.publish(LyricsSourceV1::asked(), &asked),
            Act::SourcesChanged => {
                let added = lock(&self.book).added.clone();
                self.sources = added;
            }
            Act::OldMeta(meta) => self.old_meta(meta, cx),
            Act::OldCache(done) => self.old_cache(done, cx),
            Act::Found(..) | Act::Retry(_) | Act::Woken(_) | Act::Nothing => {}
        }
    }
}

fuyu_plugin::export!(Lyrics);
