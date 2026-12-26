mod common;

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use common::{NOW, OWN, World, session, untimed};
use fuyu_contracts_media::media::{Clock, Cover, MediaV1, Now, Player, Seek, Target};
use fuyu_plugin::view::{Node, check};
use fuyu_plugin::{Point, Runtime, Surface};
use fuyu_plugin::api::{Caller, Contract, Failure, Frame, Inbound, Outbound, PROTOCOL, Parts, Start, Wire, raw, read_batch};
use fuyu_system_base::blob::{Blob, BlobV1, Id};
use fuyu_system_desktop::windows::WindowsV1;
use fuyu_system_sound::media_session::{Done, MediaSessionV1, Session, Sessions};
use music::Music;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

const A: &str = "cloudmusic.exe";
const B: &str = "Spotify.exe";
const OTHER: &str = "@someone/else";

struct Desk {
    world: World,
    runtime: Runtime<Music>,
    services: BTreeMap<&'static str, Arc<dyn Wire>>,
    inbox: VecDeque<Inbound>,
    watch: u64,
    done: Option<Result<Value, Failure>>,
    published: Vec<Now>,
}

impl Desk {
    fn new(sessions: Vec<Session>) -> Self {
        let world = World::default();
        let services = BTreeMap::from([
            (MediaSessionV1::NAME, MediaSessionV1::serve(world.media.clone())),
            (WindowsV1::NAME, WindowsV1::serve(world.windows.clone())),
            (BlobV1::NAME, BlobV1::serve(world.blob.clone())),
        ]);
        let mut runtime = Runtime::default();
        runtime.set_clock(NOW);
        let mut desk = Self { world, runtime, services, inbox: VecDeque::new(), watch: 0, done: None, published: Vec::new() };
        desk.send(Inbound::Start(Box::new(Start {
            id: 1,
            protocol: PROTOCOL,
            memory: None,
            locale: "zh-CN".to_owned(),
            settings: BTreeMap::from([("musicEnabled".to_owned(), json!(true))]),
            state: None,
            utc_offset_min: 480,
            data_dir: String::new(),
            system: "windows".to_owned(),
        })));
        desk.play(sessions);
        desk
    }

    fn play(&mut self, sessions: Vec<Session>) {
        self.world.media.set(sessions.clone());
        let body = raw(&Sessions { sessions, known: true }).unwrap();
        self.send(Inbound::Signal { watch: self.watch, seq: 0, body });
    }

    fn send(&mut self, message: Inbound) {
        self.inbox.push_back(message);
        while let Some(message) = self.inbox.pop_front() {
            let batch = serde_json::to_vec(&[message]).unwrap();
            let out = serde_json::to_vec(&self.runtime.turn(read_batch(&batch))).unwrap();
            for message in read_batch::<Outbound>(&out) {
                self.take(message.unwrap());
            }
        }
    }

    fn take(&mut self, message: Outbound) {
        match message {
            Outbound::Done { body, .. } => self.done = Some(Ok(serde_json::from_str(body.get()).unwrap())),
            Outbound::Failed { failure, .. } => self.done = Some(Err(failure)),
            Outbound::Watch { id, service, .. } if service == MediaSessionV1::NAME => self.watch = id,
            Outbound::Publish { body, .. } => self.published.push(serde_json::from_str(body.get()).unwrap()),
            Outbound::Call { id, service, method, body, .. } => {
                let Some(wire) = self.services.get(service.as_str()).cloned() else { return };
                let answer = wire.call(Caller::of(&Arc::from(OWN)), &method, body.get().as_bytes().to_vec(), Parts::new(Arc::new(|_| {})));
                self.inbox.push_back(match now(answer) {
                    Ok(body) => Inbound::Done { id, body: raw(&serde_json::from_slice::<Value>(&body).unwrap()).unwrap() },
                    Err(failure) => Inbound::Failed { id, failure },
                });
            }
            _ => {}
        }
    }

    fn call<T: DeserializeOwned>(&mut self, method: &str, request: &impl Serialize) -> Result<T, String> {
        self.done = None;
        let (service, body) = (MediaV1::NAME.to_owned(), raw(request).unwrap());
        self.send(Inbound::Call { id: 9_000, service, method: method.to_owned(), body, caller: vec![OTHER.to_owned()] });
        let done = self.done.take().expect("an answer");
        done.map(|value| serde_json::from_value(value).unwrap()).map_err(|failure| failure.code)
    }

    fn now(&mut self) -> Now {
        self.call("now", &()).unwrap()
    }
}

fn now<T>(mut answer: std::pin::Pin<Box<impl Future<Output = T> + ?Sized>>) -> T {
    let Poll::Ready(done) = answer.as_mut().poll(&mut Context::from_waker(Waker::noop())) else { panic!("it waits") };
    done
}

fn on(player: &str) -> Target {
    Target { player: Some(player.to_owned()) }
}

