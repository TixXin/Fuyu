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

fn vol(level: f32, muted: bool) -> Volume {
    Volume::new(level, muted, false)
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
    assert_eq!(classify_addresses(&[]), Message::Volume);
    assert_eq!(
        classify_addresses(&[
            output(kAudioDevicePropertyVolumeScalar, 0),
            output(kAudioDevicePropertyMute, 0),
        ]),
        Message::Volume
    );
    assert_eq!(
        classify_addresses(&[
            output(kAudioDevicePropertyVolumeScalar, 0),
            output(kAudioDevicePropertyDataSource, 0),
        ]),
        Message::Device
    );
    assert_eq!(classify_addresses(&[DEVICE_ALIVE]), Message::Device);
    assert_eq!(classify_addresses(&[DEFAULT_OUTPUT]), Message::Device);
}

#[test]
fn a_dropped_listener_lets_go_of_what_it_was_given() {
    let (tx, rx) = mpsc::channel();
    let listener = Listener::new(system_object(), &[DEFAULT_OUTPUT], tx);
    assert!(listener.watches(kAudioHardwarePropertyDefaultOutputDevice));
    drop(listener);
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(3)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
}

#[test]
fn validate_file_rejects_missing_directory_empty_and_oversized() {
    let dir = TestDir::new("mac-sound-validate");
    assert_eq!(
        read_sound_bytes(&dir.path().join("missing.wav")).unwrap_err().code,
        Code::NotFound
    );
    assert_eq!(read_sound_bytes(dir.path()).unwrap_err().code, Code::NotFound);
    let empty = dir.path().join("empty.wav");
    fs::write(&empty, []).expect("write");
    assert_eq!(read_sound_bytes(&empty).unwrap_err().code, Code::Invalid);
    let small = dir.path().join("small.wav");
    fs::write(&small, [1, 2, 3, 4]).expect("write");
    assert_eq!(read_sound_bytes(&small).expect("read"), [1, 2, 3, 4]);
    assert_eq!(check_size(0).unwrap_err().code, Code::Invalid);
    assert_eq!(check_size(MAX_SOUND_BYTES as u64), Ok(()));
    assert_eq!(
        check_size(MAX_SOUND_BYTES as u64 + 1).unwrap_err().code,
        Code::Invalid
    );
    assert_eq!(check_decoded(0.0, 44_100.0, 2).unwrap_err().code, Code::Invalid);
    assert_eq!(
        check_decoded(f64::NAN, 44_100.0, 2).unwrap_err().code,
        Code::Invalid
    );
    assert_eq!(check_decoded(1.0, 44_100.0, 2), Ok(()));
    assert_eq!(
        check_decoded(300.0, 44_100.0, 2).unwrap_err().code,
        Code::Invalid
    );
}

#[test]
fn an_mp3_with_bytes_before_its_first_frame_is_still_read() {
    let dir = TestDir::new("mac-sound-mp3");
    let mut frame = vec![0xFF, 0xFB, 0x90, 0x64];
    frame.resize(417, 0);
    let mut bytes = b"junkjunkjunk".to_vec();
    bytes.resize(2012, 0);
    bytes.extend(frame.repeat(20));
    let path = dir.path().join("junk.MP3");
    fs::write(&path, bytes).expect("write");
    assert_eq!(autoreleasepool(|_| load(&path).map(drop)), Ok(()));
}

#[test]
fn default_device_switch_drops_old_listener_first_and_reports_new_volume() {
    let backend = FakeBackend::new();
    backend.set_device(1, Some(vol(0.4, false)), true);
    backend.set_device(2, Some(vol(0.8, true)), true);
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
    assert_eq!(rx.try_recv(), Ok(vol(0.4, false)));

    backend.lock().default_device = Some(2);
    backend.send_default(Message::Device);
    assert_eq!(wait_for(&rx, "new device volume"), vol(0.8, true));

    backend.set_device(2, Some(vol(0.5, false)), true);
    backend.send_device(2, Message::Volume);
    assert_eq!(wait_for(&rx, "updated volume"), vol(0.5, false));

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
    backend.set_device(10, Some(vol(0.3, false)), true);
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
    assert_eq!(rx.try_recv(), Ok(vol(0.3, false)));

    backend.lock().default_device = None;
    backend.send_device(10, Message::Device);
    assert_eq!(
        wait_for(&rx, "unavailable volume after unplug"),
        Volume::UNAVAILABLE
    );
    assert!(rx.recv_timeout(Duration::from_millis(80)).is_err());

    backend.set_device(20, Some(vol(0.6, false)), true);
    backend.lock().default_device = Some(20);
    backend.send_default(Message::Device);
    assert_eq!(wait_for(&rx, "reconnected speaker volume"), vol(0.6, false));
    drop(watch);
}

