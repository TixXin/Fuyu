use std::{sync::MutexGuard, thread};

use app_system_base::{
    Code,
    contract::Caller,
    flow::{Heard, begin},
    oneshot::wait,
};
use fuyu_system_sound::audio::{Audio as Contract, OutputKind};
use serde_json::json;

use super::*;

#[derive(Default)]
struct State {
    volume: Option<Volume>,
    report: Option<Report>,
    watches: usize,
    outputs: Vec<Output>,
    outputs_report: Option<OutputsReport>,
    outputs_watches: usize,
    started: usize,
    stopped: usize,
    played: Vec<PathBuf>,
    playback: Vec<Playback>,
    finished: Vec<Finished>,
    refuse_play: bool,
    threads: Vec<thread::ThreadId>,
}

#[derive(Default, Clone)]
struct Fake(Arc<Mutex<State>>);

impl Fake {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn heard(level: f32, muted: bool) -> Self {
        let fake = Self::default();
        fake.state().volume = Some(Volume::new(level, muted, false));
        fake
    }

    fn report(&self, level: f32, muted: bool) {
        let report = self.state().report.take();
        if let Some(mut report) = report {
            report(Volume::new(level, muted, false));
            self.state().report = Some(report);
        }
    }

    fn report_outputs(&self, outputs: Vec<Output>) {
        let report = self.state().outputs_report.take();
        if let Some(mut report) = report {
            report(outputs);
            self.state().outputs_report = Some(report);
        }
    }
}

impl Device for Fake {
    fn read(&self) -> Result<Volume> {
        let mut state = self.state();
        state.threads.push(thread::current().id());
        state
            .volume
            .ok_or_else(|| Error::not_found("no output device"))
    }

    fn set_level(&self, level: f32) -> Result<()> {
        let mut state = self.state();
        state.threads.push(thread::current().id());
        let volume = state
            .volume
            .as_mut()
            .ok_or_else(|| Error::not_found("no output device"))?;
        volume.level = level;
        Ok(())
    }

