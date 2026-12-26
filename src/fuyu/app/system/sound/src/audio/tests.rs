use std::sync::MutexGuard;

use app_system_base::{
    Code,
    flow::{Heard, begin},
};
use serde_json::json;

use super::*;

#[derive(Default)]
struct State {
    volume: Option<Volume>,
    report: Option<Report>,
    watches: usize,
    started: usize,
    stopped: usize,
    played: Vec<PathBuf>,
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
        fake.state().volume = Some(Volume {
            level,
            muted,
            unavailable: false,
        });
        fake
    }

    fn report(&self, level: f32, muted: bool) {
        let report = self.state().report.take();
        if let Some(mut report) = report {
            report(Volume {
                level,
                muted,
                unavailable: false,
            });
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
        state.played.push(path.to_path_buf());
        state.finished.push(finished);
        let fake = self.clone();
        Ok(Subscription::new(move || fake.state().stopped += 1))
    }
}

fn audio(fake: &Fake) -> Audio {
    Audio::new(Arc::new(fake.clone()))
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
    let audio = audio(&fake);
    audio.set_volume(set(0.3)).unwrap();
    assert_eq!(
        audio.volume(),
        Ok(Volume {
            level: 0.3,
            muted: true,
            unavailable: false,
        })
    );
    audio.set_volume(set(2.0)).unwrap();
    assert_eq!(
        audio.volume(),
        Ok(Volume {
            level: 1.0,
            muted: false,
            unavailable: false,
        })
    );
    audio.mute(Mute { muted: true }).unwrap();
    assert!(audio.volume().unwrap().muted);
}

#[test]
fn volume_calls_report_what_is_wrong() {
    let none = Fake::default();
    let without = audio(&none);
    assert_eq!(without.volume().unwrap_err().code, Code::NotFound);
    assert_eq!(
        without.set_volume(set(0.5)).unwrap_err().code,
        Code::NotFound
    );
    assert_eq!(
        without.mute(Mute { muted: true }).unwrap_err().code,
        Code::NotFound
    );
    let some = audio(&Fake::heard(0.5, false));
    assert_eq!(
        some.set_volume(set(f32::NAN)).unwrap_err().code,
        Code::Invalid
    );
}

#[test]
fn only_visible_changes_are_passed_on_and_the_watch_ends_with_the_flow() {
    let fake = Fake::heard(0.5, false);
    let audio = audio(&fake);
    let heard = Heard::default();
    let mut flow = audio.watch(heard.out());
    assert!(begin(&mut flow).is_pending());
    assert_eq!(fake.state().watches, 1);
    assert_eq!(heard.take(), [json!({"level": 0.5, "muted": false})]);
    fake.report(0.501, false);
    assert!(heard.take().is_empty(), "rounds to the same percent");
    fake.report(0.8, true);
    assert_eq!(heard.take().len(), 1);
    drop(flow);
    assert!(fake.state().report.is_none());
}

#[test]
fn sounds_play_together_stop_alone_and_leave_with_their_owner() {
    let fake = Fake::heard(0.5, false);
    let audio = audio(&fake);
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
    let audio = audio(&fake);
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
fn finishing_and_replacing_the_same_sound_together_keeps_the_new_generation() {
    let playing = Owned::default();
    let entry = |generation| Playing { generation, _sound: None };
    let together = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for old in 0..1024 {
                together.wait();
                forget(&playing, "a", "one", old);
                together.wait();
            }
        });
        let mut missing = Vec::new();
        for old in 0..1024 {
            playing.insert("a", "one", entry(old));
            together.wait();
            playing.insert("a", "one", entry(old + 1));
            together.wait();
            if playing.with("a", "one", |sound| sound.generation) != Some(old + 1) {
                missing.push(old + 1);
            }
        }
        assert!(missing.is_empty(), "lost replacements: {missing:?}");
    });
}

#[test]
fn sounds_that_cannot_play_are_refused_and_not_kept() {
    let fake = Fake::heard(0.5, false);
    let audio = audio(&fake);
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

#[test]
fn built_in_chime_names_resolve_through_the_library_and_stop_with_their_owner() {
    let fake = Fake::heard(0.5, false);
    let audio = Audio::with_library(Arc::new(fake.clone()), |name: &str| match name {
        chime::COMPLETE => Ok(PathBuf::from("C:/chimes/complete.wav")),
        _ => Err(Error::not_found(format!("no such sound: {name}"))),
    });
    let request = Play {
        path: chime::own(chime::COMPLETE),
        ..play("ding")
    };
    audio.play("plugin-a", request).unwrap();
    assert_eq!(
        fake.state().played,
        [PathBuf::from("C:/chimes/complete.wav")]
    );
    assert_eq!(audio.playing("plugin-a"), 1);
    audio.release("plugin-a");
    assert_eq!((audio.playing("plugin-a"), fake.state().stopped), (0, 1));
}

#[test]
fn set_library_wires_chime_lookup_after_creation() {
    let fake = Fake::heard(0.5, false);
    let audio = audio(&fake);
    let request = Play {
        path: chime::own(chime::ACK),
        ..play("ack")
    };
    assert_eq!(
        audio.play("plugin-a", request.clone()).unwrap_err().code,
        Code::NotFound
    );
    assert!(fake.state().played.is_empty());
    audio.set_library(|name: &str| match name {
        chime::ACK => Ok(PathBuf::from("C:/chimes/ack.wav")),
        _ => Err(Error::not_found(format!("no such sound: {name}"))),
    });
    audio.play("plugin-a", request).unwrap();
    assert_eq!(fake.state().played, [PathBuf::from("C:/chimes/ack.wav")]);
}

#[test]
fn bad_or_unknown_chime_names_never_touch_the_device_or_escape() {
    use std::sync::atomic::AtomicUsize;

    let fake = Fake::heard(0.5, false);
    let looked_up = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&looked_up);
    let audio = Audio::with_library(Arc::new(fake.clone()), move |name: &str| {
        seen.fetch_add(1, Ordering::SeqCst);
        Err(Error::not_found(format!("no such sound: {name}")))
    });
    for bad in [
        "fuyu:",
        "fuyu:a/b",
        "fuyu:a\\b",
        "fuyu:..",
        "fuyu:../complete",
        "fuyu:a..b",
        "fuyu:a:b",
        "fuyu:complete\0",
    ] {
        let request = Play {
            path: bad.into(),
            ..play("bad")
        };
        assert_eq!(
            audio.play("plugin-a", request).unwrap_err().code,
            Code::NotFound,
            "{bad}"
        );
    }
    assert_eq!(looked_up.load(Ordering::SeqCst), 0);
    let unknown = Play {
        path: chime::own("does-not-exist"),
        ..play("unknown")
    };
    assert_eq!(
        audio.play("plugin-a", unknown).unwrap_err().code,
        Code::NotFound
    );
    assert_eq!(looked_up.load(Ordering::SeqCst), 1);
    assert!(fake.state().played.is_empty());
    assert_eq!(audio.playing("plugin-a"), 0);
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
