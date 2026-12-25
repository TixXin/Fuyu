use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc},
    time::{Duration, Instant},
};

use app_system_base::{Code, test_dir::TestDir};

use super::*;

#[derive(Default)]
struct FakeState {
    default_listener_ok: bool,
    default_sender: Option<Sender<Message>>,
    default_device: Option<AudioObjectID>,
    volumes: HashMap<AudioObjectID, Volume>,
    subscribed: HashMap<AudioObjectID, bool>,
    device_senders: HashMap<AudioObjectID, Sender<Message>>,
    events: Vec<String>,
}

#[derive(Clone)]
struct FakeBackend(Arc<Mutex<FakeState>>);

impl FakeBackend {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(FakeState {
            default_listener_ok: true,
            ..FakeState::default()
        })))
    }

    fn lock(&self) -> MutexGuard<'_, FakeState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set_device(&self, id: AudioObjectID, volume: Option<Volume>, subscribed: bool) {
        let mut state = self.lock();
        if let Some(volume) = volume {
            state.volumes.insert(id, volume);
        } else {
            state.volumes.remove(&id);
        }
        state.subscribed.insert(id, subscribed);
    }

    fn send_default(&self, message: Message) {
        let sender = self.lock().default_sender.clone();
        if let Some(sender) = sender {
            let _ = sender.send(message);
        }
    }

    fn send_device(&self, id: AudioObjectID, message: Message) {
        let sender = self.lock().device_senders.get(&id).cloned();
        if let Some(sender) = sender {
            let _ = sender.send(message);
        }
    }
}

struct FakeDefaultGuard(FakeBackend);

impl Drop for FakeDefaultGuard {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.default_sender = None;
        state.events.push("drop-default".into());
    }
}

struct FakeDeviceGuard {
    backend: FakeBackend,
    device: AudioObjectID,
}

impl Drop for FakeDeviceGuard {
    fn drop(&mut self) {
        let mut state = self.backend.lock();
        state.device_senders.remove(&self.device);
        state.events.push(format!("drop-device-{}", self.device));
    }
}

impl WatchBackend for FakeBackend {
    type DefaultGuard = FakeDefaultGuard;
    type DeviceGuard = FakeDeviceGuard;

    fn watch_default(&self, sender: Sender<Message>) -> Option<Self::DefaultGuard> {
        let mut state = self.lock();
        if !state.default_listener_ok {
            return None;
        }
        state.default_sender = Some(sender);
        state.events.push("watch-default".into());
        Some(FakeDefaultGuard(self.clone()))
    }

    fn default_output(&self) -> Option<AudioObjectID> {
        self.lock().default_device
    }

    fn watch_device(
        &self,
        device: AudioObjectID,
        sender: Sender<Message>,
    ) -> (Self::DeviceGuard, bool) {
        let mut state = self.lock();
        state.device_senders.insert(device, sender);
        state.events.push(format!("watch-device-{device}"));
        let ok = state.subscribed.get(&device).copied().unwrap_or(false);
        (
            FakeDeviceGuard {
                backend: self.clone(),
                device,
            },
            ok,
        )
    }

    fn read_volume(&self, device: AudioObjectID) -> Option<Volume> {
        self.lock().volumes.get(&device).copied()
    }
}

fn fast_pace() -> WatchPace {
    WatchPace {
        poll_without_events: Duration::from_millis(15),
        reopen_without_device: Duration::from_millis(40),
    }
}

fn wait_for<T>(rx: &mpsc::Receiver<T>, what: &str) -> T {
    rx.recv_timeout(Duration::from_secs(3))
        .unwrap_or_else(|error| panic!("never received {what}: {error}"))
}

