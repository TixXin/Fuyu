use std::{
    collections::HashMap,
    fs, io,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::Duration,
};

use app_system_all::Audio;
use fuyu_system_sound::audio::{Play, Stop};

use crate::ring::FUYU;

const SOUNDS: [(&str, &[u8]); 1] = [("complete", include_bytes!("../sounds/complete.wav"))];
const HEADER: usize = 44;
const LONGEST: Duration = Duration::from_secs(5 * 60);

pub struct Chime {
    folder: PathBuf,
    audio: OnceLock<Arc<Audio>>,
    playing: Mutex<Playing>,
}

#[derive(Default)]
struct Playing {
    last: u64,
    now: HashMap<String, String>,
}

fn length(wav: &[u8]) -> Duration {
    let rate = wav.get(28..32).and_then(|bytes| bytes.try_into().ok()).map_or(0, u32::from_le_bytes);
    let sound = wav.len().saturating_sub(HEADER);
    if rate == 0 { Duration::ZERO } else { Duration::from_secs_f64(sound as f64 / f64::from(rate)) }
}

fn rings_for(once: Duration, repeat: u32) -> Option<Duration> {
    match repeat {
        1 => None,
        0 => Some(LONGEST),
        times => Some((once * times).min(LONGEST)),
    }
}

impl Chime {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder, audio: OnceLock::new(), playing: Mutex::default() }
    }

    pub fn plays_on(&self, audio: Arc<Audio>) {
        drop(self.audio.set(audio));
    }

    fn playing(&self) -> MutexGuard<'_, Playing> {
        self.playing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn file(&self, name: &str, wav: &[u8]) -> io::Result<PathBuf> {
        let path = self.folder.join(format!("{name}.wav"));
        if fs::metadata(&path).map(|about| about.len()).ok() != Some(wav.len() as u64) {
            fs::create_dir_all(&self.folder)?;
            fs::write(&path, wav)?;
        }
        Ok(path)
    }

    pub fn ring(&self, id: &str, sound: &str, repeat: u32) {
        let (Some(audio), Some((name, wav))) = (self.audio.get(), SOUNDS.iter().find(|(name, _)| *name == sound)) else {
            return log::warn!("the sound {sound} cannot be played");
        };
        let path = match self.file(name, wav) {
            Ok(path) => path.to_string_lossy().replace('\\', "/"),
            Err(error) => return log::warn!("the sound {sound} is not on the disk: {error}"),
        };
        self.hush(id);
        let mark = {
            let mut playing = self.playing();
            playing.last += 1;
            let mark = format!("ring {}", playing.last);
            playing.now.insert(id.to_owned(), mark.clone());
            mark
        };
        let until = rings_for(length(wav), repeat);
        if let Err(error) = audio.play(FUYU, Play { id: mark.clone(), path, volume: 1.0, looping: until.is_some() }) {
            return log::warn!("the sound {sound} did not play: {}", error.message);
        }
        if let Some(until) = until {
            let audio = Arc::clone(audio);
            drop(std::thread::Builder::new().name("chime".into()).spawn(move || {
                std::thread::sleep(until);
                audio.stop(FUYU, &Stop { id: mark });
            }));
        }
    }

    pub fn hush(&self, id: &str) {
        let mark = self.playing().now.remove(id);
        if let (Some(audio), Some(id)) = (self.audio.get(), mark) {
            audio.stop(FUYU, &Stop { id });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_is_as_long_as_its_file_says() {
        let once = length(SOUNDS[0].1);
        assert!(once > Duration::from_millis(500) && once < Duration::from_secs(5), "{once:?}");
        assert_eq!(length(b"RIFF"), Duration::ZERO);
    }

    #[test]
    fn it_rings_as_often_as_asked_and_never_for_ever() {
        let once = Duration::from_secs(2);
        assert_eq!(rings_for(once, 1), None);
        assert_eq!(rings_for(once, 3), Some(Duration::from_secs(6)));
        assert_eq!(rings_for(once, 0), Some(LONGEST));
        assert_eq!(rings_for(once, u32::MAX), Some(LONGEST));
    }

    #[test]
    fn the_file_is_written_once_and_mended() {
        let folder = tempfile::tempdir().unwrap();
        let chime = Chime::new(folder.path().join("sounds"));
        let path = chime.file("complete", b"abc").unwrap();
        fs::write(&path, b"broken").unwrap();
        assert_eq!(fs::read(chime.file("complete", b"abc").unwrap()).unwrap(), b"abc");
    }
}
