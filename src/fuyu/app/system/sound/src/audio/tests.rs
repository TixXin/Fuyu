use std::sync::MutexGuard;

use app_system_base::{Code, events::Recorder};

use super::*;

#[derive(Default)]
struct State {
    volume: Option<Volume>,
    report: Option<Report>,
    watches: usize,
    started: usize,
    stopped: usize,
    finished: Vec<Finished>,
    refuse_play: bool,
}

#[derive(Default, Clone)]
struct Fake(Arc<Mutex<State>>);

impl Fake {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn heard(level: f32, muted: bool) -> Self {
        let fake = Self::default();
        fake.state().volume = Some(Volume { level, muted });
        fake
    }

    fn report(&self, level: f32, muted: bool) {
        let report = self.state().report.take();
        if let Some(mut report) = report {
            report(Volume { level, muted });
            self.state().report = Some(report);
        }
    }
}

impl Device for Fake {
    fn read(&self) -> Result<Volume> {
        self.state()
            .volume
            .ok_or_else(|| Error::not_found("no output device"))
    }

    fn set_level(&self, level: f32) -> Result<()> {
        let mut state = self.state();
        let volume = state
            .volume
            .as_mut()
            .ok_or_else(|| Error::not_found("no output device"))?;
        volume.level = level;
        Ok(())
    }

    fn set_muted(&self, muted: bool) -> Result<()> {
        let mut state = self.state();
        let volume = state
            .volume
            .as_mut()
            .ok_or_else(|| Error::not_found("no output device"))?;
        volume.muted = muted;
        Ok(())
    }

    fn watch(&self, report: Report) -> Result<Subscription> {
        let mut state = self.state();
        state.report = Some(report);
        state.watches += 1;
        let fake = self.clone();
        Ok(Subscription::new(move || {
            let report = fake.state().report.take();
            drop(report);
        }))
    }

    fn play(&self, path: &Path, _: f32, _: bool, finished: Finished) -> Result<Subscription> {
        if path.ends_with("missing.wav") {
            return Err(Error::not_found("no such file"));
        }
        let mut state = self.state();
        if state.refuse_play {
            return Err(Error::failed("the output refused"));
        }
        state.started += 1;
        state.finished.push(finished);
        let fake = self.clone();
        Ok(Subscription::new(move || fake.state().stopped += 1))
    }
}

fn audio(fake: &Fake) -> (Audio, Arc<Recorder>) {
    let recorder = Arc::new(Recorder::default());
    let audio = Audio::new(Arc::new(fake.clone()), recorder.clone());
    (audio, recorder)
}

fn play(id: &str) -> Play {
    Play {
        id: id.into(),
        path: "C:/sounds/ding.wav".into(),
        volume: 0.5,
        looping: true,
    }
}

fn set(level: f32) -> SetVolume {
    SetVolume { level, from: None }
}

#[test]
fn raising_a_muted_output_unmutes_it_and_lowering_it_does_not() {
    let fake = Fake::heard(0.4, true);
    let (audio, _) = audio(&fake);
    audio.set_volume(set(0.3)).unwrap();
    assert_eq!(
        audio.volume(),
        Ok(Volume {
            level: 0.3,
            muted: true
        })
    );
    audio.set_volume(set(2.0)).unwrap();
    assert_eq!(
        audio.volume(),
        Ok(Volume {
            level: 1.0,
            muted: false
        })
    );
    audio.mute(Mute { muted: true }).unwrap();
    assert!(audio.volume().unwrap().muted);
}

#[test]
fn volume_calls_report_what_is_wrong() {
    let none = Fake::default();
    let (without, _) = audio(&none);
    assert_eq!(without.volume().unwrap_err().code, Code::NotFound);
    assert_eq!(
        without.set_volume(set(0.5)).unwrap_err().code,
        Code::NotFound
    );
    assert_eq!(
        without.mute(Mute { muted: true }).unwrap_err().code,
        Code::NotFound
    );
    let (some, _) = audio(&Fake::heard(0.5, false));
    assert_eq!(
        some.set_volume(set(f32::NAN)).unwrap_err().code,
        Code::Invalid
    );
}

