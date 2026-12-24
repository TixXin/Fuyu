//! `audio/v1`: play sounds, read and set the output volume.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "audio/v1";

/// The most sounds one plugin can play at once.
pub const MAX_PLAYING: usize = 8;
/// The longest sound id, in bytes.
pub const MAX_ID: usize = 128;
/// The largest sound, in bytes after decoding.
pub const MAX_SOUND_BYTES: usize = 32 * 1024 * 1024;

/// The default output device's volume.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Volume {
    /// From 0 to 1.
    pub level: f32,
    /// Whether the output is muted.
    pub muted: bool,
}

fn full() -> f32 {
    1.0
}

/// Play a sound file. Several can play at once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Play {
    /// Chosen by the plugin; playing the same id again replaces the sound.
    pub id: String,
    /// The file, with forward slashes.
    pub path: String,
    /// How loud this sound is, from 0 to 1, on top of the output volume.
    #[serde(default = "full")]
    pub volume: f32,
    /// Start over at the end until stopped.
    #[serde(default)]
    pub looping: bool,
}

/// Stop a sound. Stopping one that already ended is not an error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stop {
    /// The id given to [`Play`].
    pub id: String,
}

/// Set the output volume.
///
/// A muted output is unmuted only when the new level is louder than before, or full.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetVolume {
    /// From 0 to 1.
    pub level: f32,
    /// While a slider is dragged, the level it had before the drag began.
    #[serde(default)]
    pub from: Option<f32>,
}

/// Mute or unmute the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mute {
    /// Whether to mute.
    pub muted: bool,
}

service! {
    /// Play sounds, read and set the output volume.
    pub trait Audio as AudioV1 = "audio/v1" {
        /// Start a sound.
        async fn play(Play) -> ();
        /// Stop a sound.
        async fn stop(Stop) -> ();
        /// The output volume.
        async fn volume(()) -> Volume;
        /// Set the output volume.
        async fn set_volume(SetVolume) -> ();
        /// Mute or unmute.
        async fn mute(Mute) -> ();
        /// The output volume and mute state, sent again whenever either changes.
        state volume -> Volume;
    }
}

/// An audio service for plugin tests: it remembers what was asked and makes no sound.
#[derive(Default)]
pub struct FakeAudio {
    state: Mutex<FakeState>,
}

#[derive(Default)]
struct FakeState {
    volume: Option<Volume>,
    playing: Vec<String>,
}

impl FakeAudio {
    /// What the output is from here on; without it volume calls fail with `not-found`.
    pub fn set_output(&self, volume: Volume) {
        self.state().volume = Some(volume);
    }

    /// The ids that were started and not stopped.
    pub fn playing(&self) -> Vec<String> {
        self.state().playing.clone()
    }

    fn state(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn output(&self, change: impl FnOnce(&mut Volume)) -> Result<Volume, Failure> {
        let mut state = self.state();
        let volume = state
            .volume
            .as_mut()
            .ok_or_else(|| Failure::new(Failure::NOT_FOUND, "there is no output device"))?;
        change(volume);
        Ok(*volume)
    }
}

fn done<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { result })
}

impl Audio for FakeAudio {
    fn play(&self, _caller: Caller, request: Play) -> BoxFuture<'_, Result<(), Failure>> {
        let mut state = self.state();
        state.playing.retain(|id| id != &request.id);
        state.playing.push(request.id);
        done(Ok(()))
    }

    fn stop(&self, _caller: Caller, request: Stop) -> BoxFuture<'_, Result<(), Failure>> {
        self.state().playing.retain(|id| id != &request.id);
        done(Ok(()))
    }

    fn volume(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Volume, Failure>> {
        done(self.output(|_| {}))
    }

    fn set_volume(
        &self,
        _caller: Caller,
        request: SetVolume,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        done(self.output(|volume| volume.level = request.level).map(drop))
    }

    fn mute(&self, _caller: Caller, request: Mute) -> BoxFuture<'_, Result<(), Failure>> {
        done(self.output(|volume| volume.muted = request.muted).map(drop))
    }
}