#[test]
fn switching_to_monitor_without_volume_control_reports_unavailable_once_and_recovers() {
    let backend = FakeBackend::new();
    backend.set_device(1, Some(vol(0.4, false)), true);
    backend.set_device(2, None, false);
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
    assert_eq!(rx.try_recv(), Ok(vol(0.4, false)));

    backend.lock().default_device = Some(2);
    backend.send_default(Message::Device);
    assert_eq!(
        wait_for(&rx, "unavailable volume on monitor"),
        Volume::UNAVAILABLE
    );
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());

    backend.set_device(1, Some(vol(0.55, false)), true);
    backend.lock().default_device = Some(1);
    backend.send_default(Message::Device);
    assert_eq!(wait_for(&rx, "restored speaker volume"), vol(0.55, false));
    drop(watch);
}

#[test]
fn losing_volume_mid_session_reports_unavailable_once_and_recovers() {
    let backend = FakeBackend::new();
    backend.set_device(1, Some(vol(0.5, false)), true);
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
    assert_eq!(rx.try_recv(), Ok(vol(0.5, false)));

    backend.set_device(1, None, false);
    backend.send_device(1, Message::Volume);
    assert_eq!(
        wait_for(&rx, "unavailable volume mid-session"),
        Volume::UNAVAILABLE
    );
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());

    backend.set_device(1, Some(vol(0.7, false)), true);
    assert_eq!(wait_for(&rx, "regained volume"), vol(0.7, false));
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
    assert_eq!(wait_for(&rx, "unavailable at the start"), Volume::UNAVAILABLE);
    assert!(rx.recv_timeout(Duration::from_millis(60)).is_err());

    backend.set_device(1, Some(vol(0.65, false)), true);
    assert_eq!(wait_for(&rx, "regained bluetooth volume"), vol(0.65, false));
    drop(watch);
}

#[test]
fn an_output_without_a_control_is_told_as_soon_as_the_watch_starts() {
    for default_device in [None, Some(1)] {
        let backend = FakeBackend::new();
        backend.set_device(1, None, false);
        backend.lock().default_device = default_device;

        let (tx, rx) = mpsc::channel();
        let watch = spawn_watch(
            backend.clone(),
            fast_pace(),
            Box::new(move |volume| {
                let _ = tx.send(volume);
            }),
        )
        .expect("watch");
        assert_eq!(rx.try_recv(), Ok(Volume::UNAVAILABLE), "{default_device:?}");
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
        drop(watch);
    }
}

#[test]
fn volume_polls_when_system_notification_registration_fails() {
    let backend = FakeBackend::new();
    backend.set_device(1, Some(vol(0.25, false)), false);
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

    backend.set_device(1, Some(vol(0.75, true)), false);
    let started = Instant::now();
    loop {
        let reading = wait_for(&rx, "polled volume");
        if reading == vol(0.75, true) {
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
    backend.set_device(1, Some(vol(0.2, false)), true);
    backend.set_device(2, Some(vol(0.9, false)), true);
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
        if reading == vol(0.9, false) {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(3));
    }
    drop(watch);
}

#[derive(Default)]
struct FakeOutputsState {
    system_ok: bool,
    system_sender: Option<Sender<Message>>,
    device_senders: Vec<(AudioObjectID, Sender<Message>)>,
    outputs: Vec<(AudioObjectID, Output)>,
    events: Vec<String>,
}

#[derive(Clone)]
struct FakeOutputsBackend(Arc<Mutex<FakeOutputsState>>);

impl FakeOutputsBackend {
    fn new(system_ok: bool) -> Self {
        Self(Arc::new(Mutex::new(FakeOutputsState {
            system_ok,
            ..FakeOutputsState::default()
        })))
    }

    fn lock(&self) -> MutexGuard<'_, FakeOutputsState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn notify_system(&self) {
        let sender = self.lock().system_sender.clone();
        if let Some(sender) = sender {
            let _ = sender.send(Message::Device);
        }
    }
}