#[test]
fn combine_level_and_muted_handle_main_stereo_and_invalid_values() {
    assert_eq!(combine_level(Some(0.6), Some(0.2), Some(0.4)), Some(0.6));
    assert_eq!(combine_level(None, Some(0.2), Some(0.6)), Some(0.4));
    assert_eq!(combine_level(None, Some(0.3), None), Some(0.3));
    assert_eq!(combine_level(None, None, Some(0.9)), Some(0.9));
    assert_eq!(combine_level(Some(f32::NAN), Some(1.5), Some(-0.5)), Some(0.5));
    assert_eq!(combine_level(None, Some(f32::INFINITY), None), None);
    assert_eq!(combine_level(None, None, None), None);

    assert!(combine_muted(Some(true), Some(false), Some(false)));
    assert!(!combine_muted(Some(false), Some(true), Some(true)));
    assert!(combine_muted(None, Some(true), Some(true)));
    assert!(!combine_muted(None, Some(true), Some(false)));
    assert!(combine_muted(None, Some(true), None));
    assert!(!combine_muted(None, None, None));
}

#[test]
fn device_change_selectors_include_default_alive_and_data_source() {
    assert!(is_device_change(kAudioHardwarePropertyDefaultOutputDevice));
    assert!(is_device_change(kAudioDevicePropertyDeviceIsAlive));
    assert!(is_device_change(kAudioDevicePropertyDataSource));
    assert!(!is_device_change(kAudioDevicePropertyVolumeScalar));
    assert!(!is_device_change(kAudioDevicePropertyMute));
}

#[test]
fn validate_file_rejects_missing_directory_empty_and_oversized() {
    let dir = TestDir::new("mac-sound-validate");
    assert_eq!(
        validate_file(&dir.path().join("missing.wav")).unwrap_err().code,
        Code::NotFound
    );
    assert_eq!(validate_file(dir.path()).unwrap_err().code, Code::NotFound);
    let empty = dir.path().join("empty.wav");
    fs::write(&empty, []).expect("write");
    assert_eq!(validate_file(&empty).unwrap_err().code, Code::Invalid);
    let small = dir.path().join("small.wav");
    fs::write(&small, [1, 2, 3, 4]).expect("write");
    assert_eq!(validate_file(&small), Ok(()));
    assert_eq!(check_size(0).unwrap_err().code, Code::Invalid);
    assert_eq!(check_size(MAX_SOUND_BYTES as u64), Ok(()));
    assert_eq!(
        check_size(MAX_SOUND_BYTES as u64 + 1).unwrap_err().code,
        Code::Invalid
    );
}

#[test]
fn default_device_switch_drops_old_listener_first_and_reports_new_volume() {
    let backend = FakeBackend::new();
    backend.set_device(1, Some(Volume { level: 0.4, muted: false }), true);
    backend.set_device(2, Some(Volume { level: 0.8, muted: true }), true);
    backend.lock().default_device = Some(1);

    let (tx, rx) = mpsc::channel();
    let watch = spawn_watch(
        backend.clone(),
        fast_pace(),
        Box::new(move |volume| {
            let _ = tx.send(volume);
        }),
    )
    .expect("watch");

    backend.lock().default_device = Some(2);
    backend.send_default(Message::Device);
    assert_eq!(
        wait_for(&rx, "new device volume"),
        Volume { level: 0.8, muted: true }
    );

    backend.set_device(2, Some(Volume { level: 0.5, muted: false }), true);
    backend.send_device(2, Message::Volume);
    assert_eq!(
        wait_for(&rx, "updated volume"),
        Volume { level: 0.5, muted: false }
    );

    drop(watch);
    let events = backend.lock().events.clone();
    assert_eq!(
        events,
        [
            "watch-default",
            "watch-device-1",
            "drop-device-1",
            "watch-device-2",
            "drop-device-2",
            "drop-default",
        ]
    );
}

#[test]
fn unplugging_headphone_to_no_device_and_reconnecting_recovers_cleanly() {
    let backend = FakeBackend::new();
    backend.set_device(10, Some(Volume { level: 0.3, muted: false }), true);
    backend.lock().default_device = Some(10);

    let (tx, rx) = mpsc::channel();
    let watch = spawn_watch(
        backend.clone(),
        fast_pace(),
        Box::new(move |volume| {
            let _ = tx.send(volume);
        }),
    )
    .expect("watch");

    backend.lock().default_device = None;
    backend.send_device(10, Message::Device);
    assert!(rx.recv_timeout(Duration::from_millis(80)).is_err());

    backend.set_device(20, Some(Volume { level: 0.6, muted: false }), true);
    backend.lock().default_device = Some(20);
    backend.send_default(Message::Device);
    assert_eq!(
        wait_for(&rx, "reconnected speaker volume"),
        Volume { level: 0.6, muted: false }
    );
    drop(watch);
}

