use std::sync::{Mutex, PoisonError};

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
    autoreleasepool(|_| {
        let class = AnyClass::get(c"NSSound").ok_or("macOS sounds are unavailable.")?;
        let data = NSData::with_bytes(wav);
        let sound: Option<Retained<AnyObject>> = unsafe {
            let empty: Allocated<AnyObject> = msg_send![class, alloc];
            msg_send![empty, initWithData: &*data]
        };
        let sound = sound.ok_or("macOS could not read the sound.")?;
        let started: bool = unsafe { msg_send![&*sound, play] };
        if !started {
            return Err("macOS could not play the sound.".into());
        }
        *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some(Playing { _sound: sound });
        Ok(())
    })
}
