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
#[non_exhaustive]
pub struct Volume {
    /// From 0 to 1.
    pub level: f32,
    /// Whether the output is muted.
    pub muted: bool,
    /// Whether there is no output device or it has no volume control.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unavailable: bool,
}

impl Volume {
    pub const fn new(level: f32, muted: bool, unavailable: bool) -> Self {
        Self { level, muted, unavailable }
    }
}

fuyu_api::setters!(Volume { with_level => level: f32 });

impl Volume {
    /// Reported on `state volume` when there is no output device or it has no volume control.
    pub const UNAVAILABLE: Self = Self {
        level: 0.0,
        muted: false,
        unavailable: true,
    };
}

fn full() -> f32 {
    1.0
}

/// Play a sound file or a built-in chime. Several can play at once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Play {
    /// Chosen by the plugin; playing the same id again replaces the sound.
    pub id: String,
    /// The file, with forward slashes, or a built-in chime from [`chime::own`] (`fuyu:<name>`).
    pub path: String,
    /// How loud this sound is, from 0 to 1, on top of the output volume.
    #[serde(default = "full")]
    pub volume: f32,
    /// Start over at the end until stopped.
    #[serde(default)]
    pub looping: bool,
}

impl Play {
    pub fn new(id: String, path: String) -> Self {
        Self { id, path, volume: full(), looping: Default::default() }
    }
}

fuyu_api::setters!(Play { with_path => path: String, with_volume => volume: f32, with_looping => looping: bool });

/// Built-in chimes bundled with Fuyu.
///
/// Pass a constant directly to `timer/v1`'s `Notice.sound`, or wrap it with [`own`] for
/// [`Play::path`].
pub mod chime {
    /// Prefix for built-in chimes in [`super::Play::path`].
    pub const PREFIX: &str = "fuyu:";
    /// Short acknowledgement chime.
    pub const ACK: &str = "ack";
    /// Approval needed chime.
    pub const APPROVAL: &str = "approval";
    /// Compact or subtle chime.
    pub const COMPACT: &str = "compact";
    /// Task or timer completed chime.
    pub const COMPLETE: &str = "complete";
    /// Error chime.
    pub const ERROR: &str = "error";
    /// Idle chime.
    pub const IDLE: &str = "idle";
    /// Question or prompt chime.
    pub const QUESTION: &str = "question";
    /// Low quota warning chime.
    pub const QUOTA_LOW: &str = "quota-low";
    /// Quota reset chime.
    pub const QUOTA_RESET: &str = "quota-reset";
    /// Started chime.
    pub const START: &str = "start";

    /// Every built-in chime name.
    pub const ALL: &[&str] = &[
        ACK,
        APPROVAL,
        COMPACT,
        COMPLETE,
        ERROR,
        IDLE,
        QUESTION,
        QUOTA_LOW,
        QUOTA_RESET,
        START,
    ];

    /// Turn a built-in chime name into a [`super::Play::path`] value (`fuyu:<name>`).
    pub fn own(name: &str) -> String {
        format!("{PREFIX}{name}")
    }
}

/// Stop a sound. Stopping one that already ended is not an error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Stop {
    /// The id given to [`Play`].
    pub id: String,
}

impl Stop {
    pub const fn new(id: String) -> Self {
        Self { id }
    }
}

/// Set the output volume.
///
/// A muted output is unmuted only when the new level is louder than before, or full.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct SetVolume {
    /// From 0 to 1.
    pub level: f32,
    /// While a slider is dragged, the level it had before the drag began.
    #[serde(default)]
    pub from: Option<f32>,
}

impl SetVolume {
    pub fn new(level: f32) -> Self {
        Self { level, from: None }
    }
}

fuyu_api::setters!(SetVolume { with_from => from: Option<f32> });

/// Mute or unmute the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Mute {
    /// Whether to mute.
    pub muted: bool,
}

impl Mute {
    pub const fn new(muted: bool) -> Self {
        Self { muted }
    }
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
        /// The output volume and mute state, sent again whenever either changes, or
        /// [`Volume::UNAVAILABLE`] when no output has volume control.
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn own_prefixes_chime_names_and_all_lists_every_constant() {
        assert_eq!(chime::own(chime::COMPLETE), "fuyu:complete");
        assert_eq!(chime::own(chime::QUOTA_LOW), "fuyu:quota-low");
        let expected = [
            chime::ACK,
            chime::APPROVAL,
            chime::COMPACT,
            chime::COMPLETE,
            chime::ERROR,
            chime::IDLE,
            chime::QUESTION,
            chime::QUOTA_LOW,
            chime::QUOTA_RESET,
            chime::START,
        ];
        assert_eq!(chime::ALL, expected);
        let unique: BTreeSet<_> = chime::ALL.iter().copied().collect();
        assert_eq!(unique.len(), chime::ALL.len());
        for name in chime::ALL {
            assert!(!name.is_empty());
            assert!(name.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'));
        }
        let audio = FakeAudio::default();
        drop(audio.play(
            Caller::default(),
            Play {
                id: "done".into(),
                path: chime::own(chime::COMPLETE),
                volume: 1.0,
                looping: false,
            },
        ));
        assert_eq!(audio.playing(), ["done"]);
    }

    #[test]
    fn volume_unavailable_flag_defaults_false_and_round_trips() {
        let normal = Volume {
            level: 0.5,
            muted: false,
            unavailable: false,
        };
        let encoded = fuyu_api::encode(&normal).expect("encode normal");
        let text = String::from_utf8(encoded.clone()).expect("utf8");
        assert!(!text.contains("unavailable"), "{text}");
        let decoded: Volume = fuyu_api::decode(&encoded).expect("decode normal");
        assert_eq!(decoded, normal);

        let legacy: Volume =
            fuyu_api::decode(br#"{"level":0.25,"muted":true}"#).expect("decode legacy");
        assert_eq!(
            legacy,
            Volume {
                level: 0.25,
                muted: true,
                unavailable: false,
            }
        );

        let unavailable = fuyu_api::encode(&Volume::UNAVAILABLE).expect("encode unavailable");
        let unavailable_text = String::from_utf8(unavailable.clone()).expect("utf8");
        assert!(unavailable_text.contains(r#""unavailable":true"#), "{unavailable_text}");
        let back: Volume = fuyu_api::decode(&unavailable).expect("decode unavailable");
        assert_eq!(back, Volume::UNAVAILABLE);
    }
}