    fn set_muted(&self, muted: bool) -> Result<()> {
        let mut state = self.state();
        state.threads.push(thread::current().id());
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

    fn outputs(&self) -> Result<Vec<Output>> {
        Ok(self.state().outputs.clone())
    }

    fn set_output(&self, id: &str) -> Result<()> {
        let mut state = self.state();
        if !state.outputs.iter().any(|item| item.id == id) {
            return Err(Error::not_found("no such output device"));
        }
        for item in &mut state.outputs {
            item.is_default = item.id == id;
        }
        outputs::sort_outputs(&mut state.outputs);
        Ok(())
    }

    fn watch_outputs(&self, report: OutputsReport) -> Result<Subscription> {
        let mut state = self.state();
        state.outputs_report = Some(report);
        state.outputs_watches += 1;
        let fake = self.clone();
        Ok(Subscription::new(move || {
            let report = fake.state().outputs_report.take();
            drop(report);
        }))
    }

    fn play(&self, path: &Path, volume: f32, looping: bool, finished: Finished) -> Result<Subscription> {
        self.play_with(path, Playback::plain(volume, looping), finished)
    }

    fn play_with(&self, path: &Path, playback: Playback, finished: Finished) -> Result<Subscription> {
        if path.ends_with("missing.wav") {
            return Err(Error::not_found("no such file"));
        }
        let mut state = self.state();
        if state.refuse_play {
            return Err(Error::failed("the output refused"));
        }
        state.started += 1;
        state.played.push(path.to_path_buf());
        state.playback.push(playback);
        state.finished.push(finished);
        let fake = self.clone();
        Ok(Subscription::new(move || {
            let mut state = fake.state();
            state.stopped += 1;
            state.threads.push(thread::current().id());
        }))
    }
}

fn audio(fake: &Fake) -> Audio {
    Audio::new(Arc::new(fake.clone()))
}

fn play(id: &str) -> Play {
    Play::new(id.into(), "C:/sounds/ding.wav".into()).with_volume(0.5).with_looping(true)
}

fn set(level: f32) -> SetVolume {
    SetVolume::new(level).with_from(None)
}

#[test]
fn raising_a_muted_output_unmutes_it_and_lowering_it_does_not() {
    let fake = Fake::heard(0.4, true);
    let audio = audio(&fake);
    audio.set_volume(set(0.3)).unwrap();
    assert_eq!(
        audio.volume(),
        Ok(Volume::new(0.3, true, false))
    );
    audio.set_volume(set(2.0)).unwrap();
    assert_eq!(
        audio.volume(),
        Ok(Volume::new(1.0, false, false))
    );
    audio.mute(Mute::new(true)).unwrap();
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
        without.mute(Mute::new(true)).unwrap_err().code,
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
fn outputs_watch_publishes_changes_deduplicates_and_stops_on_drop() {
    let fake = Fake::default();
    let speaker = Output::new("spk".into(), "Speakers".into(), OutputKind::Speaker, true);
    let pods = Output::new("pods".into(), "AirPods".into(), OutputKind::Bluetooth, false);
    fake.state().outputs = vec![speaker.clone()];
    let audio = audio(&fake);
    let heard = Heard::default();
    let mut flow = audio.watch_outputs(heard.out());
    assert!(begin(&mut flow).is_pending());
    assert_eq!(fake.state().outputs_watches, 1);
    assert_eq!(
        heard.take(),
        [json!([{"id": "spk", "name": "Speakers", "kind": "speaker", "isDefault": true}])]
    );
    fake.report_outputs(vec![speaker.clone()]);
    assert!(heard.take().is_empty());
    let switched = vec![
        pods.with_is_default(true),
        speaker.with_is_default(false),
    ];
    fake.report_outputs(switched);
    assert_eq!(heard.take().len(), 1);
    drop(flow);
    assert!(fake.state().outputs_report.is_none());
}

#[test]
fn switching_output_requires_by_user_and_validates_target_id() {
    let fake = Fake::default();
    fake.state().outputs = vec![
        Output::new("spk".into(), "Speakers".into(), OutputKind::Speaker, true),
        Output::new("usb".into(), "USB DAC".into(), OutputKind::Usb, false),
    ];
    let service = AudioService(Arc::new(audio(&fake)));
    let denied = wait(service.set_output(Caller::default(), SetOutput::new("usb".into())));
    assert_eq!(denied.unwrap_err().code, Code::Unsupported.as_str());
    assert!(fake.state().outputs[0].id == "spk" && fake.state().outputs[0].is_default);

    let user = Caller::default().with_by_user(true);
    let bad = wait(service.set_output(user.clone(), SetOutput::new(String::new())));
    assert_eq!(bad.unwrap_err().code, Code::Invalid.as_str());
    let nul = wait(service.set_output(user.clone(), SetOutput::new("a\0b".into())));
    assert_eq!(nul.unwrap_err().code, Code::Invalid.as_str());
    let missing = wait(service.set_output(user.clone(), SetOutput::new("gone".into())));
    assert_eq!(missing.unwrap_err().code, Code::NotFound.as_str());

    wait(service.set_output(user, SetOutput::new("usb".into()))).expect("switched");
    let now = wait(service.outputs(Caller::default(), ())).expect("listed");
    assert_eq!(now[0].id, "usb");
    assert!(now[0].is_default && !now[1].is_default);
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
    audio.stop("a", &Stop::new("two".into()));
    audio.stop("a", &Stop::new("gone".into()));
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
fn stopping_one_fade_leaves_the_other_owner_and_output_untouched() {
    let fake = Fake::heard(0.67, false);
    let audio = Arc::new(audio(&fake));
    let request = play("tea").with_volume(0.35).with_fade_in_ms(20_000);
    let limit = Some(Duration::from_secs(300));
    let expected = Playback { volume: 0.35, fade_in_ms: 20_000, looping: true, limit };
    assert_eq!(expected.initial(), 0.0);
    assert_eq!(Playback::plain(0.35, false).initial(), 0.35);
    audio.play_for("a", request.clone(), limit, Box::new(|| panic!("stopped"))).unwrap();
    let completed = Arc::clone(&audio);
    audio.play_for("b", request.clone(), limit, Box::new(move || {
        assert_eq!(completed.playing("b"), 0);
    })).unwrap();
    assert_eq!(fake.state().playback, [expected, expected]);
    audio.stop("a", &Stop::new("tea".into()));
    assert_eq!((audio.playing("a"), audio.playing("b")), (0, 1));
    assert_eq!(fake.state().stopped, 1);
    audio.play("a", request.with_volume(0.0).with_fade_in_ms(0)).unwrap();
    let stale = fake.state().finished.remove(0);
    stale();
    let done = fake.state().finished.remove(0);
    done();
    assert_eq!((audio.playing("a"), audio.playing("b")), (1, 0));
    assert_eq!(fake.state().stopped, 2);
    assert_eq!(fake.state().playback[2], Playback::plain(0.0, true));
    assert_eq!(audio.volume().unwrap(), Volume::new(0.67, false, false));
    audio.release("a");
    assert_eq!(fake.state().stopped, 3);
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
    let missing = play("one").with_path("C:/sounds/missing.wav".into());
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
    let request = play("ding").with_path(chime::own(chime::COMPLETE));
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
    let request = play("ack").with_path(chime::own(chime::ACK));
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
        let request = play("bad").with_path(bad.into());
        assert_eq!(
            audio.play("plugin-a", request).unwrap_err().code,
            Code::NotFound,
            "{bad}"
        );
    }
    assert_eq!(looked_up.load(Ordering::SeqCst), 0);
    let unknown = play("unknown").with_path(chime::own("does-not-exist"));
    assert_eq!(
        audio.play("plugin-a", unknown).unwrap_err().code,
        Code::NotFound
    );
    assert_eq!(looked_up.load(Ordering::SeqCst), 1);
    assert!(fake.state().played.is_empty());
    assert_eq!(audio.playing("plugin-a"), 0);
}

#[test]
fn volume_and_stop_calls_run_off_the_calling_thread() {
    let fake = Fake::heard(0.4, false);
    let service = AudioService(Arc::new(audio(&fake)));
    let here = thread::current().id();
    wait(service.play(Caller::default(), play("one"))).unwrap();
    fake.state().threads.clear();
    wait(service.volume(Caller::default(), ())).unwrap();
    wait(service.set_volume(Caller::default(), set(0.6))).unwrap();
    wait(service.mute(Caller::default(), Mute::new(true))).unwrap();
    wait(service.stop(Caller::default(), Stop::new("one".into()))).unwrap();
    let threads = fake.state().threads.clone();
    assert!(threads.len() >= 4, "{threads:?}");
    assert!(threads.iter().all(|id| *id != here), "{threads:?}");
}

#[test]
fn play_resolves_plugin_relative_paths_and_traces_outside_files() {
    use app_system_base::{
        path::to_slash,
        place::{DataDir, Places},
        test_dir::TestDir,
        trace::{Trace, Tracer, What},
    };

    let dir = TestDir::new("audio-places");
    let data = dir.join("data");
    let own_dir = data.join("@a/b").join("sounds");
    std::fs::create_dir_all(&own_dir).unwrap();
    let own_file = own_dir.join("ring.wav");
    std::fs::write(&own_file, b"wav").unwrap();
    let outside = dir.join("outside.wav");
    std::fs::write(&outside, b"wav").unwrap();

    let traces = Arc::new(Mutex::new(Vec::<Trace>::new()));
    let heard = Arc::clone(&traces);
    let tracer: Tracer = Arc::new(move |trace| heard.lock().unwrap().push(trace));
    let root = data.clone();
    let data_dir: DataDir = Arc::new(move |plugin: &str| root.join(plugin));
    let places = Places::new(data_dir, tracer);

    let fake = Fake::heard(0.5, false);
    let audio = Audio::new(Arc::new(fake.clone())).with_places(places);

    audio
        .play("@a/b", Play::new("in".into(), "sounds/ring.wav".into()))
        .unwrap();
    assert_eq!(fake.state().played.len(), 1);
    assert!(fake.state().played[0].ends_with(Path::new("sounds").join("ring.wav")));
    assert!(traces.lock().unwrap().is_empty());

    audio
        .play("@a/b", Play::new("out".into(), to_slash(&outside)))
        .unwrap();
    assert_eq!(fake.state().played.len(), 2);
    let seen = traces.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!((seen[0].plugin.as_str(), seen[0].what), ("@a/b", What::OutsideFile));
    drop(seen);

    assert_eq!(
        audio
            .play("@a/b", Play::new("dir".into(), "sounds".into()))
            .unwrap_err()
            .code,
        Code::NotFound
    );
    assert_eq!(
        audio
            .play("@a/b", Play::new("gone".into(), "sounds/none.wav".into()))
            .unwrap_err()
            .code,
        Code::NotFound
    );
    assert_eq!(fake.state().played.len(), 2);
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
    let listed = System.outputs().expect("outputs");
    for item in &listed {
        assert!(!item.id.is_empty() && !item.name.is_empty());
    }
    let outputs_watch = System.watch_outputs(Box::new(|_| {})).expect("watch outputs");
    drop(outputs_watch);
    assert_eq!(
        System.set_output("__fuyu_no_such_output__").unwrap_err().code,
        Code::NotFound
    );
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
