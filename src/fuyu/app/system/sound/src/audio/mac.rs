use std::{
    ffi::{c_char, c_void},
    fs,
    io::Read,
    path::Path,
    ptr::NonNull,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::Duration,
};

use app_system_base::{Error, Result, subscription::Subscription};
use block2::RcBlock;
use fuyu_system_sound::audio::{MAX_SOUND_BYTES, Output, Volume};
use objc2::{
    msg_send,
    rc::{Allocated, Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject},
};
use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectHasProperty, AudioObjectID,
    AudioObjectIsPropertySettable, AudioObjectPropertyAddress, AudioObjectSetPropertyData,
    kAudioDevicePropertyDataSource, kAudioDevicePropertyDeviceIsAlive, kAudioDevicePropertyMute,
    kAudioDevicePropertyPreferredChannelsForStereo, kAudioDevicePropertyVolumeScalar,
    kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject,
};
use objc2_foundation::NSString;

use super::{Device, Finished, OutputsReport, Playback, Report, outputs};

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectAddPropertyListenerBlock(
        object: AudioObjectID,
        address: NonNull<AudioObjectPropertyAddress>,
        dispatch_queue: *mut c_void,
        listener: *const c_void,
    ) -> i32;
    fn AudioObjectRemovePropertyListenerBlock(
        object: AudioObjectID,
        address: NonNull<AudioObjectPropertyAddress>,
        dispatch_queue: *mut c_void,
        listener: *const c_void,
    ) -> i32;
}

unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, attr: *const c_void) -> *mut c_void;
    fn dispatch_release(object: *mut c_void);
}

const QUEUE_LABEL: &std::ffi::CStr = c"com.tixxin.fuyu.audio-watch";

const LEFT: u32 = 1;
const RIGHT: u32 = 2;
const PLAYING_CHECK: Duration = Duration::from_millis(200);
const POLL_WITHOUT_EVENTS: Duration = Duration::from_millis(100);
pub(super) const REOPEN_WITHOUT_DEVICE: Duration = Duration::from_secs(5);

pub(super) const fn address(selector: u32, scope: u32, element: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: scope,
        mElement: element,
    }
}

pub(super) const fn output(selector: u32, element: u32) -> AudioObjectPropertyAddress {
    address(selector, kAudioObjectPropertyScopeOutput, element)
}

pub(super) const DEFAULT_OUTPUT: AudioObjectPropertyAddress = address(
    kAudioHardwarePropertyDefaultOutputDevice,
    kAudioObjectPropertyScopeGlobal,
    kAudioObjectPropertyElementMain,
);

pub(super) const DEVICE_ALIVE: AudioObjectPropertyAddress = address(
    kAudioDevicePropertyDeviceIsAlive,
    kAudioObjectPropertyScopeGlobal,
    kAudioObjectPropertyElementMain,
);

fn watched_addresses(channels: [u32; 2]) -> [AudioObjectPropertyAddress; 8] {
    [
        output(
            kAudioDevicePropertyVolumeScalar,
            kAudioObjectPropertyElementMain,
        ),
        output(kAudioDevicePropertyVolumeScalar, channels[0]),
        output(kAudioDevicePropertyVolumeScalar, channels[1]),
        output(kAudioDevicePropertyMute, kAudioObjectPropertyElementMain),
        output(kAudioDevicePropertyMute, channels[0]),
        output(kAudioDevicePropertyMute, channels[1]),
        output(
            kAudioDevicePropertyDataSource,
            kAudioObjectPropertyElementMain,
        ),
        DEVICE_ALIVE,
    ]
}

pub(super) fn system_object() -> AudioObjectID {
    kAudioObjectSystemObject as AudioObjectID
}

fn has_property(object: AudioObjectID, mut at: AudioObjectPropertyAddress) -> bool {
    unsafe { AudioObjectHasProperty(object, NonNull::from(&mut at)) }
}

