use std::{
    ffi::c_void,
    path::Path,
    ptr::NonNull,
    sync::mpsc::{self, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::Duration,
};

use app_system_base::{Error, Result, subscription::Subscription};
use fuyu_system_sound::audio::Volume;
use objc2::{
    msg_send,
    rc::{Allocated, Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject},
};
use objc2_core_audio::{
    AudioObjectAddPropertyListener, AudioObjectGetPropertyData, AudioObjectID,
    AudioObjectPropertyAddress, AudioObjectRemovePropertyListener, AudioObjectSetPropertyData,
    kAudioDevicePropertyMute, kAudioDevicePropertyVolumeScalar,
    kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject,
};
use objc2_foundation::NSString;

use super::{Device, Finished, Report};

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

const LEFT: u32 = 1;
const RIGHT: u32 = 2;
const PLAYING_CHECK: Duration = Duration::from_millis(200);

const fn address(selector: u32, scope: u32, element: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: scope,
        mElement: element,
    }
}

const fn output(selector: u32, element: u32) -> AudioObjectPropertyAddress {
    address(selector, kAudioObjectPropertyScopeOutput, element)
}

const DEFAULT_OUTPUT: AudioObjectPropertyAddress = address(
    kAudioHardwarePropertyDefaultOutputDevice,
    kAudioObjectPropertyScopeGlobal,
    kAudioObjectPropertyElementMain,
);

const WATCHED: [AudioObjectPropertyAddress; 4] = [
    output(
        kAudioDevicePropertyVolumeScalar,
        kAudioObjectPropertyElementMain,
    ),
    output(kAudioDevicePropertyVolumeScalar, LEFT),
    output(kAudioDevicePropertyVolumeScalar, RIGHT),
    output(kAudioDevicePropertyMute, kAudioObjectPropertyElementMain),
];

fn system_object() -> AudioObjectID {
    kAudioObjectSystemObject as AudioObjectID
}

fn get<T: Copy + Default>(object: AudioObjectID, mut at: AudioObjectPropertyAddress) -> Option<T> {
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
    (status == 0).then_some(value)
}

