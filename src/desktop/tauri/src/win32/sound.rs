use windows::{
    core::PCWSTR,
    Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT},
};

pub(crate) fn play(wav: &'static [u8]) -> Result<(), String> {
    let started = unsafe { PlaySoundW(PCWSTR(wav.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    if started.as_bool() {
        Ok(())
    } else {
        Err("Windows could not play the sound.".into())
    }
}