pub(super) fn is_settable(object: AudioObjectID, mut at: AudioObjectPropertyAddress) -> bool {
    let mut settable: u8 = 0;
    let status = unsafe {
        AudioObjectIsPropertySettable(
            object,
            NonNull::from(&mut at),
            NonNull::from(&mut settable),
        )
    };
    status == 0 && settable != 0
}

pub(super) fn get<T: Copy + Default>(
    object: AudioObjectID,
    mut at: AudioObjectPropertyAddress,
) -> Option<T> {
    let mut value = T::default();
    let mut size = size_of::<T>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut at),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast::<c_void>(),
        )
    };
    (status == 0 && size as usize == size_of::<T>()).then_some(value)
}

pub(super) fn put<T>(object: AudioObjectID, mut at: AudioObjectPropertyAddress, value: T) -> bool {
    if !is_settable(object, at) {
        return false;
    }
    let status = unsafe {
        AudioObjectSetPropertyData(
            object,
            NonNull::from(&mut at),
            0,
            std::ptr::null(),
            size_of::<T>() as u32,
            NonNull::from(&value).cast::<c_void>(),
        )
    };
    status == 0
}

pub(super) fn default_output() -> Result<AudioObjectID> {
    get::<AudioObjectID>(system_object(), DEFAULT_OUTPUT)
        .filter(|&device| device != 0)
        .ok_or_else(|| Error::not_found("there is no output device"))
}

fn stereo_channels(device: AudioObjectID) -> [u32; 2] {
    let preferred = get::<[u32; 2]>(
        device,
        output(
            kAudioDevicePropertyPreferredChannelsForStereo,
            kAudioObjectPropertyElementMain,
        ),
    );
    match preferred {
        Some([left, right]) if left != 0 && right != 0 && left != right => [left, right],
        _ => [LEFT, RIGHT],
    }
}

fn combine_level(main: Option<f32>, left: Option<f32>, right: Option<f32>) -> Option<f32> {
    let valid = |value: Option<f32>| {
        value
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(0.0, 1.0))
    };
    valid(main).or_else(|| match (valid(left), valid(right)) {
        (Some(left), Some(right)) => Some((left + right) / 2.0),
        (one, other) => one.or(other),
    })
}

fn combine_muted(main: Option<bool>, left: Option<bool>, right: Option<bool>) -> bool {
    main.unwrap_or_else(|| match (left, right) {
        (Some(left), Some(right)) => left && right,
        (one, other) => one.or(other).unwrap_or(false),
    })
}

fn level_of(device: AudioObjectID, channels: [u32; 2]) -> Option<f32> {
    let channel = |element| {
        let at = output(kAudioDevicePropertyVolumeScalar, element);
        is_settable(device, at)
            .then(|| get::<f32>(device, at))
            .flatten()
    };
    combine_level(
        channel(kAudioObjectPropertyElementMain),
        channel(channels[0]),
        channel(channels[1]),
    )
}

fn muted_of(device: AudioObjectID, channels: [u32; 2]) -> bool {
    let channel = |element| {
        get::<u32>(device, output(kAudioDevicePropertyMute, element)).map(|muted| muted != 0)
    };
    combine_muted(
        channel(kAudioObjectPropertyElementMain),
        channel(channels[0]),
        channel(channels[1]),
    )
}

