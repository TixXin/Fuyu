use std::{
    collections::BTreeSet,
    ffi::c_void,
    ptr::NonNull,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::Duration,
};

use app_system_base::{Error, Result, subscription::Subscription};
use fuyu_system_sound::audio::Output;
use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectID,
    AudioObjectPropertyAddress, kAudioDevicePropertyDataSource, kAudioDevicePropertyDeviceUID,
    kAudioDevicePropertyStreams, kAudioDevicePropertyTransportType, kAudioHardwarePropertyDevices,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyName, kAudioObjectPropertyScopeGlobal,
    kAudioObjectPropertyScopeInput, kAudioObjectPropertyScopeOutput,
};
use objc2_core_foundation::{CFRetained, CFString};

use super::{
    classify_macos, sort_outputs,
    super::{
        OutputsReport,
        mac::{
            DEFAULT_OUTPUT, DEVICE_ALIVE, Listener, Message, REOPEN_WITHOUT_DEVICE, address,
            default_output, get, is_settable, output, put, stopper, system_object,
        },
    },
};

const DEVICES_LIST: AudioObjectPropertyAddress = address(
    kAudioHardwarePropertyDevices,
    kAudioObjectPropertyScopeGlobal,
    kAudioObjectPropertyElementMain,
);

const OBJECT_NAME: AudioObjectPropertyAddress = address(
    kAudioObjectPropertyName,
    kAudioObjectPropertyScopeGlobal,
    kAudioObjectPropertyElementMain,
);

struct Detail {
    id: AudioObjectID,
    uid: String,
    name: String,
    transport_code: u32,
    has_input: bool,
}

fn data_size(object: AudioObjectID, mut at: AudioObjectPropertyAddress) -> Option<u32> {
    let mut size: u32 = 0;
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            object,
            NonNull::from(&mut at),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
        )
    };
    (status == 0).then_some(size)
}

fn devices() -> Result<Vec<AudioObjectID>> {
    let system = system_object();
    let item = size_of::<AudioObjectID>();
    let reported = data_size(system, DEVICES_LIST)
        .ok_or_else(|| Error::failed("cannot read audio devices"))?;
    let mut ids = vec![AudioObjectID::default(); reported as usize / item];
    if ids.is_empty() {
        return Ok(ids);
    }
    let Some(buffer) = NonNull::new(ids.as_mut_ptr()) else {
        return Ok(ids);
    };
    let capacity = (ids.len() * item) as u32;
    let mut size = capacity;
    let mut at = DEVICES_LIST;
    let status = unsafe {
        AudioObjectGetPropertyData(
            system,
            NonNull::from(&mut at),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            buffer.cast::<c_void>(),
        )
    };
    if status != 0 {
        return Err(Error::failed("cannot read audio devices"));
    }
    ids.truncate((size as usize).min(capacity as usize) / item);
    Ok(ids)
}

fn has_streams(device: AudioObjectID, scope: u32) -> bool {
    data_size(
        device,
        address(
            kAudioDevicePropertyStreams,
            scope,
            kAudioObjectPropertyElementMain,
        ),
    )
    .is_some_and(|size| size > 0)
}

fn text(device: AudioObjectID, selector: u32) -> Option<String> {
    let raw = get::<Option<NonNull<CFString>>>(
        device,
        address(
            selector,
            kAudioObjectPropertyScopeGlobal,
            kAudioObjectPropertyElementMain,
        ),
    )??;
    let value = unsafe { CFRetained::from_raw(raw) };
    Some(value.to_string())
}

fn details() -> Result<Vec<Detail>> {
    Ok(devices()?
        .into_iter()
        .filter(|&device| has_streams(device, kAudioObjectPropertyScopeOutput))
        .filter_map(|device| {
            let uid = text(device, kAudioDevicePropertyDeviceUID)
                .filter(|uid| !uid.is_empty())?;
            let name = text(device, kAudioObjectPropertyName)
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| uid.clone());
            let transport_code = get::<u32>(
                device,
                address(
                    kAudioDevicePropertyTransportType,
                    kAudioObjectPropertyScopeGlobal,
                    kAudioObjectPropertyElementMain,
                ),
            )
            .unwrap_or(0);
            Some(Detail {
                id: device,
                uid,
                name,
                transport_code,
                has_input: has_streams(device, kAudioObjectPropertyScopeInput),
            })
        })
        .collect())
}

fn snapshot() -> Result<(BTreeSet<AudioObjectID>, Vec<Output>)> {
    let default_id = default_output().ok();
    let found = details()?;
    let mut ids = BTreeSet::new();
    let mut list = Vec::with_capacity(found.len());
    for detail in found {
        ids.insert(detail.id);
        let is_default = default_id == Some(detail.id);
        let kind = classify_macos(detail.transport_code, detail.has_input, &detail.name);
        list.push(Output::new(detail.uid, detail.name, kind, is_default));
    }
    sort_outputs(&mut list);
    Ok((ids, list))
}

