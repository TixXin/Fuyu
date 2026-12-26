use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_media::media::{Can, Clock, Cover, Media, MediaV1, Now, Place, Player, Seek, Song, Target};
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Out};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::Trail;
use fuyu_plugin::{Surface, api::UserAct};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_data::text::{FakeText, TextV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::secrets::{FakeSecrets, SecretsV1};
use fuyu_system_net::net::{Chunk, Net, NetV1, Request, Validators};
use lyrics::{Lyrics, PAGE, bar};
use serde_json::Value;

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const START: u64 = 1_800_000_000_000;

#[derive(Default)]
pub struct Web {
    routes: Mutex<Vec<(String, u16, String)>>,
    asked: Mutex<Vec<Request>>,
}

impl Web {
    pub fn route(&self, part: &str, status: u16, body: impl ToString) {
        let mut routes = self.routes.lock().unwrap();
        routes.retain(|(known, _, _)| known != part);
        routes.push((part.to_owned(), status, body.to_string()));
    }

    pub fn asked(&self) -> Vec<Request> {
        self.asked.lock().unwrap().clone()
    }

    pub fn hosts(&self) -> Vec<String> {
        let host = |request: &Request| request.url.split('/').nth(2).unwrap_or_default().to_owned();
        self.asked().iter().map(host).collect()
    }

    pub fn forget(&self) {
        self.asked.lock().unwrap().clear();
    }
}

impl Net for Web {
    fn request(&self, _: Caller, request: Request, out: Out<Chunk>) -> BoxFuture<'_, Result<(), Failure>> {
        let found = self.routes.lock().unwrap().iter().find(|(part, _, _)| request.url.contains(part.as_str())).cloned();
        self.asked.lock().unwrap().push(request);
        Box::pin(async move {
            let Some((_, status, body)) = found else { return Err(Failure::new("unreachable", "offline")) };
            let head =
                Chunk::head(status, String::new(), Vec::new(), false, Validators::default());
            out.send(&head)?;
            out.send(&Chunk::text(body))
        })
    }

    fn proxy_for(&self, _: Caller, _: String) -> BoxFuture<'_, Result<Option<String>, Failure>> {
        Box::pin(async { Ok(None) })
    }
}

fn never<T>() -> BoxFuture<'static, Result<T, Failure>> {
    Box::pin(async { Err(Failure::new("failed", "not in these tests")) })
}

#[derive(Default)]
pub struct Deck {
    pub seeks: Mutex<Vec<Seek>>,
    pub aligns: Mutex<Vec<Seek>>,
    pub stuck: AtomicBool,
    pub tells: AtomicBool,
    pub cover: AtomicU64,
    pub covers: AtomicUsize,
}

impl Deck {
    fn done(&self, list: &Mutex<Vec<Seek>>, seek: Seek) -> BoxFuture<'static, Result<(), Failure>> {
        list.lock().unwrap().push(seek);
        let stuck = self.stuck.load(Ordering::Relaxed);
        Box::pin(async move { if stuck { Err(Failure::new("failed", "stuck")) } else { Ok(()) } })
    }
}

impl Media for Deck {
    fn now(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Now, Failure>> {
        never()
    }

    fn players(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Vec<Player>, Failure>> {
        never()
    }

    fn play_pause(&self, _: Caller, _: Target) -> BoxFuture<'_, Result<(), Failure>> {
        never()
    }

    fn next(&self, _: Caller, _: Target) -> BoxFuture<'_, Result<(), Failure>> {
        never()
    }

    fn previous(&self, _: Caller, _: Target) -> BoxFuture<'_, Result<(), Failure>> {
        never()
    }

    fn seek(&self, _: Caller, request: Seek) -> BoxFuture<'_, Result<(), Failure>> {
        self.done(&self.seeks, request)
    }

    fn align(&self, _: Caller, request: Seek) -> BoxFuture<'_, Result<(), Failure>> {
        if self.tells.load(Ordering::Relaxed) {
            return Box::pin(async { Err(Failure::new(Failure::UNSUPPORTED, "the player tells its position itself")) });
        }
        self.done(&self.aligns, request)
    }

    fn cover(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Option<Cover>, Failure>> {
        self.covers.fetch_add(1, Ordering::Relaxed);
        let blob = self.cover.load(Ordering::Relaxed);
        Box::pin(async move { Ok((blob != 0).then_some(Cover::new(blob))) })
    }
}

pub fn song(title: &str, artist: &str) -> Song {
    Song::new().with_title(title.into()).with_artist(artist.into()).with_album(String::new()).with_duration_ms(200_000).with_track(None)
}

