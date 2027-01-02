mod outputs;
mod rule;
mod service;
mod wav;

#[cfg(windows)]
#[path = "decode/win.rs"]
mod decode;
#[cfg(windows)]
#[path = "endpoint/win.rs"]
mod endpoint;
#[cfg(windows)]
#[path = "endpoint/follow.rs"]
mod follow;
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

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use app_system_base::{
    Error, Result,
    contract::Out,
    flow::{Flow, Latest, hold},
    owned::Owned,
    path::from_slash,
    place::{self, Places},
    subscription::Subscription,
    trace::Touch,
};
use fuyu_system_sound::audio::{
    MAX_ID, MAX_PLAYING, Mute, Output, Play, SetOutput, SetVolume, Stop, Volume, chime,
};

pub use service::AudioService;

pub type Report = Box<dyn FnMut(Volume) + Send>;
pub type OutputsReport = Box<dyn FnMut(Vec<Output>) + Send>;
pub type Finished = Box<dyn FnOnce() + Send>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playback {
    pub volume: f32,
    pub fade_in_ms: u32,
    pub looping: bool,
    pub limit: Option<Duration>,
}

impl Playback {
    fn plain(volume: f32, looping: bool) -> Self {
        Self { volume: volume.clamp(0.0, 1.0), fade_in_ms: 0, looping, limit: None }
    }

    fn initial(self) -> f32 {
        if self.fade_in_ms == 0 { self.volume } else { 0.0 }
    }
}

pub trait Device: Send + Sync {
    fn read(&self) -> Result<Volume>;
    fn set_level(&self, level: f32) -> Result<()>;
    fn set_muted(&self, muted: bool) -> Result<()>;
    fn watch(&self, report: Report) -> Result<Subscription>;
    fn outputs(&self) -> Result<Vec<Output>> {
        Err(Error::unsupported("audio outputs are unavailable"))
    }
    fn set_output(&self, _id: &str) -> Result<()> {
        Err(Error::unsupported("switching audio output is unavailable"))
    }
    fn watch_outputs(&self, _report: OutputsReport) -> Result<Subscription> {
        Err(Error::unsupported("watching audio outputs is unavailable"))
    }
    fn play(
        &self,
        path: &Path,
        volume: f32,
        looping: bool,
        finished: Finished,
    ) -> Result<Subscription>;
    fn play_with(
        &self,
        path: &Path,
        playback: Playback,
        finished: Finished,
    ) -> Result<Subscription> {
        if playback.fade_in_ms != 0 || playback.limit.is_some() {
            return Err(Error::unsupported("this player cannot fade or limit a sound"));
        }
        self.play(path, playback.volume, playback.looping, finished)
    }
}

pub trait SoundLibrary: Send + Sync {
    fn resolve(&self, name: &str) -> Result<PathBuf>;
}

impl<F> SoundLibrary for F
where
    F: Fn(&str) -> Result<PathBuf> + Send + Sync,
{
    fn resolve(&self, name: &str) -> Result<PathBuf> {
        self(name)
    }
}

struct Playing {
    generation: u64,
    _sound: Option<Subscription>,
}

pub struct Audio {
    device: Arc<dyn Device>,
    library: OnceLock<Arc<dyn SoundLibrary>>,
    places: Option<Places>,
    playing: Arc<Owned<Playing>>,
    generations: AtomicU64,
    changing: Mutex<()>,
}

impl Audio {
    pub fn new(device: Arc<dyn Device>) -> Self {
        Self {
            device,
            library: OnceLock::new(),
            places: None,
            playing: Arc::new(Owned::default()),
            generations: AtomicU64::new(0),
            changing: Mutex::new(()),
        }
    }

    pub fn with_places(mut self, places: Places) -> Self {
        self.places = Some(places);
        self
    }

    pub fn with_library(device: Arc<dyn Device>, library: impl SoundLibrary + 'static) -> Self {
        let audio = Self::new(device);
        drop(audio.library.set(Arc::new(library)));
        audio
    }

    pub fn set_library(&self, library: impl SoundLibrary + 'static) {
        drop(self.library.set(Arc::new(library)));
    }

