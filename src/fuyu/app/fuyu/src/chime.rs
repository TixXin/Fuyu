use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::Duration,
};

use app_system_all::Audio;
use app_system_base::{Error, Result, path::to_slash};
use fuyu_system_base::timer::Notice;
use fuyu_system_sound::audio::{Play, Stop, chime};

use crate::ring::FUYU;

const SOUNDS: [(&str, &[u8]); 10] = [
    (chime::ACK, include_bytes!("../sounds/ack.wav")),
    (chime::APPROVAL, include_bytes!("../sounds/approval.wav")),
    (chime::COMPACT, include_bytes!("../sounds/compact.wav")),
    (chime::COMPLETE, include_bytes!("../sounds/complete.wav")),
    (chime::ERROR, include_bytes!("../sounds/error.wav")),
    (chime::IDLE, include_bytes!("../sounds/idle.wav")),
    (chime::QUESTION, include_bytes!("../sounds/question.wav")),
    (chime::QUOTA_LOW, include_bytes!("../sounds/quota-low.wav")),
    (chime::QUOTA_RESET, include_bytes!("../sounds/quota-reset.wav")),
    (chime::START, include_bytes!("../sounds/start.wav")),
];
const LONGEST: Duration = Duration::from_secs(5 * 60);

type Finished = Box<dyn FnOnce() + Send>;

trait Speaker: Send + Sync {
    fn play(&self, request: Play, limit: Option<Duration>, finished: Finished) -> Result<()>;
    fn stop(&self, request: &Stop);
}

impl Speaker for Audio {
    fn play(&self, request: Play, limit: Option<Duration>, finished: Finished) -> Result<()> {
        self.play_for(FUYU, request, limit, finished)
    }

    fn stop(&self, request: &Stop) {
        Audio::stop(self, FUYU, request);
    }
}

#[derive(Clone)]
pub struct SoundLibrary {
    folder: PathBuf,
    writing: Arc<Mutex<()>>,
}

impl SoundLibrary {
    fn new(folder: PathBuf) -> Self {
        Self { folder, writing: Arc::new(Mutex::new(())) }
    }

    fn ensure(&self, name: &str, wav: &[u8]) -> Result<PathBuf> {
        let _guard = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let path = self.folder.join(format!("{name}.wav"));
        if fs::read(&path).ok().as_deref() != Some(wav) {
            fs::create_dir_all(&self.folder)
                .map_err(|error| Error::failed(format!("the sound {name} is not on the disk: {error}")))?;
            fs::write(&path, wav)
                .map_err(|error| Error::failed(format!("the sound {name} is not on the disk: {error}")))?;
        }
        Ok(path)
    }

    pub fn resolve(&self, name: &str) -> Result<PathBuf> {
        let Some((known, wav)) = lookup(name) else {
            return Err(Error::not_found(format!("no such sound: {name}")));
        };
        self.ensure(known, wav)
    }
}

pub struct Chime {
    library: SoundLibrary,
    audio: OnceLock<Arc<dyn Speaker>>,
    playing: Mutex<Playing>,
}

#[derive(Default)]
struct Playing {
    last: u64,
    now: HashMap<String, String>,
}

#[derive(Clone)]
pub(crate) struct Ringing {
    key: String,
    mark: String,
}

pub fn lookup(name: &str) -> Option<(&'static str, &'static [u8])> {
    SOUNDS.iter().copied().find(|(known, _)| *known == name)
}

fn length(wav: &[u8]) -> Duration {
    Audio::wav_duration(wav).unwrap_or(Duration::ZERO)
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
        Self { library: SoundLibrary::new(folder), audio: OnceLock::new(), playing: Mutex::default() }
    }

    pub fn library(&self) -> SoundLibrary {
        self.library.clone()
    }

    pub fn plays_on(&self, audio: Arc<Audio>) {
        drop(self.audio.set(audio));
    }

    fn playing(&self) -> MutexGuard<'_, Playing> {
        self.playing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn reserve(&self, key: &str) -> Ringing {
        let (mark, previous) = {
            let mut playing = self.playing();
            playing.last += 1;
            let mark = format!("ring {}", playing.last);
            let previous = playing.now.insert(key.to_owned(), mark.clone());
            (mark, previous)
        };
        if let (Some(audio), Some(id)) = (self.audio.get(), previous) {
            audio.stop(&Stop::new(id));
        }
        Ringing { key: key.to_owned(), mark }
    }

    fn current(&self, ring: &Ringing) -> bool {
        self.playing().now.get(&ring.key) == Some(&ring.mark)
    }

    fn finished(&self, ring: &Ringing) {
        let mut playing = self.playing();
        if playing.now.get(&ring.key) == Some(&ring.mark) {
            playing.now.remove(&ring.key);
        }
    }

    pub(crate) fn ring_notice(self: &Arc<Self>, ring: Ringing, notice: Notice) {
        if !self.current(&ring) {
            return;
        }
        let Some(sound) = notice.sound.as_deref().filter(|_| notice.valid_volume()) else {
            return self.finished(&ring);
        };
        let Some(audio) = self.audio.get() else {
            self.finished(&ring);
            return log::warn!("the sound {sound} cannot be played");
        };
        let (name, wav) = match lookup(sound) {
            Some(found) => found,
            None => {
                log::warn!("unknown timer sound {sound}, falling back to {}", chime::COMPLETE);
                lookup(chime::COMPLETE).expect("complete chime is bundled")
            }
        };
        let path = match self.library.ensure(name, wav) {
            Ok(path) => to_slash(&path),
            Err(error) => {
                self.finished(&ring);
                return log::warn!("{}", error.message);
            }
        };
        let until = rings_for(length(wav), notice.repeat);
        let mut request = Play::new(ring.mark.clone(), path)
            .with_fade_in_ms(notice.fade_in_ms)
            .with_looping(until.is_some());
        if let Some(volume) = notice.volume {
            request = request.with_volume(volume);
        }
        let (owner, ended) = (Arc::downgrade(self), ring.clone());
        let finished: Finished = Box::new(move || {
            if let Some(chime) = owner.upgrade() {
                chime.finished(&ended);
            }
        });
        if !self.current(&ring) {
            return;
        }
        if let Err(error) = audio.play(request, until, finished) {
            self.finished(&ring);
            return log::warn!("the sound {name} did not play: {}", error.message);
        }
        if !self.current(&ring) {
            audio.stop(&Stop::new(ring.mark));
        }
    }

    pub fn hush(&self, id: &str) {
        let mark = self.playing().now.remove(id);
        if let (Some(audio), Some(id)) = (self.audio.get(), mark) {
            audio.stop(&Stop::new(id));
        }
    }
}