#[test]
fn only_visible_changes_reach_subscribers_and_the_watch_ends_with_the_last_one() {
    let fake = Fake::heard(0.5, false);
    let (audio, recorder) = audio(&fake);
    let first = audio.subscribe("a").unwrap();
    let second = audio.subscribe("b").unwrap();
    assert_eq!(fake.state().watches, 1);
    assert_eq!(recorder.take().len(), 2, "each starts with the whole value");
    fake.report(0.501, false);
    assert!(recorder.take().is_empty(), "rounds to the same percent");
    fake.report(0.5, true);
    let seen = recorder.take();
    assert_eq!(seen.len(), 2);
    assert_eq!(
        (seen[0].service.as_str(), seen[0].event.as_str()),
        (SERVICE, "volume")
    );
    drop(first);
    assert!(fake.state().report.is_some());
    drop(second);
    assert!(fake.state().report.is_none());
}

#[test]
fn sounds_play_together_stop_alone_and_leave_with_their_owner() {
    let fake = Fake::heard(0.5, false);
    let (audio, _) = audio(&fake);
    audio.play("a", play("one")).unwrap();
    audio.play("a", play("two")).unwrap();
    audio.play("b", play("one")).unwrap();
    assert_eq!((audio.playing("a"), audio.playing("b")), (2, 1));
    audio.play("a", play("one")).unwrap();
    assert_eq!(fake.state().stopped, 1, "the same id replaces the sound");
    audio.stop("a", &Stop { id: "two".into() });
    audio.stop("a", &Stop { id: "gone".into() });
    assert_eq!((audio.playing("a"), fake.state().stopped), (1, 2));
    audio.release("a");
    assert_eq!((audio.playing("a"), audio.playing("b")), (0, 1));
    assert_eq!(fake.state().stopped, 3);
}

#[test]
fn a_finished_sound_frees_its_place_but_not_its_replacement() {
    let fake = Fake::heard(0.5, false);
    let (audio, _) = audio(&fake);
    audio.play("a", play("one")).unwrap();
    let old = fake.state().finished.remove(0);
    audio.play("a", play("one")).unwrap();
    old();
    assert_eq!(audio.playing("a"), 1);
    let new = fake.state().finished.remove(0);
    new();
    assert_eq!(audio.playing("a"), 0);
}

#[test]
fn sounds_that_cannot_play_are_refused_and_not_kept() {
    let fake = Fake::heard(0.5, false);
    let (audio, _) = audio(&fake);
    for number in 0..MAX_PLAYING {
        audio.play("a", play(&number.to_string())).unwrap();
    }
    assert_eq!(audio.play("a", play("more")).unwrap_err().code, Code::Busy);
    assert_eq!(audio.play("b", play("")).unwrap_err().code, Code::Invalid);
    let missing = Play {
        path: "C:/sounds/missing.wav".into(),
        ..play("one")
    };
    assert_eq!(audio.play("b", missing).unwrap_err().code, Code::NotFound);
    fake.state().refuse_play = true;
    assert_eq!(audio.play("b", play("one")).unwrap_err().code, Code::Failed);
    assert_eq!(audio.playing("b"), 0);
}

#[cfg(windows)]
#[test]
fn the_real_output_can_be_read_and_watched_and_plays_silence() {
    use app_system_base::test_dir::TestDir;
    use std::{sync::mpsc, time::Duration};

    match System.read() {
        Ok(volume) => assert!((0.0..=1.0).contains(&volume.level)),
        Err(error) => assert_eq!(error.code, Code::NotFound, "{error}"),
    }
    let watch = System.watch(Box::new(|_| {})).expect("watch");
    drop(watch);
    let missing = System.play(Path::new("Z:/no/such.wav"), 0.0, false, Box::new(|| {}));
    assert_eq!(missing.err().map(|error| error.code), Some(Code::NotFound));

    let folder = TestDir::new("silence");
    let path = folder.path().join("silence.wav");
    let mut wav = b"RIFF".to_vec();
    wav.extend_from_slice(&836u32.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&[
        16, 0, 0, 0, 1, 0, 1, 0, 0x40, 0x1F, 0, 0, 0x80, 0x3E, 0, 0, 2, 0, 16, 0,
    ]);
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&800u32.to_le_bytes());
    wav.extend_from_slice(&[0; 800]);
    std::fs::write(&path, wav).expect("write");
    let (done, finished) = mpsc::channel();
    let report: Finished = Box::new(move || {
        let _ = done.send(());
    });
    let Ok(sound) = System.play(&path, 1.0, false, report) else {
        return;
    };
    assert!(finished.recv_timeout(Duration::from_secs(10)).is_ok());
    drop(sound);
    let looping = System
        .play(&path, 1.0, true, Box::new(|| {}))
        .expect("loop");
    std::thread::sleep(Duration::from_millis(300));
    drop(looping);
}