    pub fn wav_duration(bytes: &[u8]) -> Option<Duration> {
        let pcm = wav::Pcm::parse(bytes)?;
        let rate = u64::from(pcm.sample_rate).checked_mul(u64::from(pcm.block()))?;
        (rate > 0).then(|| Duration::from_secs_f64(pcm.data.len() as f64 / rate as f64))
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

    pub fn watch(&self, out: Out<Volume>) -> Flow {
        let device = Arc::clone(&self.device);
        hold(move || {
            let latest = Latest::new(out);
            let heard = Arc::clone(&latest);
            let watch = device.watch(Box::new(move |now| heard.publish(published(now))))?;
            latest.publish_with(|| device.read().ok().map(published));
            Ok(watch)
        })
    }

    pub fn outputs(&self) -> Result<Vec<Output>> {
        self.device.outputs()
    }

    pub fn set_output(&self, request: SetOutput) -> Result<()> {
        if request.id.is_empty() || request.id.contains('\0') {
            return Err(Error::invalid("the output id is empty"));
        }
        let _one_at_a_time = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        self.device.set_output(&request.id)
    }

    pub fn watch_outputs(&self, out: Out<Vec<Output>>) -> Flow {
        let device = Arc::clone(&self.device);
        hold(move || {
            let latest = Latest::new(out);
            let heard = Arc::clone(&latest);
            let watch = device.watch_outputs(Box::new(move |now| heard.publish(now)))?;
            latest.publish_with(|| device.outputs().ok());
            Ok(watch)
        })
    }

    pub fn play(&self, owner: &str, request: Play) -> Result<()> {
        self.play_for(owner, request, None, Box::new(|| {}))
    }

    pub fn play_for(
        &self,
        owner: &str,
        request: Play,
        limit: Option<Duration>,
        ended: Finished,
    ) -> Result<()> {
        if request.id.is_empty() || request.id.len() > MAX_ID {
            return Err(Error::invalid("the sound id is empty or too long"));
        }
        if !request.volume.is_finite() {
            return Err(Error::invalid("the volume is not a number"));
        }
        let path = self.resolve_path(owner, &request.path)?;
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
        let playing = Arc::downgrade(&self.playing);
        let (finished_owner, finished_id) = (owner.to_owned(), request.id.clone());
        let finished: Finished = Box::new(move || {
            if let Some(playing) = playing.upgrade()
                && forget(&playing, &finished_owner, &finished_id, generation)
            {
                ended();
            }
        });
        let playback = Playback {
            volume: request.volume.clamp(0.0, 1.0),
            fade_in_ms: request.fade_in_ms,
            looping: request.looping,
            limit,
        };
        match self.device.play_with(&path, playback, finished) {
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

    fn resolve_path(&self, owner: &str, path: &str) -> Result<PathBuf> {
        if let Some(name) = path.strip_prefix(chime::PREFIX) {
            if !valid_chime_name(name) {
                return Err(Error::not_found(format!("no such sound: {name}")));
            }
            let Some(library) = self.library.get() else {
                return Err(Error::not_found(format!("no such sound: {name}")));
            };
            return library.resolve(name);
        }
        let Some(places) = &self.places else {
            return Ok(from_slash(path));
        };
        let place = places.follow(owner, path, Touch::Read)?;
        let meta =
            std::fs::metadata(&place.path).map_err(|error| place::failed(&place.path, &error))?;
        if !meta.is_file() {
            return Err(Error::not_found("cannot read the sound file"));
        }
        Ok(place.path)
    }
}

fn valid_chime_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && !name.contains(':')
        && !name.contains('\0')
}

fn published(volume: Volume) -> Volume {
    let level = rule::percent(volume.level) as f32 / 100.0;
    volume.with_level(level)
}

fn forget(playing: &Owned<Playing>, owner: &str, id: &str, generation: u64) -> bool {
    let done = playing.remove_if(owner, id, |entry| entry.generation == generation);
    done.is_some()
}

#[cfg(test)]
mod tests;