#[cfg(test)]
type Heard<T> = Arc<Mutex<Vec<T>>>;

#[cfg(test)]
mod race;

#[cfg(test)]
impl Chime {
    pub(crate) fn test_recorded(folder: PathBuf) -> (Arc<Self>, Heard<Play>, Heard<String>) {
        #[derive(Default)]
        struct Recorded {
            played: Arc<Mutex<Vec<Play>>>,
            stopped: Arc<Mutex<Vec<String>>>,
        }
        impl Speaker for Recorded {
            fn play(&self, request: Play, _: Option<Duration>, _: Finished) -> Result<()> {
                self.played.lock().unwrap().push(request);
                Ok(())
            }
            fn stop(&self, request: &Stop) {
                self.stopped.lock().unwrap().push(request.id.clone());
            }
        }
        let speaker = Arc::new(Recorded::default());
        let chime = Arc::new(Self::new(folder));
        drop(chime.audio.set(speaker.clone()));
        (chime, Arc::clone(&speaker.played), Arc::clone(&speaker.stopped))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use app_system_base::Code;

    use super::*;

    #[derive(Default)]
    struct FakeSpeaker {
        played: Mutex<Vec<Play>>,
        stopped: Mutex<Vec<String>>,
    }

    impl Speaker for FakeSpeaker {
        fn play(&self, request: Play, _: Option<Duration>, _: Finished) -> Result<()> {
            self.played.lock().unwrap().push(request);
            Ok(())
        }

        fn stop(&self, request: &Stop) {
            self.stopped.lock().unwrap().push(request.id.clone());
        }
    }

    #[test]
    fn bundled_sounds_match_contract_constants_one_to_one() {
        let bundled: BTreeSet<&str> = SOUNDS.iter().map(|(name, _)| *name).collect();
        let contract: BTreeSet<&str> = chime::ALL.iter().copied().collect();
        assert_eq!(bundled.len(), SOUNDS.len());
        assert_eq!(contract.len(), chime::ALL.len());
        assert_eq!(bundled, contract);
    }

    #[test]
    fn every_bundled_sound_decodes_with_a_sensible_duration() {
        for (name, wav) in SOUNDS {
            let once = Audio::wav_duration(wav).unwrap_or_else(|| panic!("{name} failed to decode"));
            assert!(once > Duration::from_millis(200) && once < Duration::from_secs(5), "{name}: {once:?}");
        }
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
    fn files_are_written_lazily_and_mended_when_wrong_length_or_corrupted() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path().join("sounds");
        let chime = Chime::new(dir.clone());
        assert!(!dir.exists());

        let path = chime.library().resolve(chime::ACK).unwrap();
        let original = lookup(chime::ACK).unwrap().1;
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(!dir.join("complete.wav").exists());

        fs::write(&path, b"broken").unwrap();
        assert_eq!(fs::read(chime.library().resolve(chime::ACK).unwrap()).unwrap(), original);

        let mut corrupted = original.to_vec();
        corrupted[0] ^= 0xFF;
        fs::write(&path, &corrupted).unwrap();
        assert_eq!(fs::read(chime.library().resolve(chime::ACK).unwrap()).unwrap(), original);

        assert_eq!(chime.library().resolve("unknown").unwrap_err().code, Code::NotFound);
        assert_eq!(chime.library().resolve("../ack").unwrap_err().code, Code::NotFound);
    }

    #[test]
    fn unknown_timer_sound_falls_back_to_complete_and_hush_stops_ringing() {
        let folder = tempfile::tempdir().unwrap();
        let chime = Arc::new(Chime::new(folder.path().join("sounds")));
        let speaker = Arc::new(FakeSpeaker::default());
        drop(chime.audio.set(speaker.clone()));

        for (key, name, repeat) in [("t1", chime::QUESTION, 1), ("t2", "not-a-real-chime", 1), ("t3", chime::COMPLETE, 0)] {
            let notice = Notice::new("tea".into()).with_sound(Some(name.into())).with_repeat(repeat);
            chime.ring_notice(chime.reserve(key), notice);
        }
        chime.hush("t3");

        let played = speaker.played.lock().unwrap();
        assert_eq!(played.len(), 3);
        assert_eq!((played[0].volume, played[0].fade_in_ms), (1.0, 0));
        assert!(played[0].path.ends_with("/question.wav") && !played[0].looping);
        assert!(played[1].path.ends_with("/complete.wav") && !played[1].looping);
        assert!(played[2].path.ends_with("/complete.wav") && played[2].looping);
        assert_eq!(*speaker.stopped.lock().unwrap(), vec![played[2].id.clone()]);
    }
}
