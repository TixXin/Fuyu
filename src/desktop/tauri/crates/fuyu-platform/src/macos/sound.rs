use std::{
    fs,
    path::Path,
    sync::{Mutex, PoisonError},
};

use objc2::{
    msg_send,
    rc::{autoreleasepool, Allocated, Retained},
    runtime::{AnyClass, AnyObject},
};
use objc2_foundation::NSData;

struct Playing {
    _sound: Retained<AnyObject>,
}

unsafe impl Send for Playing {}

static LAST: Mutex<Option<Playing>> = Mutex::new(None);

pub fn play(wav: &'static [u8]) -> Result<(), String> {
    play_bytes(wav, 1.0)
}

pub fn play_bytes(bytes: &[u8], volume: f32) -> Result<(), String> {
    let gain = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 1.0 };
    autoreleasepool(|_| {
        let class = AnyClass::get(c"NSSound").ok_or("macOS sounds are unavailable.")?;
        let data = NSData::with_bytes(bytes);
        let sound: Option<Retained<AnyObject>> = unsafe {
            let empty: Allocated<AnyObject> = msg_send![class, alloc];
            msg_send![empty, initWithData: &*data]
        };
        let sound = sound.ok_or("macOS could not read the sound.")?;
        let _: () = unsafe { msg_send![&*sound, setVolume: gain] };
        let started: bool = unsafe { msg_send![&*sound, play] };
        if !started {
            return Err("macOS could not play the sound.".into());
        }
        *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some(Playing { _sound: sound });
        Ok(())
    })
}

pub fn play_file(path: &Path, volume: f32) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|error| format!("Could not read sound file: {error}"))?;
    play_bytes(&bytes, volume)
}