pub(in crate::audio) fn outputs() -> Result<Vec<Output>> {
    snapshot().map(|(_, list)| list)
}

pub(in crate::audio) fn set_output(id: &str) -> Result<()> {
    let found = details()?
        .into_iter()
        .find(|detail| detail.uid == id)
        .ok_or_else(|| Error::not_found("no such output device"))?;
    if !is_settable(system_object(), DEFAULT_OUTPUT) {
        return Err(Error::unsupported("switching audio output is unavailable"));
    }
    if put(system_object(), DEFAULT_OUTPUT, found.id) {
        Ok(())
    } else {
        Err(Error::failed("cannot switch the default output"))
    }
}

pub(in crate::audio) trait OutputsWatchBackend: Send + 'static {
    type SystemGuard;
    type DeviceGuard;

    fn watch_system(&self, sender: Sender<Message>) -> Option<Self::SystemGuard>;
    fn watch_devices(&self, ids: &[AudioObjectID], sender: Sender<Message>) -> Self::DeviceGuard;
    fn read_outputs(&self) -> Result<(BTreeSet<AudioObjectID>, Vec<Output>)>;
}

struct CoreAudioOutputsBackend;

impl OutputsWatchBackend for CoreAudioOutputsBackend {
    type SystemGuard = Listener;
    type DeviceGuard = Vec<Listener>;

    fn watch_system(&self, sender: Sender<Message>) -> Option<Self::SystemGuard> {
        let listener = Listener::new(system_object(), &[DEVICES_LIST, DEFAULT_OUTPUT], sender);
        let both = listener.watches(kAudioHardwarePropertyDevices)
            && listener.watches(DEFAULT_OUTPUT.mSelector);
        both.then_some(listener)
    }

    fn watch_devices(&self, ids: &[AudioObjectID], sender: Sender<Message>) -> Self::DeviceGuard {
        let addresses = [
            OBJECT_NAME,
            output(
                kAudioDevicePropertyDataSource,
                kAudioObjectPropertyElementMain,
            ),
            output(
                kAudioDevicePropertyStreams,
                kAudioObjectPropertyElementMain,
            ),
            DEVICE_ALIVE,
        ];
        ids.iter()
            .map(|&device| Listener::new(device, &addresses, sender.clone()))
            .collect()
    }

    fn read_outputs(&self) -> Result<(BTreeSet<AudioObjectID>, Vec<Output>)> {
        snapshot()
    }
}

fn outputs_watch_loop<B: OutputsWatchBackend>(
    backend: B,
    poll_interval: Duration,
    sender: Sender<Message>,
    inbox: Receiver<Message>,
    started: Sender<()>,
    mut report: OutputsReport,
) {
    let system_guard = backend.watch_system(sender.clone());
    let watching_system = system_guard.is_some();
    let mut tracked_ids = backend
        .read_outputs()
        .map(|(ids, _)| ids)
        .unwrap_or_default();
    let initial_ids: Vec<AudioObjectID> = tracked_ids.iter().copied().collect();
    let mut device_guard = backend.watch_devices(&initial_ids, sender.clone());
    let _ = started.send(());
    loop {
        let received = if watching_system {
            inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            inbox.recv_timeout(poll_interval)
        };
        match received {
            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Message::Device | Message::Volume) | Err(RecvTimeoutError::Timeout) => {
                let mut stop = false;
                while let Ok(next) = inbox.try_recv() {
                    if next == Message::Stop {
                        stop = true;
                        break;
                    }
                }
                if stop {
                    break;
                }
                if let Ok((next_ids, list)) = backend.read_outputs() {
                    if next_ids != tracked_ids {
                        drop(device_guard);
                        let ids: Vec<AudioObjectID> = next_ids.iter().copied().collect();
                        device_guard = backend.watch_devices(&ids, sender.clone());
                        tracked_ids = next_ids;
                    }
                    report(list);
                }
            }
        }
    }
    drop(device_guard);
    drop(system_guard);
}

pub(in crate::audio) fn spawn_outputs_watch<B: OutputsWatchBackend>(
    backend: B,
    poll_interval: Duration,
    report: OutputsReport,
) -> Result<Subscription> {
    let (messages, inbox) = mpsc::channel();
    let (started, ready) = mpsc::channel();
    let sender = messages.clone();
    let thread = thread::Builder::new()
        .name("outputs-watch".into())
        .spawn(move || outputs_watch_loop(backend, poll_interval, sender, inbox, started, report))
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

pub(in crate::audio) fn watch_outputs(report: OutputsReport) -> Result<Subscription> {
    spawn_outputs_watch(CoreAudioOutputsBackend, REOPEN_WITHOUT_DEVICE, report)
}
