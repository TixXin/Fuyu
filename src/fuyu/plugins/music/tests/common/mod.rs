#![allow(dead_code)]

use std::sync::Arc;

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::Surface;
use fuyu_plugin::fake::Fake;
use fuyu_system_base::blob::{BlobV1, FakeBlob};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_desktop::apps::App;
use fuyu_system_desktop::windows::{Bounds, FakeWindows, Window, WindowsV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_sound::media_session::{
    Artwork, Can, FakeMediaSession, MediaSessionV1, Playback, Session, Sessions, Sounding, Timeline, Track,
};
use music::{Act, Music, PAGE};

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const OWN: &str = "test-plugin";
pub const NOW: u64 = 1_800_000_000_000;

#[derive(Default)]
pub struct World {
    pub media: Arc<FakeMediaSession>,
    pub windows: Arc<FakeWindows>,
    pub blob: Arc<FakeBlob>,
    pub island: Arc<FakeIsland>,
    pub fs: Arc<FakeFs>,
    pub legacy: Arc<FakeLegacy>,
}

pub fn page() -> Surface {
    Surface::page(PAGE)
}

pub fn app(file: &str) -> App {
    App { name: file.trim_end_matches(".exe").to_owned(), file: file.to_owned(), path: format!("C:\\Apps\\{file}"), own: false }
}

pub fn window(file: &str, pid: u32, title: &str) -> Window {
    let bounds = Bounds::default();
    Window { id: u64::from(pid), title: title.to_owned(), app: Some(app(file)), pid, bounds, minimized: false, maximized: false }
}

pub fn sounding(program: &str, pid: u32, audible: bool) -> Sounding {
    Sounding { pid, program: program.to_owned(), audible }
}

pub fn all() -> Can {
    Can { play_pause: true, next: true, previous: true, seek: true, shuffle: false, repeat: false }
}

pub fn session(app: &str, title: &str, playing: bool) -> Session {
    Session {
        id: app.to_owned(),
        app: app.to_owned(),
        playback: if playing { Playback::Playing } else { Playback::Paused },
        track: Track { title: title.to_owned(), artist: "纸船乐队".to_owned(), album: "雨天集".to_owned(), id: None },
        timeline: Some(Timeline { position_ms: 60_000, at_ms: NOW as i64, duration_ms: 200_000, rate: 1.0 }),
        can: all(),
        ..Session::default()
    }
}

pub fn untimed(app: &str, title: &str, playing: bool) -> Session {
    Session { timeline: None, ..session(app, title, playing) }
}

impl World {
    pub fn builder(&self) -> Fake<Music> {
        Fake::new()
            .manifest(CARGO)
            .at(NOW)
            .serve::<MediaSessionV1>(self.media.clone())
            .serve::<WindowsV1>(self.windows.clone())
            .serve::<BlobV1>(self.blob.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<LegacyV1>(self.legacy.clone())
    }

    pub fn start(&self, sessions: Vec<Session>) -> Fake<Music> {
        let mut fake = self.builder().start();
        self.play(&mut fake, sessions);
        fake
    }

    pub fn play(&self, fake: &mut Fake<Music>, sessions: Vec<Session>) {
        self.media.set(sessions.clone());
        assert_eq!(fake.emit(MediaSessionV1::sessions(), &Sessions { sessions, known: true }), 1);
    }

    pub fn cover(&self) -> u64 {
        let blob = self.blob.put(OWN, vec![1, 2, 3]);
        self.media.set_artwork(Some(Artwork { blob, size: 3 }));
        blob
    }
}

pub fn waits(fake: &Fake<Music>) -> Vec<u64> {
    fake.calls().iter().filter(|call| call.method == "wait").filter_map(|call| call.body["millis"].as_u64()).collect()
}

pub fn ring(fake: &mut Fake<Music>, millis: u64) {
    let due: Vec<u64> =
        fake.calls().iter().filter(|call| call.method == "wait" && call.body["millis"] == millis).map(|call| call.id).collect();
    assert!(!due.is_empty(), "nothing waits {millis} ms, only {:?}", waits(fake));
    for id in due {
        fake.reply(id, &());
    }
}

pub fn act(fake: &mut Fake<Music>, act: Act) {
    let act = fuyu_plugin::api::UserAct { action: fuyu_plugin::view::Action::of(&act), ..Default::default() };
    fake.act(&page(), act);
}

pub fn title(fake: &Fake<Music>) -> Option<String> {
    fake.trail(music::PLAYING).map(|trail| trail.text)
}

pub fn has(fake: &mut Fake<Music>, wanted: &str) -> bool {
    fake.texts(&page()).iter().any(|text| text.contains(wanted))
}