pub fn playing(song: Song, position_ms: u64) -> Now {
    Now::new()
        .with_player(Some(Player::new().with_id("p1".into()).with_name("Tape".into()).with_app("tape.exe".into()).with_browser(false).with_playing(true)))
        .with_song(Some(song))
        .with_place(Place::new().with_position_ms(position_ms).with_at_ms(START as i64).with_rate(1.0).with_clock(Clock::Player).with_from_start(true))
        .with_can(Can::new().with_seek(true))
        .with_cover(false)
}

pub struct Desk {
    pub fake: Fake<Lyrics>,
    pub web: Arc<Web>,
    pub fs: Arc<FakeFs>,
    pub secrets: Arc<FakeSecrets>,
    pub deck: Arc<Deck>,
    pub island: Arc<FakeIsland>,
}

pub fn page() -> Surface {
    Surface::page(PAGE)
}

pub type Settings<'a> = &'a [(&'a str, Value)];

impl Desk {
    pub fn with(
        settings: Settings<'_>,
        ready: impl FnOnce(&FakeFs, &Web, &FakeSecrets),
        make: impl FnOnce(Fake<Lyrics>) -> Fake<Lyrics>,
    ) -> Self {
        Self::without_text(settings, ready, |fake| make(fake.serve::<TextV1>(Arc::new(FakeText::default()))))
    }

    pub fn without_text(
        settings: Settings<'_>,
        ready: impl FnOnce(&FakeFs, &Web, &FakeSecrets),
        make: impl FnOnce(Fake<Lyrics>) -> Fake<Lyrics>,
    ) -> Self {
        let (web, fs, secrets) = (Arc::new(Web::default()), Arc::new(FakeFs::default()), Arc::new(FakeSecrets::default()));
        let (deck, island) = (Arc::new(Deck::default()), Arc::new(FakeIsland::default()));
        ready(&fs, &web, &secrets);
        let mut fake = Fake::<Lyrics>::new().manifest(CARGO).at(START).setting("lyricsAdaptiveLead", false);
        for (key, value) in settings {
            fake = fake.setting(key, value.clone());
        }
        let fake = make(fake)
            .serve::<NetV1>(web.clone())
            .serve::<FsV1>(fs.clone())
            .serve::<SecretsV1>(secrets.clone())
            .serve::<MediaV1>(deck.clone())
            .serve::<IslandV1>(island.clone())
            .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
            .start();
        Self { fake, web, fs, secrets, deck, island }
    }

    pub fn new(settings: Settings<'_>) -> Self {
        Self::with(settings, |_, _, _| {}, |fake| fake)
    }

    pub fn lrclib(settings: Settings<'_>, lrc: &str) -> Self {
        let desk = Self::with(settings, |_, _, _| {}, |fake| fake.setting("lyricsChinese", "off"));
        desk.web.route("lrclib.net/api/get", 200, serde_json::json!({ "syncedLyrics": lrc }));
        desk
    }

    pub fn play(&mut self, now: &Now) {
        assert_eq!(self.fake.emit(MediaV1::now(), now), 1);
    }

    pub fn trail(&self) -> Option<Trail> {
        self.fake.trail(bar::ID)
    }

    pub fn line(&self) -> Option<String> {
        self.trail().map(|trail| trail.text)
    }

    pub fn waits(&self) -> Vec<u64> {
        let waits = self.fake.calls().iter().filter(|call| call.method == "wait");
        waits.map(|call| call.body["millis"].as_u64().unwrap()).collect()
    }

    pub fn after(&mut self, millis: u64) {
        let wait = self.fake.calls().iter().find(|call| call.method == "wait" && call.body["millis"] == millis);
        let id = wait.unwrap_or_else(|| panic!("nobody waits {millis} ms")).id;
        self.fake.pass(millis);
        self.fake.reply(id, &());
    }

    pub fn rested(&mut self) -> usize {
        let mut turns = 0;
        while let Some(id) = self.fake.calls().iter().find(|call| call.method == "wait" && call.body["millis"] == 0).map(|call| call.id) {
            self.fake.reply(id, &());
            turns += 1;
            assert!(turns < 20, "it never ends");
        }
        turns
    }

    pub fn texts(&mut self) -> String {
        self.fake.texts(&page()).join("\n")
    }

    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.fake.change_settings(BTreeMap::from([(key.to_owned(), value.into())]));
    }

    pub fn act(&mut self, act: &lyrics::Act, value: Option<Value>) {
        let action = fuyu_plugin::view::Action::of(act);
        self.fake.act(&page(), UserAct::new(action).with_value(value));
    }
}
