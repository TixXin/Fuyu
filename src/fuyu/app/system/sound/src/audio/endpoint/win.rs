use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::Duration,
};

use fuyu_system_sound::audio::Volume;
use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        Media::Audio::{
            AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole,
            Endpoints::{
                IAudioEndpointVolume, IAudioEndpointVolumeCallback,
                IAudioEndpointVolumeCallback_Impl,
            },
            IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
            MMDeviceEnumerator, eConsole, eMultimedia, eRender,
        },
        System::Com::{
            CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance,
            CoInitializeEx, CoUninitialize,
        },
    },
    core::{PCWSTR, Result},
};
use windows_core::implement;

const POLL_WITHOUT_EVENTS: Duration = Duration::from_millis(100);
const REOPEN_WITHOUT_DEVICE: Duration = Duration::from_secs(5);

struct Apartment(bool);

impl Apartment {
    fn enter() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER) }
}

fn default_volume(devices: &IMMDeviceEnumerator) -> Result<IAudioEndpointVolume> {
    let device = unsafe { devices.GetDefaultAudioEndpoint(eRender, eMultimedia) }
        .or_else(|_| unsafe { devices.GetDefaultAudioEndpoint(eRender, eConsole) })?;
    unsafe { device.Activate(CLSCTX_INPROC_SERVER, None) }
        .or_else(|_| unsafe { device.Activate(CLSCTX_ALL, None) })
}

fn volume_of(volume: &IAudioEndpointVolume) -> Result<Volume> {
    Ok(Volume {
        level: unsafe { volume.GetMasterVolumeLevelScalar() }?.clamp(0.0, 1.0),
        muted: unsafe { volume.GetMute() }?.as_bool(),
        unavailable: false,
    })
}

fn with_volume<T>(action: impl FnOnce(&IAudioEndpointVolume) -> Result<T>) -> Result<T> {
    let _apartment = Apartment::enter();
    let volume = default_volume(&enumerator()?)?;
    action(&volume)
}

pub fn read() -> Result<Volume> {
    with_volume(volume_of)
}

pub fn set_level(level: f32) -> Result<()> {
    with_volume(|volume| unsafe {
        volume.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null())
    })
}

pub fn set_muted(muted: bool) -> Result<()> {
    with_volume(|volume| unsafe { volume.SetMute(muted, std::ptr::null()) })
}

enum Message {
    Level(Volume),
    Device,
    Stop,
}

#[implement(IAudioEndpointVolumeCallback)]
struct LevelListener(Sender<Message>);

impl IAudioEndpointVolumeCallback_Impl for LevelListener_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if let Some(data) = unsafe { data.as_ref() } {
            let _ = self.0.send(Message::Level(Volume {
                level: data.fMasterVolume.clamp(0.0, 1.0),
                muted: data.bMuted.as_bool(),
                unavailable: false,
            }));
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceListener(Sender<Message>);

impl DeviceListener_Impl {
    fn changed(&self) -> Result<()> {
        let _ = self.0.send(Message::Device);
        Ok(())
    }
}

impl IMMNotificationClient_Impl for DeviceListener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.changed()
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.changed()
    }

    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender {
            self.changed()
        } else {
            Ok(())
        }
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

struct Followed {
    volume: IAudioEndpointVolume,
    listener: Option<IAudioEndpointVolumeCallback>,
}

impl Followed {
    fn open(devices: &IMMDeviceEnumerator, messages: &Sender<Message>) -> Option<Self> {
        let volume = default_volume(devices).ok()?;
        let listener: IAudioEndpointVolumeCallback = LevelListener(messages.clone()).into();
        let listener = unsafe { volume.RegisterControlChangeNotify(&listener) }
            .is_ok()
            .then_some(listener);
        Some(Self { volume, listener })
    }
}

impl Drop for Followed {
    fn drop(&mut self) {
        if let Some(listener) = &self.listener {
            let _ = unsafe { self.volume.UnregisterControlChangeNotify(listener) };
        }
    }
}

fn follow(
    messages: Sender<Message>,
    inbox: Receiver<Message>,
    started: Sender<Result<()>>,
    mut report: impl FnMut(Volume),
) {
    let _apartment = Apartment::enter();
    let devices = match enumerator() {
        Ok(devices) => devices,
        Err(error) => {
            let _ = started.send(Err(error));
            return;
        }
    };
    let watcher: IMMNotificationClient = DeviceListener(messages.clone()).into();
    let watching = unsafe { devices.RegisterEndpointNotificationCallback(&watcher) }.is_ok();
    let mut followed = Followed::open(&devices, &messages);
    if let Some(now) = followed.as_ref().and_then(|it| volume_of(&it.volume).ok()) {
        report(now);
    }
    let _ = started.send(Ok(()));
    loop {
        let wait = match &followed {
            Some(it) if it.listener.is_none() => Some(POLL_WITHOUT_EVENTS),
            _ if !watching => Some(REOPEN_WITHOUT_DEVICE),
            _ => None,
        };
        let message = match wait {
            Some(wait) => inbox.recv_timeout(wait),
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match message {
            Ok(Message::Level(reading)) => {
                report(reading);
                continue;
            }
            Ok(Message::Device) => followed = Followed::open(&devices, &messages),
            Err(RecvTimeoutError::Timeout) => {
                if followed.is_none() || !watching {
                    followed = Followed::open(&devices, &messages);
                }
            }
            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => break,
        }
        if let Some(now) = followed.as_ref().and_then(|it| volume_of(&it.volume).ok()) {
            report(now);
        }
    }
    drop(followed);
    if watching {
        let _ = unsafe { devices.UnregisterEndpointNotificationCallback(&watcher) };
    }
}

pub struct Watch {
    messages: Sender<Message>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.messages.send(Message::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub fn watch(report: impl FnMut(Volume) + Send + 'static) -> std::result::Result<Watch, String> {
    let (messages, inbox) = mpsc::channel();
    let (started, ready) = mpsc::channel();
    let sender = messages.clone();
    let thread = thread::Builder::new()
        .name("volume-watch".into())
        .spawn(move || follow(sender, inbox, started, report))
        .map_err(|error| error.to_string())?;
    let watch = Watch {
        messages,
        thread: Some(thread),
    };
    match ready.recv() {
        Ok(Ok(())) => Ok(watch),
        Ok(Err(error)) => Err(error.to_string()),
        Err(error) => Err(error.to_string()),
    }
}
