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
    App::new(file.trim_end_matches(".exe").to_owned(), file.to_owned(), format!("C:\\Apps\\{file}"), false)
}

pub fn window(file: &str, pid: u32, title: &str) -> Window {
    let bounds = Bounds::default();
    Window::new(u64::from(pid), title.to_owned(), pid, bounds, false, false).with_app(Some(app(file)))
}

pub fn sounding(program: &str, pid: u32, audible: bool) -> Sounding {
    Sounding::new().with_pid(pid).with_program(program.to_owned()).with_audible(audible)
}

pub fn all() -> Can {
    Can::new().with_play_pause(true).with_next(true).with_previous(true).with_seek(true).with_shuffle(false).with_repeat(false)
}

pub fn session(app: &str, title: &str, playing: bool) -> Session {
    Session::new()
        .with_id(app.to_owned())
        .with_app(app.to_owned())
        .with_playback(if playing { Playback::Playing } else { Playback::Paused })
        .with_track(Track::new().with_title(title.to_owned()).with_artist("纸船乐队".to_owned()).with_album("雨天集".to_owned()).with_id(None))
        .with_timeline(Some(Timeline::new().with_position_ms(60_000).with_at_ms(NOW as i64).with_duration_ms(200_000).with_rate(1.0)))
        .with_can(all())
}

pub fn untimed(app: &str, title: &str, playing: bool) -> Session {
    session(app, title, playing).with_timeline(None)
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
        assert_eq!(fake.emit(MediaSessionV1::sessions(), &Sessions::new().with_sessions(sessions).with_known(true)), 1);
    }

    pub fn cover(&self) -> u64 {
        let blob = self.blob.put(OWN, vec![1, 2, 3]);
        self.media.set_artwork(Some(Artwork::new().with_blob(blob).with_size(3)));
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
    let act = fuyu_plugin::api::UserAct::new(fuyu_plugin::view::Action::of(&act));
    fake.act(&page(), act);
}

pub fn title(fake: &Fake<Music>) -> Option<String> {
    fake.trail(music::PLAYING).map(|trail| trail.text)
}

pub fn has(fake: &mut Fake<Music>, wanted: &str) -> bool {
    fake.texts(&page()).iter().any(|text| text.contains(wanted))
}