struct FakeSystemOutputsGuard(FakeOutputsBackend);

impl Drop for FakeSystemOutputsGuard {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.system_sender = None;
        state.events.push("drop-system".into());
    }
}

struct FakeDeviceOutputsGuard(FakeOutputsBackend);

impl Drop for FakeDeviceOutputsGuard {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.device_senders.clear();
        state.events.push("drop-devices".into());
    }
}

impl outputs::mac::OutputsWatchBackend for FakeOutputsBackend {
    type SystemGuard = FakeSystemOutputsGuard;
    type DeviceGuard = FakeDeviceOutputsGuard;

    fn watch_system(&self, sender: Sender<Message>) -> Option<Self::SystemGuard> {
        let mut state = self.lock();
        if !state.system_ok {
            return None;
        }
        state.system_sender = Some(sender);
        state.events.push("watch-system".into());
        Some(FakeSystemOutputsGuard(self.clone()))
    }

    fn watch_devices(&self, ids: &[AudioObjectID], sender: Sender<Message>) -> Self::DeviceGuard {
        let mut state = self.lock();
        state.device_senders = ids.iter().map(|&id| (id, sender.clone())).collect();
        state.events.push(format!("watch-devices-{ids:?}"));
        FakeDeviceOutputsGuard(self.clone())
    }

    fn read_outputs(&self) -> Result<(std::collections::BTreeSet<AudioObjectID>, Vec<Output>)> {
        let state = self.lock();
        let ids = state.outputs.iter().map(|(id, _)| *id).collect();
        let list = state.outputs.iter().map(|(_, item)| item.clone()).collect();
        Ok((ids, list))
    }
}

#[test]
fn outputs_watch_rebinds_device_listeners_on_hotplug_and_cleans_up_on_drop() {
    use fuyu_system_sound::audio::OutputKind;

    let backend = FakeOutputsBackend::new(true);
    backend.lock().outputs = vec![(
        1,
        Output::new("builtin".into(), "Speakers".into(), OutputKind::Speaker, true),
    )];
    let (tx, rx) = mpsc::channel();
    let watch = outputs::mac::spawn_outputs_watch(
        backend.clone(),
        Duration::from_millis(25),
        Box::new(move |list| {
            let _ = tx.send(list);
        }),
    )
    .expect("outputs watch");

    backend.lock().outputs = vec![
        (
            2,
            Output::new("pods".into(), "AirPods".into(), OutputKind::Bluetooth, true),
        ),
        (
            1,
            Output::new("builtin".into(), "Speakers".into(), OutputKind::Speaker, false),
        ),
    ];
    backend.notify_system();
    let reported = wait_for(&rx, "hotplugged outputs");
    assert_eq!(reported.len(), 2);
    assert_eq!(reported[0].id, "pods");
    drop(watch);
    assert_eq!(
        backend.lock().events,
        [
            "watch-system",
            "watch-devices-[1]",
            "drop-devices",
            "watch-devices-[1, 2]",
            "drop-devices",
            "drop-system",
        ]
    );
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

#[test]
fn a_pipe_is_refused_instead_of_waited_for() {
    let dir = TestDir::new("sound-pipe");
    let pipe = dir.join("bell.wav");
    let made = std::process::Command::new("/usr/bin/mkfifo").arg(&pipe).status().unwrap();
    assert!(made.success());
    let (answer, heard) = mpsc::channel();
    thread::spawn(move || drop(answer.send(read_sound_bytes(&pipe).map_err(|error| error.code))));
    let answered = heard.recv_timeout(Duration::from_secs(5));
    assert_eq!(answered.expect("nobody waits for the pipe"), Err(Code::NotFound));
}