fn put<T>(object: AudioObjectID, mut at: AudioObjectPropertyAddress, value: T) -> bool {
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

fn default_output() -> Result<AudioObjectID> {
    get::<AudioObjectID>(system_object(), DEFAULT_OUTPUT)
        .filter(|&device| device != 0)
        .ok_or_else(|| Error::not_found("there is no output device"))
}

fn level_of(device: AudioObjectID) -> Option<f32> {
    let channel = |element| get::<f32>(device, output(kAudioDevicePropertyVolumeScalar, element));
    channel(kAudioObjectPropertyElementMain).or_else(|| match (channel(LEFT), channel(RIGHT)) {
        (Some(left), Some(right)) => Some((left + right) / 2.0),
        (one, other) => one.or(other),
    })
}

fn volume_of(device: AudioObjectID) -> Result<Volume> {
    let level =
        level_of(device).ok_or_else(|| Error::unsupported("this output has no volume control"))?;
    let mute = output(kAudioDevicePropertyMute, kAudioObjectPropertyElementMain);
    Ok(Volume {
        level: level.clamp(0.0, 1.0),
        muted: get::<u32>(device, mute).is_some_and(|muted| muted != 0),
    })
}

enum Message {
    Volume,
    Device,
    Stop,
}

struct Listener {
    object: AudioObjectID,
    addresses: Vec<AudioObjectPropertyAddress>,
    context: *mut (Sender<Message>, bool),
}

unsafe extern "C-unwind" fn changed(
    _: AudioObjectID,
    _: u32,
    _: NonNull<AudioObjectPropertyAddress>,
    context: *mut c_void,
) -> i32 {
    if let Some((messages, device)) =
        unsafe { (context as *const (Sender<Message>, bool)).as_ref() }
    {
        let message = if *device {
            Message::Device
        } else {
            Message::Volume
        };
        let _ = messages.send(message);
    }
    0
}

impl Listener {
    fn new(
        object: AudioObjectID,
        wanted: &[AudioObjectPropertyAddress],
        messages: Sender<Message>,
        device: bool,
    ) -> Self {
        let context = Box::into_raw(Box::new((messages, device)));
        let addresses = wanted
            .iter()
            .copied()
            .filter(|at| {
                let mut at = *at;
                let status = unsafe {
                    AudioObjectAddPropertyListener(
                        object,
                        NonNull::from(&mut at),
                        Some(changed),
                        context.cast::<c_void>(),
                    )
                };
                status == 0
            })
            .collect();
        Self {
            object,
            addresses,
            context,
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        for at in &self.addresses {
            let mut at = *at;
            unsafe {
                AudioObjectRemovePropertyListener(
                    self.object,
                    NonNull::from(&mut at),
                    Some(changed),
                    self.context.cast::<c_void>(),
                );
            }
        }
        drop(unsafe { Box::from_raw(self.context) });
    }
}

struct Sound(Retained<AnyObject>);

unsafe impl Send for Sound {}

impl Sound {
    fn start(path: &Path, volume: f32, looping: bool) -> Result<Self> {
        if !path.is_file() {
            return Err(Error::not_found("cannot read the sound file"));
        }
        autoreleasepool(|_| {
            let class = AnyClass::get(c"NSSound")
                .ok_or_else(|| Error::unsupported("sounds are unavailable"))?;
            let path = NSString::from_str(&path.to_string_lossy());
            let sound: Option<Retained<AnyObject>> = unsafe {
                let empty: Allocated<AnyObject> = msg_send![class, alloc];
                msg_send![empty, initWithContentsOfFile: &*path, byReference: false]
            };
            let sound = sound.ok_or_else(|| Error::invalid("cannot decode the sound"))?;
            let _: () = unsafe { msg_send![&*sound, setVolume: volume] };
            let _: () = unsafe { msg_send![&*sound, setLoops: looping] };
            let started: bool = unsafe { msg_send![&*sound, play] };
            if started {
                Ok(Self(sound))
            } else {
                Err(Error::failed("the sound did not start"))
            }
        })
    }

    fn playing(&self) -> bool {
        unsafe { msg_send![&*self.0, isPlaying] }
    }

    fn stop(&self) {
        let _: bool = unsafe { msg_send![&*self.0, stop] };
    }
}

pub struct System;

fn stopper(stop: impl FnOnce() + Send + 'static, thread: JoinHandle<()>) -> Subscription {
    Subscription::new(move || {
        stop();
        if thread.thread().id() != thread::current().id() {
            let _ = thread.join();
        }
    })
}

impl Device for System {
    fn read(&self) -> Result<Volume> {
        volume_of(default_output()?)
    }

    fn set_level(&self, level: f32) -> Result<()> {
        let device = default_output()?;
        let level = level.clamp(0.0, 1.0);
        let element = |element| output(kAudioDevicePropertyVolumeScalar, element);
        let set = put(device, element(kAudioObjectPropertyElementMain), level)
            || [LEFT, RIGHT]
                .into_iter()
                .fold(false, |any, side| put(device, element(side), level) | any);
        set.then_some(())
            .ok_or_else(|| Error::unsupported("this output has no volume control"))
    }

    fn set_muted(&self, muted: bool) -> Result<()> {
        let device = default_output()?;
        let mute = output(kAudioDevicePropertyMute, kAudioObjectPropertyElementMain);
        put(device, mute, u32::from(muted))
            .then_some(())
            .ok_or_else(|| Error::unsupported("this output cannot be muted"))
    }

    fn watch(&self, mut report: Report) -> Result<Subscription> {
        let (messages, inbox) = mpsc::channel();
        let sender = messages.clone();
        let thread = thread::Builder::new()
            .name("volume-watch".into())
            .spawn(move || {
                let _outputs =
                    Listener::new(system_object(), &[DEFAULT_OUTPUT], sender.clone(), true);
                let follow = || {
                    default_output()
                        .ok()
                        .map(|device| Listener::new(device, &WATCHED, sender.clone(), false))
                };
                let mut followed = follow();
                while let Ok(message) = inbox.recv() {
                    match message {
                        Message::Stop => break,
                        Message::Device => followed = follow(),
                        Message::Volume => {}
                    }
                    if let Some(now) = followed.as_ref().and_then(|it| volume_of(it.object).ok()) {
                        report(now);
                    }
                }
            })
            .map_err(|error| Error::failed(error.to_string()))?;
        Ok(stopper(
            move || {
                let _ = messages.send(Message::Stop);
            },
            thread,
        ))
    }

    fn play(
        &self,
        path: &Path,
        volume: f32,
        looping: bool,
        finished: Finished,
    ) -> Result<Subscription> {
        let sound = Sound::start(path, volume, looping)?;
        let (stop, stopped) = mpsc::channel::<()>();
        let thread = thread::Builder::new()
            .name("fuyu-sound".into())
            .spawn(move || {
                loop {
                    match stopped.recv_timeout(PLAYING_CHECK) {
                        Err(RecvTimeoutError::Timeout) if sound.playing() => {}
                        Err(RecvTimeoutError::Timeout) => break finished(),
                        Ok(()) | Err(RecvTimeoutError::Disconnected) => break sound.stop(),
                    }
                }
            })
            .map_err(|error| Error::failed(error.to_string()))?;
        Ok(stopper(move || drop(stop), thread))
    }
}
