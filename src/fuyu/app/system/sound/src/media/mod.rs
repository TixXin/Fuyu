#[cfg(any(target_os = "macos", test))]
mod apple;
mod board;
mod names;
#[cfg(any(windows, test))]
mod number;
mod retry;
mod service;
mod sounding;
mod timeline;
mod worker;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
#[path = "outputs/win.rs"]
mod outputs;
#[cfg(target_os = "macos")]
#[path = "outputs/mac.rs"]
mod outputs;
#[cfg(windows)]
#[path = "sessions/win.rs"]
mod sessions;
#[cfg(windows)]
mod win;
#[cfg(target_os = "macos")]
pub use mac::System;
#[cfg(windows)]
pub use win::System;

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use app_system_base::{
    Error, Result,
    contract::Out,
    flow::{Flow, Latest, hold},
};
use fuyu_system_sound::media_session::{
    Can, Key, MAX_ARTWORK, Playback, Repeat, Sessions, Sounding, Track,
};

use sounding::{Audible, Own};
use worker::Crew;

pub use service::MediaService;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Sessions,
    Song(u64),
    Playing(u64),
    Lost,
}

pub type Hear = Arc<dyn Fn(Signal) + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub key: u64,
    pub app: String,
    pub current: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Song {
    pub track: Track,
    pub artwork: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reported {
    pub position_ms: u64,
    pub duration_ms: u64,
    pub at_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Playing {
    pub playback: Playback,
    pub can: Can,
    pub shuffle: Option<bool>,
    pub repeat: Option<Repeat>,
    pub rate: f64,
    pub timeline: Option<Reported>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    PlayPause,
    Next,
    Previous,
    Seek(u64),
    Shuffle(bool),
    Repeat(Repeat),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Trouble {
    Lost(String),
    Refused(Error),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Output {
    pub pid: u32,
    pub active: bool,
    pub peak: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
}

pub trait Players {
    fn list(&mut self) -> std::result::Result<Vec<Found>, Trouble>;
    fn song(&mut self, key: u64) -> std::result::Result<Song, Trouble>;
    fn playing(&mut self, key: u64) -> std::result::Result<Playing, Trouble>;
    fn picture(&mut self, key: u64) -> std::result::Result<Option<Vec<u8>>, Trouble>;
    fn act(&mut self, key: u64, act: Act) -> std::result::Result<bool, Trouble>;
    fn silent(&self) -> bool {
        false
    }
}

pub trait Device: Send + Sync {
    fn open(&self, hear: Hear) -> std::result::Result<Box<dyn Players>, Trouble>;
    fn press(&self, key: Key) -> Result<()>;
    fn outputs(&self) -> Result<Vec<Output>>;
    fn programs(&self) -> Result<Vec<Program>>;
}

#[derive(Debug, Clone, Copy)]
pub struct Pace {
    pub coalesce: Duration,
    pub first_retry: Duration,
    pub longest_retry: Duration,
    pub stable: Duration,
    pub check: Duration,
    pub call: Duration,
    pub linger: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            coalesce: Duration::from_millis(80),
            first_retry: Duration::from_secs(1),
            longest_retry: Duration::from_secs(60),
            stable: Duration::from_secs(30),
            check: Duration::from_secs(5),
            call: Duration::from_secs(3),
            linger: Duration::from_secs(5),
        }
    }
}

pub struct Media {
    device: Arc<dyn Device>,
    crew: Arc<Crew>,
    audible: Mutex<Audible>,
    own: Own,
}

impl Media {
    pub fn new(device: Arc<dyn Device>) -> Self {
        Self::with_pace(device, Pace::default())
    }

    pub fn with_pace(device: Arc<dyn Device>, pace: Pace) -> Self {
        let own = Own::this();
        Self {
            crew: Crew::new(Arc::clone(&device), pace, own.clone()),
            device,
            audible: Mutex::default(),
            own,
        }
    }

    pub fn sessions(&self) -> Result<Sessions> {
        if let Some(shown) = self.crew.shown() {
            return Ok(shown);
        }
        self.crew.call(|desk| Ok(desk.sessions()))
    }

    pub fn watch(&self, out: Out<Sessions>) -> Flow {
        let crew = Arc::clone(&self.crew);
        hold(move || Ok(crew.listen(Latest::new(out))))
    }

    pub fn act(&self, id: &str, act: Act) -> Result<()> {
        let id = id.to_owned();
        self.crew.call(move |desk| desk.act(&id, act))
    }

    pub fn picture(&self, id: &str) -> Result<Option<Vec<u8>>> {
        let id = id.to_owned();
        let picture = self.crew.call(move |desk| desk.picture(&id))?;
        Ok(picture.filter(|bytes| !bytes.is_empty() && bytes.len() as u64 <= MAX_ARTWORK))
    }

    pub fn press(&self, key: Key) -> Result<()> {
        self.device.press(key)
    }

    pub fn sounding(&self) -> Result<Vec<Sounding>> {
        let outputs = self.device.outputs()?;
        if outputs.is_empty() {
            return Ok(Vec::new());
        }
        let programs = self.device.programs()?;
        let sessions = self.sessions().unwrap_or_default().sessions;
        let apps: Vec<String> = sessions.into_iter().map(|one| one.app).collect();
        let now = app_system_base::clock::wall_ms();
        let mut audible = self.audible.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(sounding::sounding(
            &outputs,
            &programs,
            &self.own,
            &apps,
            &mut audible,
            now,
        ))
    }

    pub fn is_working(&self) -> bool {
        self.crew.is_working()
    }
}

#[cfg(test)]
mod tests;
