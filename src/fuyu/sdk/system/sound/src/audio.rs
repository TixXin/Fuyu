//! `audio/v1`: play sounds, read and set the output volume, and list or switch output devices.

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
    /// 从静音升到这一路目标音量的毫秒数。默认 0，循环时继续渐强。
    #[serde(default)]
    pub fade_in_ms: u32,
    /// Start over at the end until stopped.
    #[serde(default)]
    pub looping: bool,
}

impl Play {
    pub fn new(id: String, path: String) -> Self {
        Self { id, path, volume: full(), fade_in_ms: 0, looping: Default::default() }
    }
}

fuyu_api::setters!(Play {
    with_path => path: String,
    with_volume => volume: f32,
    with_fade_in_ms => fade_in_ms: u32,
    with_looping => looping: bool,
});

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

/// What kind of audio output device an [`Output`] is, for choosing an icon.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum OutputKind {
    /// Built-in or desk speakers.
    Speaker,
    /// Wired headphones or earphones without a microphone.
    Headphones,
    /// Wired or USB headset with a microphone.
    Headset,
    /// Bluetooth headphones, headset or speaker.
    Bluetooth,
    /// Display audio over HDMI or DisplayPort.
    Monitor,
    /// External USB audio adapter or DAC.
    Usb,
    /// Any other or unrecognised output.
    #[default]
    #[serde(other)]
    Other,
}

/// One active audio output device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Output {
    /// Identifies this device in [`SetOutput`]: the endpoint id on Windows, the CoreAudio device
    /// UID on macOS.
    pub id: String,
    /// The human-readable name reported by the system.
    pub name: String,
    /// What kind of output device this appears to be, for choosing an icon.
    pub kind: OutputKind,
    /// Whether this is currently the system's default output device.
    pub is_default: bool,
}

impl Output {
    /// Build an [`Output`] description.
    pub const fn new(id: String, name: String, kind: OutputKind, is_default: bool) -> Self {
        Self { id, name, kind, is_default }
    }
}

fuyu_api::setters!(Output {
    with_name => name: String,
    with_kind => kind: OutputKind,
    with_is_default => is_default: bool,
});

/// Switch the system's default audio output device.
///
/// Only succeeds during a direct user action (`Caller::by_user`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct SetOutput {
    /// The [`Output::id`] to make the default output.
    pub id: String,
}

impl SetOutput {
    /// Switch the default output to `id`.
    pub const fn new(id: String) -> Self {
        Self { id }
    }
}

service! {
    /// Play sounds, read and set the output volume, and list or switch output devices.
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
        /// Active audio output devices, with the current default first when present.
        async fn outputs(()) -> Vec<Output>;
        /// Switch the system's default audio output device. Requires a direct user action
        /// (`Caller::by_user`); background calls fail with `unsupported`, and an unknown or
        /// disconnected id fails with `not-found`.
        async fn set_output(SetOutput) -> ();
        /// The output volume and mute state, sent again whenever either changes, or
        /// [`Volume::UNAVAILABLE`] when no output has volume control.
        state volume -> Volume;
        /// Active audio output devices, sent when subscribing and again whenever a device is
        /// connected, disconnected, renamed or made the default output.
        state outputs -> Vec<Output>;
    }
}

/// An audio service for plugin tests: it remembers what was asked and makes no sound.
#[derive(Default)]
pub struct FakeAudio {
    state: Mutex<FakeState>,
    simulate_click: bool,
}

#[derive(Default)]
struct FakeState {
    volume: Option<Volume>,
    outputs: Vec<Output>,
    playing: Vec<Play>,
}

fn sort_fake_outputs(outputs: &mut [Output]) {
    outputs.sort_by(|left, right| {
        right
            .is_default
            .cmp(&left.is_default)
            .then_with(|| left.name.to_ascii_lowercase().cmp(&right.name.to_ascii_lowercase()))
            .then_with(|| left.id.cmp(&right.id))
    });
}

impl FakeAudio {
    /// For fake hosts that do not populate [`Caller::by_user`] on button clicks: treats every
    /// `set_output` call as user-initiated.
    pub fn for_clicks() -> Self {
        Self {
            simulate_click: true,
            ..Self::default()
        }
    }

    /// What the output is from here on; without it volume calls fail with `not-found`.
    pub fn set_output(&self, volume: Volume) {
        self.state().volume = Some(volume);
    }

    /// The connected output devices from here on.
    pub fn set_outputs(&self, mut outputs: Vec<Output>) {
        sort_fake_outputs(&mut outputs);
        self.state().outputs = outputs;
    }

    /// The connected output devices currently stored in this fake.
    pub fn outputs_now(&self) -> Vec<Output> {
        self.state().outputs.clone()
    }

