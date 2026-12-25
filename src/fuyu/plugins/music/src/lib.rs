pub mod clock;
pub mod control;
mod cover;
mod follow;
mod gallery;
mod listen;
mod notice;
mod old;
mod page;
pub mod pick;
pub mod players;
mod serve;
pub mod sounds;
pub mod source;
pub mod titles;
mod uses;
pub mod widget;

use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use fuyu_contracts_island::Open;
use fuyu_contracts_media::media::{MediaV1, Now};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::Trail;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts, Watch};
use fuyu_system_desktop::windows::Window;
use fuyu_system_sound::media_session::{Session, Sessions};
use serde::{Deserialize, Serialize};

use crate::clock::Clock;
use crate::control::{Command, Intent};
use crate::cover::Covers;
use crate::gallery::Gallery;
use crate::listen::Listening;
use crate::notice::Notice;
use crate::pick::{Entry, Last};
use crate::players::Custom;
use crate::serve::{Service, Shared};
use crate::sounds::Sounds;
use crate::source::Source;
use crate::uses::{BlobCalls, IslandCalls, SessionCalls};

pub const PAGE: &str = "main";
pub const PLAYING: &str = "playing";
pub const SONG: &str = "song";
pub const ADD: &str = "add";
pub const PLAYERS: &str = "players";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Music {
    book: Vec<Entry>,
    custom: Vec<Custom>,
    last: Option<Last>,
    #[serde(skip_serializing_if = "old::is_false")]
    imported: bool,
    #[serde(skip)]
    watch: Option<Watch>,
    #[serde(skip)]
    front: Option<Watch>,
    #[serde(skip)]
    front_ms: u64,
    #[serde(skip)]
    known: bool,
    #[serde(skip)]
    sessions: Vec<Session>,
    #[serde(skip)]
    sounds: Sounds,
    #[serde(skip)]
    listening: Listening,
    #[serde(skip)]
    listened: bool,
    #[serde(skip)]
    turns: Arc<AtomicU64>,
    #[serde(skip)]
    sources: Vec<Source>,
    #[serde(skip)]
    clocks: Vec<(String, Clock)>,
    #[serde(skip)]
    picked: Option<String>,
    #[serde(skip)]
    was_playing: Vec<String>,
    #[serde(skip)]
    emptied: bool,
    #[serde(skip)]
    now: Now,
    #[serde(skip)]
    intent: Option<Intent>,
    #[serde(skip)]
    pending: bool,
    #[serde(skip)]
    waiting: Option<(Command, u64)>,
    #[serde(skip)]
    problem: Option<String>,
    #[serde(skip)]
    choosing: bool,
    #[serde(skip)]
    covers: Covers,
    #[serde(skip)]
    gallery: Gallery,
    #[serde(skip)]
    notice: Notice,
    #[serde(skip)]
    trail: Option<Trail>,
    #[serde(skip)]
    holding: bool,
    #[serde(skip)]
    shared: Shared,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Press(Command),
    Seek,
    Choosing(bool),
    Pick(String),
    Sort,
    Remove(String),
    Add,
    AddThis(String),
    Page,
    #[serde(skip)]
    OldRead(Result<Option<old::Found>, Failure>),
    #[serde(skip)]
    Sessions(Sessions),
    #[serde(skip)]
    Sounds(u64, Option<Sounds>),
    #[serde(skip)]
    Front(Option<Window>),
    #[serde(skip)]
    Done(String, Result<(), Failure>),
    #[serde(skip)]
    Expect(String, Command),
    #[serde(skip)]
    Missed(String),
    #[serde(skip)]
    Align(String, u64),
    #[serde(skip)]
    Settle,
    #[serde(skip)]
    Cover(String, Option<u64>),
    #[serde(skip)]
    Lent(String, u64),
    #[serde(skip)]
    Pictured(String, Option<u64>),
    #[serde(skip)]
    Announce(u64, bool),
}

impl Plugin for Music {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.point == Point::Widget { widget::widget(self, env.frame().height, env) } else { page::page(self, env) }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.provide::<MediaV1>(Arc::new(Service {
            handle: cx.handle(),
            shared: self.shared.clone(),
            sessions: cx.service::<SessionCalls>(),
            blob: cx.service::<BlobCalls>(),
        }));
        cx.publish(MediaV1::now(), &self.now);
        cx.hide_trail(PLAYING);
        self.import(cx);
        self.switch(cx);
        self.update(false, cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.switch(cx);
        self.update(false, cx);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if !visible && surface.point == Point::IslandPage {
            self.choosing = false;
        }
        self.update(false, cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        match command {
            "play-pause" => self.ask(Command::PlayPause, cx),
            "next" => self.ask(Command::Next, cx),
            "previous" => self.ask(Command::Previous, cx),
            "show" => cx.banner(SONG, &notice::banner(&self.now, self.covers.current(), cx)),
            _ => {}
        }
        self.update(false, cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        let mut moved = false;
        match act {
            Act::Press(command) => self.press(command, cx),
            Act::Seek => {
                if let Some(position_ms) = cx.value::<f64>() {
                    self.press(Command::Seek(position_ms.max(0.0) as u64), cx);
                    moved = true;
                }
            }
            Act::Choosing(on) => self.choosing = on,
            Act::Pick(app) => self.pick(&app),
            Act::Sort => {
                if let (Some(row), Some(before)) = (cx.row().map(str::to_owned), cx.value::<Option<String>>()) {
                    pick::reorder(&mut self.book, &row, before.as_deref());
                }
            }
            Act::Remove(app) => self.remove(&app, cx),
            Act::Add => {
                if let Some(text) = cx.value::<String>() {
                    self.add(&text, cx);
                }
            }
            Act::AddThis(program) => self.add(&program, cx),
            Act::Page => {
                let island = cx.service::<IslandCalls>();
                cx.send(async move { island.open(Caller::default(), Open { page: PAGE.to_owned() }).await });
            }
            Act::OldRead(found) => self.old_read(found, cx),
            Act::Sessions(sessions) => self.told(sessions, cx),
            Act::Sounds(turn, sounds) => self.heard(turn, sounds, cx),
            Act::Front(window) => self.fronted(window.as_ref(), cx),
            Act::Done(id, done) => {
                self.pending = false;
                if let Err(failure) = done {
                    self.missed(&id, cx);
                    self.problem = Some(follow::reason(&failure, cx));
                    moved = true;
                }
            }
            Act::Expect(id, command) => {
                self.expect(&id, command, cx);
                moved = matches!(command, Command::Seek(_));
            }
            Act::Missed(id) => {
                self.missed(&id, cx);
                moved = true;
            }
            Act::Align(id, position_ms) => {
                if let Some(clock) = follow::clock(&mut self.clocks, &id) {
                    clock.align(position_ms, cx.now_ms());
                    moved = true;
                }
            }
            Act::Settle => {}
            Act::Cover(key, blob) => self.covers.found(&key, blob, cx),
            Act::Lent(key, blob) => self.covers.lent(key, blob, cx),
            Act::Pictured(key, blob) => self.gallery.found(key, blob, cx),
            Act::Announce(turn, in_front) => {
                if !in_front && self.notice.is_due(turn, &self.now) {
                    cx.banner(SONG, &notice::banner(&self.now, self.covers.current(), cx));
                }
            }
        }
        self.update(moved, cx);
    }
}

fuyu_plugin::export!(Music);