#[test]
fn device_without_volume_control_does_not_fail_and_recovers_when_volume_returns() {
    let backend = FakeBackend::new();
    backend.set_device(1, None, false);
    backend.lock().default_device = Some(1);

    let (tx, rx) = mpsc::channel();
    let watch = spawn_watch(
        backend.clone(),
        fast_pace(),
        Box::new(move |volume| {
            let _ = tx.send(volume);
        }),
    )
    .expect("watch");
    assert!(rx.recv_timeout(Duration::from_millis(60)).is_err());

    backend.set_device(1, Some(Volume { level: 0.65, muted: false }), true);
    assert_eq!(
        wait_for(&rx, "regained bluetooth volume"),
        Volume { level: 0.65, muted: false }
    );
    drop(watch);
}

#[test]
fn volume_polls_when_system_notification_registration_fails() {
    let backend = FakeBackend::new();
    backend.set_device(1, Some(Volume { level: 0.25, muted: false }), false);
    backend.lock().default_device = Some(1);

    let (tx, rx) = mpsc::channel();
    let watch = spawn_watch(
        backend.clone(),
        fast_pace(),
        Box::new(move |volume| {
            let _ = tx.send(volume);
        }),
    )
    .expect("watch");

    backend.set_device(1, Some(Volume { level: 0.75, muted: true }), false);
    let started = Instant::now();
    loop {
        let reading = wait_for(&rx, "polled volume");
        if reading == (Volume { level: 0.75, muted: true }) {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(3));
    }
    drop(watch);
}

#[test]
fn missing_default_listener_still_detects_device_switch_on_reopen() {
    let backend = FakeBackend::new();
    backend.lock().default_listener_ok = false;
    backend.set_device(1, Some(Volume { level: 0.2, muted: false }), true);
    backend.set_device(2, Some(Volume { level: 0.9, muted: false }), true);
    backend.lock().default_device = Some(1);

    let (tx, rx) = mpsc::channel();
    let watch = spawn_watch(
        backend.clone(),
        fast_pace(),
        Box::new(move |volume| {
            let _ = tx.send(volume);
        }),
    )
    .expect("watch");

    backend.lock().default_device = Some(2);
    let started = Instant::now();
    loop {
        let reading = wait_for(&rx, "reopened device volume");
        if reading == (Volume { level: 0.9, muted: false }) {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(3));
    }
    drop(watch);
}

#[test]
#[ignore = "requires macOS audio hardware and someone present"]
fn the_real_output_can_be_read_and_watched_and_plays_silence() {
    match System.read() {
        Ok(volume) => assert!((0.0..=1.0).contains(&volume.level)),
        Err(error) => assert!(
            matches!(error.code, Code::NotFound | Code::Unsupported),
            "{error}"
        ),
    }
    let watch = System.watch(Box::new(|_| {})).expect("watch");
    drop(watch);

    let folder = TestDir::new("mac-silence");
    let path = folder.path().join("silence.wav");
    let mut wav = b"RIFF".to_vec();
    wav.extend_from_slice(&836u32.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&[
        16, 0, 0, 0, 1, 0, 1, 0, 0x40, 0x1F, 0, 0, 0x80, 0x3E, 0, 0, 2, 0, 16, 0,
    ]);
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&800u32.to_le_bytes());
    wav.extend_from_slice(&[0; 800]);
    fs::write(&path, wav).expect("write");
    let (done, finished) = mpsc::channel();
    let report: Finished = Box::new(move || {
        let _ = done.send(());
    });
    let Ok(sound) = System.play(&path, 0.0, false, report) else {
        return;
    };
    assert!(finished.recv_timeout(Duration::from_secs(10)).is_ok());
    drop(sound);
}