#[test]
fn others_see_the_song_and_every_player() {
    let mut desk = Desk::new(vec![session(A, "雨伞 - 网易云音乐", true), session(B, "灯塔", false)]);
    let seen = desk.now();
    let (player, song) = (seen.player.unwrap(), seen.song.unwrap());
    assert_eq!((player.name.as_str(), player.app.as_str(), player.playing, player.browser), ("网易云音乐", A, true, false));
    assert_eq!((song.title.as_str(), song.artist.as_str(), song.album.as_str(), song.duration_ms), ("雨伞", "纸船乐队", "雨天集", 200_000));
    assert_eq!((seen.place.position_ms, seen.place.clock), (60_000, Clock::Player));
    let players: Vec<Player> = desk.call("players", &()).unwrap();
    assert_eq!(players.iter().map(|player| player.id.as_str()).collect::<Vec<_>>(), [A, B]);
}

#[test]
fn it_is_published_only_when_something_happened() {
    let mut desk = Desk::new(vec![session(A, "雨伞", true)]);
    let before = desk.published.len();
    desk.play(vec![session(A, "雨伞", true)]);
    assert_eq!(desk.published.len(), before);
    desk.runtime.set_clock(NOW + 30_000);
    desk.play(vec![session(A, "雨伞", true)]);
    assert_eq!(desk.published.len(), before, "time that passes is no news");
    desk.play(vec![session(A, "雨伞", false)]);
    assert_eq!(desk.published.len(), before + 1);
    assert_eq!(desk.published.last().unwrap().place.position_ms, 90_000);
}

#[test]
fn a_named_player_is_controlled_and_never_another() {
    let mut desk = Desk::new(vec![session(A, "雨伞", true), session(B, "灯塔", false)]);
    assert_eq!(desk.call::<()>("play_pause", &on(B)), Ok(()));
    assert_eq!(desk.call::<()>("next", &Target::default()), Ok(()));
    assert_eq!(desk.call::<()>("previous", &on("gone.exe")), Err("not-found".to_owned()));
    assert_eq!(desk.world.media.done(), [Done::PlayPause(B.into()), Done::Next(A.into())]);
    let mut fixed = session(A, "雨伞", true);
    fixed.can.seek = false;
    desk.play(vec![fixed]);
    assert_eq!(desk.call::<()>("seek", &Seek { player: None, position_ms: 5 }), Err("unsupported".to_owned()));
    desk.play(vec![]);
    assert_eq!(desk.call::<()>("next", &Target::default()), Err("not-found".to_owned()));
}

#[test]
fn a_jump_from_outside_is_shown_at_once() {
    let mut desk = Desk::new(vec![session(A, "雨伞", true)]);
    assert_eq!(desk.call::<()>("seek", &Seek { player: None, position_ms: 150_000 }), Ok(()));
    assert_eq!(desk.now().place.position_ms, 150_000);
    assert_eq!(desk.published.last().unwrap().place.position_ms, 150_000);
}

#[test]
fn a_counted_song_can_be_put_right() {
    let mut desk = Desk::new(vec![untimed(A, "雨伞", true)]);
    let place = desk.now().place;
    assert_eq!((place.clock, place.from_start), (Clock::Counted, false));
    assert_eq!(desk.call::<()>("align", &Seek { player: None, position_ms: 42_000 }), Ok(()));
    let place = desk.now().place;
    assert_eq!((place.position_ms, place.from_start), (42_000, true));
    assert!(desk.world.media.done().is_empty(), "nothing is sent to the player");
    desk.play(vec![session(A, "灯塔", true)]);
    assert_eq!(desk.call::<()>("align", &Seek::default()), Err("unsupported".to_owned()));
}

#[test]
fn a_cover_is_lent_to_the_one_who_asks() {
    let mut desk = Desk::new(vec![session(A, "雨伞", true)]);
    assert_eq!(desk.call::<Option<Cover>>("cover", &()), Ok(None));
    let blob = desk.world.cover();
    let mut with = session(A, "雨伞", true);
    (with.artwork, with.artwork_version) = (true, 1);
    desk.play(vec![with]);
    assert!(desk.now().cover);
    assert_eq!(desk.call::<Option<Cover>>("cover", &()), Ok(Some(Cover { blob })));
    let size = |desk: &Desk| now(desk.world.blob.size(Caller::of(&Arc::from(OTHER)), Id { id: blob }));
    assert_eq!(size(&desk), Ok(3));
    desk.world.cover();
    assert_eq!(desk.call::<Option<Cover>>("cover", &()), Ok(Some(Cover { blob })), "the same picture is not fetched twice");
}

fn widget(playing: bool, height: u32) -> String {
    let mut desk = Desk::new(vec![session(A, "雨伞", playing)]);
    let surface = Surface::new(Point::Widget, music::widget::WIDGET);
    desk.done = None;
    desk.send(Inbound::Render { id: 9_001, surface, frame: Frame { width: 224, height, dark: true } });
    let drawn = desk.done.take().expect("a widget").expect("no failure");
    check(&serde_json::from_value::<Node>(drawn.clone()).unwrap()).expect("a valid tree");
    drawn.to_string()
}

#[test]
fn only_the_tall_widget_has_a_bar_and_it_walks_by_itself() {
    assert!(!widget(true, 98).contains("progress"));
    assert!(widget(true, 226).contains("until"));
    let paused = widget(false, 226);
    assert!(paused.contains("progress") && !paused.contains("until"), "{paused}");
}
