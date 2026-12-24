mod rule;
mod service;
#[cfg(any(windows, test))]
mod wav;

#[cfg(windows)]
#[path = "decode/win.rs"]
mod decode;
#[cfg(windows)]
#[path = "endpoint/win.rs"]
mod endpoint;
#[cfg(windows)]
#[path = "player/win.rs"]
mod player;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use serde_json::Value;
use std::{
    path::Path,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

use app_system_base::{
    Error, Result, events::Events, fanout::Fanout, owned::Owned, path::from_slash,
    subscription::Subscription,
};
use fuyu_system_sound::audio::{MAX_ID, MAX_PLAYING, Mute, Play, SERVICE, SetVolume, Stop, Volume};

pub use service::AudioService;

const STATE: &str = "volume";

pub type Report = Box<dyn FnMut(Volume) + Send>;
pub type Finished = Box<dyn FnOnce() + Send>;

pub trait Device: Send + Sync {
    fn read(&self) -> Result<Volume>;
    fn set_level(&self, level: f32) -> Result<()>;
    fn set_muted(&self, muted: bool) -> Result<()>;
    fn watch(&self, report: Report) -> Result<Subscription>;
    fn play(
        &self,
        path: &Path,
        volume: f32,
        looping: bool,
        finished: Finished,
    ) -> Result<Subscription>;
}

struct Playing {
    generation: u64,
    _sound: Option<Subscription>,
}

pub struct Audio {
    device: Arc<dyn Device>,
    volume: Fanout,
    playing: Arc<Owned<Playing>>,
    generations: AtomicU64,
    changing: Mutex<()>,
}

impl Audio {
    pub fn new(device: Arc<dyn Device>, events: Arc<dyn Events>) -> Self {
        Self {
            device,
            volume: Fanout::new(SERVICE, events),
            playing: Arc::new(Owned::default()),
            generations: AtomicU64::new(0),
            changing: Mutex::new(()),
        }
    }

    pub fn volume(&self) -> Result<Volume> {
        self.device.read()
    }

    pub fn set_volume(&self, request: SetVolume) -> Result<()> {
        if !request.level.is_finite() {
            return Err(Error::invalid("the volume is not a number"));
        }
        let level = request.level.clamp(0.0, 1.0);
        let _one_at_a_time = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let before = self.device.read().ok();
        self.device.set_level(level)?;
        if rule::should_unmute(before, level, request.from) {
            self.device.set_muted(false)?;
        }
        Ok(())
    }

    pub fn mute(&self, request: Mute) -> Result<()> {
        let _one_at_a_time = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        self.device.set_muted(request.muted)
    }

    pub fn subscribe(&self, owner: &str) -> Result<Subscription> {
        let device = Arc::clone(&self.device);
        self.volume.subscribe_state(
            owner,
            STATE,
            || self.device.read().ok().and_then(published),
            move |outlet| {
                device.watch(Box::new(move |now| {
                    if let Some(body) = published(now) {
                        outlet.publish(STATE, body);
                    }
                }))
            },
        )
    }

    pub fn play(&self, owner: &str, request: Play) -> Result<()> {
        if request.id.is_empty() || request.id.len() > MAX_ID {
            return Err(Error::invalid("the sound id is empty or too long"));
        }
        if !request.volume.is_finite() {
            return Err(Error::invalid("the volume is not a number"));
        }
        let replaced = self.playing.remove(owner, &request.id);
        drop(replaced);
        if self.playing.count(owner) >= MAX_PLAYING {
            return Err(Error::busy("too many sounds are playing"));
        }
        let generation = self.generations.fetch_add(1, Ordering::SeqCst);
        let placeholder = Playing {
            generation,
            _sound: None,
        };
        self.playing.insert(owner, &request.id, placeholder);
        let playing = Arc::clone(&self.playing);
        let (finished_owner, finished_id) = (owner.to_owned(), request.id.clone());
        let finished: Finished = Box::new(move || {
            forget(&playing, &finished_owner, &finished_id, generation);
        });
        let path = from_slash(&request.path);
        let volume = request.volume.clamp(0.0, 1.0);
        match self.device.play(&path, volume, request.looping, finished) {
            Ok(sound) => {
                let mut sound = Some(sound);
                self.playing.with(owner, &request.id, |entry| {
                    if entry.generation == generation {
                        entry._sound = sound.take();
                    }
                });
                drop(sound);
                Ok(())
            }
            Err(error) => {
                forget(&self.playing, owner, &request.id, generation);
                Err(error)
            }
        }
    }

    pub fn stop(&self, owner: &str, request: &Stop) {
        let stopped = self.playing.remove(owner, &request.id);
        drop(stopped);
    }

    pub fn release(&self, owner: &str) {
        let stopped = self.playing.release(owner);
        drop(stopped);
    }

    pub fn playing(&self, owner: &str) -> usize {
        self.playing.count(owner)
    }
}

fn published(volume: Volume) -> Option<Value> {
    let level = rule::percent(volume.level) as f32 / 100.0;
    serde_json::to_value(Volume { level, ..volume }).ok()
}

fn forget(playing: &Owned<Playing>, owner: &str, id: &str, generation: u64) {
    let same = playing.with(owner, id, |entry| entry.generation == generation);
    if same == Some(true) {
        let done = playing.remove(owner, id);
        drop(done);
    }
}

#[cfg(test)]
mod tests;
