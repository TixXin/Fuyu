use std::{
    sync::{Arc, OnceLock, atomic::AtomicU64},
    thread,
    time::Duration,
};

use app_system_base::{Error, Result};
use fuyu_system_sound::media_session::Key;
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, SendInput, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
};

use super::{Device, Hear, Output, Players, Program, Trouble, outputs, sessions::Sessions};

const HELD: Duration = Duration::from_millis(80);

#[derive(Default)]
pub struct System {
    keys: Arc<AtomicU64>,
    has_apartment: OnceLock<bool>,
}

impl Device for System {
    fn open(&self, hear: Hear) -> std::result::Result<Box<dyn Players>, Trouble> {
        let start = || unsafe { CoIncrementMTAUsage() }.is_ok();
        if !self.has_apartment.get_or_init(start) {
            return Err(Trouble::Lost("COM could not be started".into()));
        }
        Ok(Box::new(Sessions::open(hear, Arc::clone(&self.keys))?))
    }

    fn press(&self, key: Key) -> Result<()> {
        send(key, KEYEVENTF_EXTENDEDKEY)?;
        thread::sleep(HELD);
        send(key, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP)
    }

    fn outputs(&self) -> Result<Vec<Output>> {
        outputs::outputs()
    }

    fn programs(&self) -> Result<Vec<Program>> {
        outputs::programs()
    }
}

fn send(key: Key, flags: KEYBD_EVENT_FLAGS) -> Result<()> {
    let key = match key {
        Key::PlayPause => VK_MEDIA_PLAY_PAUSE,
        Key::Next => VK_MEDIA_NEXT_TRACK,
        Key::Previous => VK_MEDIA_PREV_TRACK,
    };
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let sent = unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
    if sent == 1 {
        Ok(())
    } else {
        Err(Error::failed("the key could not be pressed"))
    }
}