fn volume_of(device: AudioObjectID) -> Result<Volume> {
    let channels = stereo_channels(device);
    let level = level_of(device, channels)
        .ok_or_else(|| Error::unsupported("this output has no volume control"))?;
    Ok(Volume::new(level, muted_of(device, channels), false))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Message {
    Volume,
    Device,
    Stop,
}

fn is_device_change(selector: u32) -> bool {
    selector == kAudioHardwarePropertyDefaultOutputDevice
        || selector == kAudioDevicePropertyDeviceIsAlive
        || selector == kAudioDevicePropertyDataSource
}

fn classify_addresses(addresses: &[AudioObjectPropertyAddress]) -> Message {
    if addresses.iter().any(|at| is_device_change(at.mSelector)) {
        Message::Device
    } else {
        Message::Volume
    }
}

type ListenerBlock = RcBlock<dyn Fn(u32, *const c_void)>;

pub(super) struct Listener {
    object: AudioObjectID,
    addresses: Vec<AudioObjectPropertyAddress>,
    queue: *mut c_void,
    block: ListenerBlock,
}

impl Listener {
    pub(super) fn new(
        object: AudioObjectID,
        wanted: &[AudioObjectPropertyAddress],
        messages: Sender<Message>,
    ) -> Self {
        let block: ListenerBlock = RcBlock::new(move |count: u32, raw: *const c_void| {
            let message = if count > 0 && !raw.is_null() {
                let list = unsafe {
                    std::slice::from_raw_parts(
                        raw.cast::<AudioObjectPropertyAddress>(),
                        count as usize,
                    )
                };
                classify_addresses(list)
            } else {
                Message::Volume
            };
            let _ = messages.send(message);
        });
        let queue = unsafe { dispatch_queue_create(QUEUE_LABEL.as_ptr(), std::ptr::null()) };
        let addresses = if queue.is_null() {
            Vec::new()
        } else {
            wanted
                .iter()
                .copied()
                .filter(|at| has_property(object, *at))
                .filter(|at| {
                    let mut at = *at;
                    let status = unsafe {
                        AudioObjectAddPropertyListenerBlock(
                            object,
                            NonNull::from(&mut at),
                            queue,
                            RcBlock::as_ptr(&block).cast(),
                        )
                    };
                    status == 0
                })
                .collect()
        };
        Self {
            object,
            addresses,
            queue,
            block,
        }
    }

    pub(super) fn watches(&self, selector: u32) -> bool {
        self.addresses.iter().any(|at| at.mSelector == selector)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        if !self.queue.is_null() {
            for at in &self.addresses {
                let mut at = *at;
                unsafe {
                    AudioObjectRemovePropertyListenerBlock(
                        self.object,
                        NonNull::from(&mut at),
                        self.queue,
                        RcBlock::as_ptr(&self.block).cast(),
                    );
                }
            }
            unsafe {
                dispatch_release(self.queue);
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct WatchPace {
    poll_without_events: Duration,
    reopen_without_device: Duration,
}

impl Default for WatchPace {
    fn default() -> Self {
        Self {
            poll_without_events: POLL_WITHOUT_EVENTS,
            reopen_without_device: REOPEN_WITHOUT_DEVICE,
        }
    }
}

trait WatchBackend: Send + 'static {
    type DefaultGuard;
    type DeviceGuard;

    fn watch_default(&self, sender: Sender<Message>) -> Option<Self::DefaultGuard>;
    fn default_output(&self) -> Option<AudioObjectID>;
    fn watch_device(
        &self,
        device: AudioObjectID,
        sender: Sender<Message>,
    ) -> (Self::DeviceGuard, bool);
    fn read_volume(&self, device: AudioObjectID) -> Option<Volume>;
}

struct CoreAudioBackend;

impl WatchBackend for CoreAudioBackend {
    type DefaultGuard = Listener;
    type DeviceGuard = Listener;

    fn watch_default(&self, sender: Sender<Message>) -> Option<Self::DefaultGuard> {
        let listener = Listener::new(system_object(), &[DEFAULT_OUTPUT], sender);
        (!listener.addresses.is_empty()).then_some(listener)
    }

    fn default_output(&self) -> Option<AudioObjectID> {
        default_output().ok()
    }

    fn watch_device(
        &self,
        device: AudioObjectID,
        sender: Sender<Message>,
    ) -> (Self::DeviceGuard, bool) {
        let addresses = watched_addresses(stereo_channels(device));
        let listener = Listener::new(device, &addresses, sender);
        let has_mute = addresses
            .iter()
            .any(|at| at.mSelector == kAudioDevicePropertyMute && has_property(device, *at));
        let mute_subscribed = !has_mute || listener.watches(kAudioDevicePropertyMute);
        let volume_subscribed =
            listener.watches(kAudioDevicePropertyVolumeScalar) && mute_subscribed;
        (listener, volume_subscribed)
    }

    fn read_volume(&self, device: AudioObjectID) -> Option<Volume> {
        volume_of(device).ok()
    }
}

struct Followed<G> {
    object: AudioObjectID,
    _guard: G,
    volume_subscribed: bool,
    has_volume: bool,
}

fn next_wait<G>(
    watching_default: bool,
    followed: Option<&Followed<G>>,
    pace: WatchPace,
) -> Option<Duration> {
    match followed {
        Some(device) if device.has_volume && !device.volume_subscribed => {
            Some(pace.poll_without_events)
        }
        Some(device) if device.has_volume && watching_default => None,
        _ => Some(pace.reopen_without_device),
    }
}

fn follow_device<B: WatchBackend>(
    backend: &B,
    sender: &Sender<Message>,
) -> (Option<Followed<B::DeviceGuard>>, Option<Volume>) {
    let Some(object) = backend.default_output() else {
        return (None, None);
    };
    let (guard, volume_subscribed) = backend.watch_device(object, sender.clone());
    let reading = backend.read_volume(object);
    let followed = Followed {
        object,
        _guard: guard,
        volume_subscribed,
        has_volume: reading.is_some(),
    };
    (Some(followed), reading)
}

fn report_reading(
    reading: Option<Volume>,
    unavailable_reported: &mut bool,
    report: &mut Report,
) {
    match reading {
        Some(now) => {
            *unavailable_reported = false;
            report(now);
        }
        None if !*unavailable_reported => {
            *unavailable_reported = true;
            report(Volume::UNAVAILABLE);
        }
        None => {}
    }
}

fn watch_loop<B: WatchBackend>(
    backend: B,
    pace: WatchPace,
    sender: Sender<Message>,
    inbox: Receiver<Message>,
    started: Sender<()>,
    mut report: Report,
) {
    let default_guard = backend.watch_default(sender.clone());
    let watching_default = default_guard.is_some();
    let (mut followed, initial) = follow_device(&backend, &sender);
    let mut unavailable_reported = initial.is_none();
    if unavailable_reported {
        report(Volume::UNAVAILABLE);
    }
    let _ = started.send(());
    loop {
        let message = match next_wait(watching_default, followed.as_ref(), pace) {
            Some(wait) => inbox.recv_timeout(wait),
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match message {
            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Message::Device) => {
                drop(followed.take());
                let (next, reading) = follow_device(&backend, &sender);
                followed = next;
                report_reading(reading, &mut unavailable_reported, &mut report);
            }
            Ok(Message::Volume) => {
                if let Some(device) = followed.as_mut() {
                    let reading = backend.read_volume(device.object);
                    if reading.is_some() && !device.has_volume {
                        drop(followed.take());
                        let (next, fresh) = follow_device(&backend, &sender);
                        followed = next;
                        report_reading(fresh, &mut unavailable_reported, &mut report);
                    } else {
                        device.has_volume = reading.is_some();
                        report_reading(reading, &mut unavailable_reported, &mut report);
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                let current = backend.default_output();
                let switched = current != followed.as_ref().map(|device| device.object);
                let regained = followed
                    .as_ref()
                    .is_some_and(|device| !device.has_volume && backend.read_volume(device.object).is_some());
                if switched || regained {
                    drop(followed.take());
                    let (next, reading) = follow_device(&backend, &sender);
                    followed = next;
                    report_reading(reading, &mut unavailable_reported, &mut report);
                } else if let Some(device) = followed.as_mut() {
                    let reading = backend.read_volume(device.object);
                    device.has_volume = reading.is_some();
                    report_reading(reading, &mut unavailable_reported, &mut report);
                }
            }
        }
    }
    drop(followed);
    drop(default_guard);
}

fn check_size(size: u64) -> Result<()> {
    if size == 0 {
        return Err(Error::invalid("the sound is empty"));
    }
    if size > MAX_SOUND_BYTES as u64 {
        return Err(Error::invalid("the sound is too large"));
    }
    Ok(())
}

fn check_decoded(duration: f64, sample_rate: f64, channels: usize) -> Result<()> {
    if !duration.is_finite() || duration <= 0.0 {
        return Err(Error::invalid("the sound is empty"));
    }
    if sample_rate.is_finite() && sample_rate > 0.0 && channels > 0 {
        let pcm_bytes = duration * sample_rate * (channels as f64) * 2.0;
        if !pcm_bytes.is_finite() || pcm_bytes > MAX_SOUND_BYTES as f64 {
            return Err(Error::invalid("the sound is too large"));
        }
    }
    Ok(())
}

fn read_sound_bytes(path: &Path) -> Result<Vec<u8>> {
    let unreadable = |_| Error::not_found("cannot read the sound file");
    let metadata = fs::metadata(path).map_err(unreadable)?;
    if !metadata.is_file() {
        return Err(Error::not_found("cannot read the sound file"));
    }
    check_size(metadata.len())?;
    let file = fs::File::open(path).map_err(unreadable)?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_SOUND_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    check_size(bytes.len() as u64)?;
    Ok(bytes)
}

struct Sound(Option<Retained<AnyObject>>);

unsafe impl Send for Sound {}

fn type_hint(path: &Path) -> Option<Retained<NSString>> {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("mp3"))
        .then(|| NSString::from_str("public.mp3"))
}

fn load(path: &Path) -> Result<Retained<AnyObject>> {
    let bytes = read_sound_bytes(path)?;
    let data_class =
        AnyClass::get(c"NSData").ok_or_else(|| Error::unsupported("sounds are unavailable"))?;
    let player_class = AnyClass::get(c"AVAudioPlayer")
        .ok_or_else(|| Error::unsupported("sounds are unavailable"))?;
    let data: Option<Retained<AnyObject>> = unsafe {
        msg_send![
            data_class,
            dataWithBytes: bytes.as_ptr().cast::<c_void>(),
            length: bytes.len()
        ]
    };
    let data = data.ok_or_else(|| Error::failed("cannot allocate sound data"))?;
    let hint = type_hint(path);
    let player: Option<Retained<AnyObject>> = unsafe {
        let empty: Allocated<AnyObject> = msg_send![player_class, alloc];
        msg_send![
            empty,
            initWithData: &*data,
            fileTypeHint: hint.as_deref(),
            error: std::ptr::null_mut::<*mut AnyObject>()
        ]
    };
    let player = player.ok_or_else(|| Error::invalid("cannot decode the sound"))?;
    let duration: f64 = unsafe { msg_send![&*player, duration] };
    let channels: usize = unsafe { msg_send![&*player, numberOfChannels] };
    let format: Option<Retained<AnyObject>> = unsafe { msg_send![&*player, format] };
    let sample_rate: f64 = format
        .map(|format| unsafe { msg_send![&*format, sampleRate] })
        .unwrap_or(0.0);
    check_decoded(duration, sample_rate, channels)?;
    Ok(player)
}

impl Sound {
    fn start(path: &Path, playback: Playback) -> Result<Self> {
        if !playback.volume.is_finite() {
            return Err(Error::invalid("the volume is not a number"));
        }
        autoreleasepool(|_| {
            let player = load(path)?;
            let loops: isize = if playback.looping { -1 } else { 0 };
            let initial = playback.initial();
            let _: () = unsafe { msg_send![&*player, setVolume: initial] };
            let _: () = unsafe { msg_send![&*player, setNumberOfLoops: loops] };
            let started: bool = unsafe { msg_send![&*player, play] };
            if started {
                if initial != playback.volume {
                    let seconds = f64::from(playback.fade_in_ms) / 1000.0;
                    let _: () = unsafe {
                        msg_send![&*player, setVolume: playback.volume, fadeDuration: seconds]
                    };
                }
                Ok(Self(Some(player)))
            } else {
                Err(Error::failed("the sound did not start"))
            }
        })
    }

    fn playing(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|player| autoreleasepool(|_| unsafe { msg_send![&**player, isPlaying] }))
    }

    fn stop(&mut self) {
        autoreleasepool(|_| {
            if let Some(player) = self.0.take() {
                let _: () = unsafe { msg_send![&*player, stop] };
                drop(player);
            }
        });
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.stop();
    }
}

pub struct System;

pub(super) fn stopper(stop: impl FnOnce() + Send + 'static, thread: JoinHandle<()>) -> Subscription {
    Subscription::new(move || {
        stop();
        if thread.thread().id() != thread::current().id() {
            let _ = thread.join();
        }
    })
}

fn spawn_watch<B: WatchBackend>(
    backend: B,
    pace: WatchPace,
    report: Report,
) -> Result<Subscription> {
    let (messages, inbox) = mpsc::channel();
    let (started, ready) = mpsc::channel();
    let sender = messages.clone();
    let thread = thread::Builder::new()
        .name("volume-watch".into())
        .spawn(move || watch_loop(backend, pace, sender, inbox, started, report))
        .map_err(|error| Error::failed(error.to_string()))?;
    let subscription = stopper(
        move || {
            let _ = messages.send(Message::Stop);
        },
        thread,
    );
    ready
        .recv()
        .map_err(|error| Error::failed(error.to_string()))?;
    Ok(subscription)
}

impl Device for System {
    fn read(&self) -> Result<Volume> {
        volume_of(default_output()?)
    }

    fn set_level(&self, level: f32) -> Result<()> {
        let device = default_output()?;
        let level = level.clamp(0.0, 1.0);
        let channels = stereo_channels(device);
        let element = |element| output(kAudioDevicePropertyVolumeScalar, element);
        let set = put(device, element(kAudioObjectPropertyElementMain), level)
            || channels
                .into_iter()
                .fold(false, |any, side| put(device, element(side), level) | any);
        set.then_some(())
            .ok_or_else(|| Error::unsupported("this output has no volume control"))
    }

    fn set_muted(&self, muted: bool) -> Result<()> {
        let device = default_output()?;
        let value = u32::from(muted);
        let channels = stereo_channels(device);
        let element = |element| output(kAudioDevicePropertyMute, element);
        let set = put(device, element(kAudioObjectPropertyElementMain), value)
            || channels
                .into_iter()
                .fold(false, |any, side| put(device, element(side), value) | any);
        set.then_some(())
            .ok_or_else(|| Error::unsupported("this output cannot be muted"))
    }

    fn watch(&self, report: Report) -> Result<Subscription> {
        spawn_watch(CoreAudioBackend, WatchPace::default(), report)
    }

    fn outputs(&self) -> Result<Vec<Output>> {
        outputs::mac::outputs()
    }

    fn set_output(&self, id: &str) -> Result<()> {
        outputs::mac::set_output(id)
    }

    fn watch_outputs(&self, report: OutputsReport) -> Result<Subscription> {
        outputs::mac::watch_outputs(report)
    }

    fn play(&self, path: &Path, volume: f32, looping: bool, finished: Finished) -> Result<Subscription> {
        self.play_with(path, Playback::plain(volume, looping), finished)
    }

    fn play_with(
        &self,
        path: &Path,
        playback: Playback,
        finished: Finished,
    ) -> Result<Subscription> {
        let mut sound = Sound::start(path, playback)?;
        let started = std::time::Instant::now();
        let (stop, stopped) = mpsc::channel::<()>();
        let thread = thread::Builder::new()
            .name("fuyu-sound".into())
            .spawn(move || {
                loop {
                    let remaining = playback.limit.map(|limit| limit.saturating_sub(started.elapsed()));
                    let wait = remaining.map_or(PLAYING_CHECK, |left| left.min(PLAYING_CHECK));
                    match stopped.recv_timeout(wait) {
                        Err(RecvTimeoutError::Timeout) => {
                            if !sound.playing() || playback.limit.is_some_and(|limit| started.elapsed() >= limit) {
                                sound.stop();
                                break finished();
                            }
                        }
                        Ok(()) | Err(RecvTimeoutError::Disconnected) => break sound.stop(),
                    }
                }
            })
            .map_err(|error| Error::failed(error.to_string()))?;
        Ok(stopper(move || drop(stop), thread))
    }
}

#[cfg(test)]
mod tests;