    /// The id of the output currently marked as default, when there is one.
    pub fn default_output(&self) -> Option<String> {
        self.state()
            .outputs
            .iter()
            .find(|output| output.is_default)
            .map(|output| output.id.clone())
    }

    /// The ids that were started and not stopped.
    pub fn playing(&self) -> Vec<String> {
        self.state().playing.iter().map(|play| play.id.clone()).collect()
    }

    /// 这一路正在播放的请求。
    pub fn request(&self, id: &str) -> Option<Play> {
        self.state().playing.iter().find(|play| play.id == id).cloned()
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
        if !request.volume.is_finite() {
            return done(Err(Failure::new(Failure::BAD_PARAMS, "invalid volume")));
        }
        let mut state = self.state();
        state.playing.retain(|play| play.id != request.id);
        state.playing.push(request);
        done(Ok(()))
    }

    fn stop(&self, _caller: Caller, request: Stop) -> BoxFuture<'_, Result<(), Failure>> {
        self.state().playing.retain(|play| play.id != request.id);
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

    fn outputs(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Output>, Failure>> {
        done(Ok(self.state().outputs.clone()))
    }

    fn set_output(
        &self,
        caller: Caller,
        request: SetOutput,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        if !self.simulate_click && !caller.by_user {
            return done(Err(Failure::new(
                Failure::UNSUPPORTED,
                "a user action is required",
            )));
        }
        if request.id.is_empty() || request.id.contains('\0') {
            return done(Err(Failure::new(
                Failure::BAD_PARAMS,
                "the output id is empty",
            )));
        }
        let mut state = self.state();
        if !state.outputs.iter().any(|output| output.id == request.id) {
            return done(Err(Failure::new(
                Failure::NOT_FOUND,
                "no such output device",
            )));
        }
        for output in &mut state.outputs {
            output.is_default = output.id == request.id;
        }
        sort_fake_outputs(&mut state.outputs);
        done(Ok(()))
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
                fade_in_ms: 0,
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

    fn ready<T>(mut future: BoxFuture<'_, T>) -> T {
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        match future.as_mut().poll(&mut cx) {
            std::task::Poll::Ready(value) => value,
            std::task::Poll::Pending => panic!("fake audio future must be ready"),
        }
    }

    #[test]
    fn output_types_round_trip_and_unknown_kinds_fall_back_to_other() {
        let device = Output::new(
            "pods".into(),
            "AirPods Pro".into(),
            OutputKind::Bluetooth,
            true,
        );
        let bytes = fuyu_api::encode(&device).expect("encode output");
        let text = String::from_utf8(bytes.clone()).expect("utf8");
        assert!(text.contains(r#""isDefault":true"#) && text.contains(r#""kind":"bluetooth""#));
        assert_eq!(fuyu_api::decode::<Output>(&bytes).expect("decode"), device);
        let unknown: OutputKind = fuyu_api::decode(br#""spatial-array""#).expect("fallback");
        assert_eq!(unknown, OutputKind::Other);
    }

    #[test]
    fn fake_audio_enforces_by_user_and_switches_default_output() {
        let audio = FakeAudio::default();
        audio.set_outputs(vec![
            Output::new("usb".into(), "USB DAC".into(), OutputKind::Usb, false),
            Output::new("spk".into(), "Speakers".into(), OutputKind::Speaker, true),
        ]);
        let listed = ready(audio.outputs(Caller::default(), ())).expect("outputs");
        assert_eq!(listed[0].id, "spk");

        let service: &dyn Audio = &audio;
        let denied = ready(service.set_output(Caller::default(), SetOutput::new("usb".into())));
        assert_eq!(denied.unwrap_err().code, Failure::UNSUPPORTED);
        assert_eq!(audio.default_output().as_deref(), Some("spk"));

        let user = Caller::default().with_by_user(true);
        let empty = ready(service.set_output(user.clone(), SetOutput::new(String::new())));
        assert_eq!(empty.unwrap_err().code, Failure::BAD_PARAMS);
        let missing = ready(service.set_output(user.clone(), SetOutput::new("gone".into())));
        assert_eq!(missing.unwrap_err().code, Failure::NOT_FOUND);

        ready(service.set_output(user, SetOutput::new("usb".into()))).expect("switch");
        assert_eq!(audio.default_output().as_deref(), Some("usb"));
        let after = audio.outputs_now();
        assert!(after[0].is_default && after[0].id == "usb" && !after[1].is_default);

        let clicks = FakeAudio::for_clicks();
        clicks.set_outputs(after);
        let click_service: &dyn Audio = &clicks;
        ready(click_service.set_output(Caller::default(), SetOutput::new("spk".into())))
            .expect("click");
        assert_eq!(clicks.default_output().as_deref(), Some("spk"));
    }
}
