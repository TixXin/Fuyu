use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::{mpsc, Arc, Mutex, PoisonError},
    time::Duration,
};

use fuyu_base::user_error::UserError;
use fuyu_platform::elapsed::{Clock, Moment, SystemClock};
use sha2::Digest;

use crate::events::{EventSink, Target};

use super::model;
use super::packs::{file_name, Pack, PackFile, MODEL, MODEL_FILE, RUNTIME, TOKENS_FILE};
use super::session::{self, Purpose, TogglePlan};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-voice-input-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let encoder = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
    let mut builder = tar::Builder::new(encoder);
    for (path, body) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(body.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, path, *body).unwrap();
    }
    let mut encoder = builder.into_inner().unwrap();
    encoder.flush().unwrap();
    encoder.finish().unwrap()
}

static NESTED: Pack = Pack {
    dir: "runtime",
    url: "",
    sha256: "",
    bytes: 1,
    files: &[
        PackFile { entry: "lib/core.dll", sha256: Some("2b39f7bbe8fa50b6a5ffc63ea0bba18a7e3cc9b7c3f2d6e9d81d3dbdce3c5f1d") },
        PackFile { entry: "lib/helper.dll", sha256: None },
    ],
};

#[test]
fn unpacking_keeps_only_the_model_and_tokens_from_the_top_folder() {
    let dir = scratch("unpack");
    let target = dir.join("sense-voice-int8");
    let bytes = archive(&[
        ("pack/model.int8.onnx", b"model"),
        ("pack/tokens.txt", b"tokens"),
        ("pack/test_wavs/tokens.txt", b"wrong"),
        ("pack/README.md", b"readme"),
    ]);
    model::unpack(&MODEL, bytes.as_slice(), &target).unwrap();
    assert_eq!(fs::read(target.join(MODEL_FILE)).unwrap(), b"model");
    assert_eq!(fs::read(target.join(TOKENS_FILE)).unwrap(), b"tokens");
    assert_eq!(fs::read_dir(&target).unwrap().count(), 2);
    assert!(model::has_files(&MODEL, &target));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn runtime_libraries_are_taken_from_the_lib_folder_and_flattened() {
    let dir = scratch("runtime");
    let target = dir.join("runtime");
    let bytes = archive(&[("pack/lib/core.dll", b"core"), ("pack/lib/helper.dll", b"helper"), ("pack/lib/core.lib", b"import"), ("pack/core.dll", b"wrong")]);
    model::unpack(&NESTED, bytes.as_slice(), &target).unwrap();
    assert_eq!(fs::read(target.join("core.dll")).unwrap(), b"core");
    assert_eq!(fs::read(target.join("helper.dll")).unwrap(), b"helper");
    assert_eq!(fs::read_dir(&target).unwrap().count(), 2);
    assert!(model::verify(&NESTED, &target).is_err());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn verifying_checks_every_library_against_its_digest() {
    let dir = scratch("verify");
    fs::write(dir.join("core.dll"), b"core").unwrap();
    let digest = model::file_sha256(&dir.join("core.dll")).unwrap();
    assert_eq!(digest, model::sha256_hex(&sha2::Sha256::digest(b"core")));
    let wanted = Box::leak(Box::new([PackFile { entry: "lib/core.dll", sha256: Some(Box::leak(digest.into_boxed_str())) }]));
    let pack = Pack { dir: "runtime", url: "", sha256: "", bytes: 1, files: wanted };
    assert!(model::verify(&pack, &dir).is_ok());
    fs::write(dir.join("core.dll"), b"changed").unwrap();
    assert!(model::verify(&pack, &dir).is_err());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn an_archive_without_the_model_is_rejected_and_leaves_nothing_behind() {
    let dir = scratch("missing");
    let target = dir.join("sense-voice-int8");
    let bytes = archive(&[("pack/tokens.txt", b"tokens")]);
    assert!(model::unpack(&MODEL, bytes.as_slice(), &target).is_err());
    assert!(!target.exists());
    assert!(!target.with_extension("partial").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_missing_install_asks_for_both_packs() {
    let dir = scratch("remove");
    let root = dir.join("absent");
    assert!(model::remove(&root).is_ok());
    let status = model::status(&root, false);
    assert!(!status.installed);
    assert_eq!(status.size_bytes, 0);
    assert_eq!(status.supported, RUNTIME.is_some());
    assert_eq!(status.download_bytes, model::packs().iter().map(|pack| pack.bytes).sum::<u64>());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn pack_files_are_named_by_their_last_part() {
    assert_eq!(file_name("lib/onnxruntime.dll"), "onnxruntime.dll");
    assert_eq!(file_name(MODEL_FILE), MODEL_FILE);
    for pack in model::packs() {
        assert_eq!(pack.sha256.len(), 64);
        assert!(pack.files.iter().all(|file| file.sha256.is_none_or(|digest| digest.len() == 64)));
        assert!(pack.url.starts_with("https://github.com/k2-fsa/sherpa-onnx/releases/download/"));
    }
    for runtime in RUNTIME.iter() {
        assert!(runtime.files.iter().all(|file| file.sha256.is_some()));
    }
}

#[test]
fn digests_are_lowercase_hex() {
    assert_eq!(model::sha256_hex(&[0x00, 0xab, 0x7f]), "00ab7f");
}

#[test]
fn recordings_are_capped_and_very_short_ones_are_skipped() {
    use super::session::{long_enough, sample_limit, MAX_SECONDS};
    assert_eq!(sample_limit(48_000), 48_000 * MAX_SECONDS as usize);
    assert!(!long_enough(4_800, 48_000));
    assert!(long_enough(14_400, 48_000));
    assert!(!long_enough(100, 0));
}

#[test]
fn recognized_text_is_trimmed() {
    use super::engine::tidy;
    assert_eq!(tidy("  hello   world \n"), "hello world");
    assert_eq!(tidy("今天下午三点开会。"), "今天下午三点开会。");
}

#[test]
fn states_are_tagged_by_phase() {
    use super::session::VoiceInputState;
    let recording = serde_json::to_value(VoiceInputState::Recording { started_at_ms: 5, limit_seconds: 120 }).unwrap();
    assert_eq!(recording, serde_json::json!({ "phase": "recording", "startedAtMs": 5, "limitSeconds": 120 }));
    let result = serde_json::to_value(VoiceInputState::Result { text: "hi".to_string() }).unwrap();
    assert_eq!(result, serde_json::json!({ "phase": "result", "text": "hi" }));
}

#[test]
fn a_recording_started_for_quick_ask_says_so_until_it_ends() {
    use super::session::{published, VoiceInputState};
    let plain = serde_json::to_value(published(VoiceInputState::Result { text: "hi".to_string() }, None)).unwrap();
    assert_eq!(plain, serde_json::json!({ "phase": "result", "text": "hi" }));
    let asked = serde_json::to_value(published(VoiceInputState::Result { text: "hi".to_string() }, Some(Purpose::Ask))).unwrap();
    assert_eq!(asked, serde_json::json!({ "phase": "result", "text": "hi", "purpose": "ask" }));
    let transcribing = serde_json::to_value(published(VoiceInputState::Transcribing, Some(Purpose::Ask))).unwrap();
    assert_eq!(transcribing, serde_json::json!({ "phase": "transcribing", "purpose": "ask" }));
    let idle = serde_json::to_value(published(VoiceInputState::Idle, Some(Purpose::Ask))).unwrap();
    assert_eq!(idle, serde_json::json!({ "phase": "idle" }));
    assert_eq!(serde_json::from_value::<Purpose>(serde_json::json!("ask")).unwrap(), Purpose::Ask);
    assert!(serde_json::from_value::<Purpose>(serde_json::json!("paste")).is_err());
}

static RECORDER: Mutex<()> = Mutex::new(());

static DOWNLOAD_SWITCH: Mutex<()> = Mutex::new(());

#[derive(Default)]
struct Phases(Mutex<Vec<String>>);

impl EventSink for Phases {
    fn send(&self, _target: Target, _name: &str, payload: serde_json::Value) {
        self.0.lock().unwrap().push(payload["phase"].as_str().unwrap_or_default().to_owned());
    }
}

impl Phases {
    fn wait_for(&self, last: &str) -> Vec<String> {
        for _ in 0..100 {
            if self.0.lock().unwrap().last().is_some_and(|phase| phase == last) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        self.seen()
    }

    fn seen(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

fn record(events: Arc<dyn EventSink>, purpose: Option<Purpose>, open: impl FnOnce(u64, Arc<dyn EventSink>) -> Result<(), UserError>) {
    let TogglePlan::Start(id) = session::begin_toggle(purpose) else { panic!("a recording is already in progress") };
    let _ = session::start(id, events, |events| open(id, events));
}

fn listen(id: u64, events: Arc<dyn EventSink>) -> Result<(), UserError> {
    session::begin(id, PathBuf::from("absent"), events, Arc::new(SystemClock), |chunks| Ok((Box::new(chunks), 48_000)))
}

#[test]
fn a_microphone_that_goes_away_ends_the_recording_and_keeps_what_was_said() {
    let _one_at_a_time = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);
    for (samples, expected) in [(100, &["recording", "failed"][..]), (24_000, &["recording", "transcribing", "failed"][..])] {
        let phases = Arc::new(Phases::default());
        let (unplug, unplugged) = mpsc::channel::<()>();
        record(phases.clone(), None, |id, events| {
            session::begin(id, PathBuf::from("absent"), events, Arc::new(SystemClock), |mut chunks| {
                std::thread::spawn(move || {
                    chunks(&vec![0.0; samples]);
                    let _ = unplugged.recv();
                });
                Ok((Box::new(()), 48_000))
            })
        });
        assert!(session::is_recording());
        std::thread::sleep(Duration::from_millis(50));
        drop(unplug);
        assert_eq!(phases.wait_for("failed"), expected);
        assert!(!session::is_recording());
    }
}

#[test]
fn cancelling_while_the_microphone_opens_leaves_nothing_recording() {
    let _one_at_a_time = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);
    let phases = Arc::new(Phases::default());
    let microphone = Arc::new(());
    let held = Arc::clone(&microphone);
    record(phases.clone(), None, |id, events| {
        session::cancel(None, None);
        session::begin(id, PathBuf::from("absent"), events, Arc::new(SystemClock), |_chunks| Ok((Box::new(held), 48_000)))
    });
    assert!(!session::is_recording());
    assert_eq!(Arc::strong_count(&microphone), 1);
    assert!(phases.seen().is_empty());
}

#[test]
fn cancelling_before_the_microphone_starts_opening_never_opens_it() {
    let _one_at_a_time = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);
    let TogglePlan::Start(id) = session::begin_toggle(Some(Purpose::Ask)) else { panic!("a recording is already in progress") };
    session::cancel(Some(Purpose::Ask), None);
    let mut opened = false;
    session::start(id, Arc::new(Phases::default()), |_| {
        opened = true;
        Ok(())
    })
    .unwrap();
    assert!(!opened);
}

#[test]
fn closing_quick_ask_only_cancels_its_own_recording() {
    let _one_at_a_time = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);
    let phases = Arc::new(Phases::default());
    record(phases.clone(), None, listen);
    session::cancel(Some(Purpose::Ask), None);
    let kept = session::is_recording();
    session::cancel(None, None);
    assert!(kept);
    assert_eq!(phases.wait_for("idle"), ["recording", "idle"]);

    record(phases.clone(), Some(Purpose::Ask), listen);
    session::cancel(Some(Purpose::Ask), None);
    let stopped = !session::is_recording();
    session::cancel(None, None);
    assert!(stopped);
}

#[test]
fn a_late_cancel_only_reaches_the_recording_it_names() {
    let _one_at_a_time = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);
    let ask = Some(Purpose::Ask);
    let TogglePlan::Start(old) = session::begin_toggle(ask) else { panic!("a recording is already in progress") };
    session::cancel(ask, None);
    record(Arc::new(Phases::default()), ask, listen);
    session::cancel(ask, Some(old));
    let kept = session::is_recording();
    let current = session::toggle(Ok(PathBuf::from("absent")), Arc::new(Phases::default()), ask).unwrap();
    session::cancel(None, None);
    assert!(kept);
    assert!(current.is_some_and(|current| current > old));
}

#[test]
fn cancelling_while_speech_is_recognized_drops_the_result() {
    let _one_at_a_time = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);

    struct CancelOnTranscribing(Arc<Phases>);

    impl EventSink for CancelOnTranscribing {
        fn send(&self, target: Target, name: &str, payload: serde_json::Value) {
            let transcribing = payload["phase"] == "transcribing";
            self.0.send(target, name, payload);
            if transcribing {
                session::cancel(None, None);
            }
        }
    }

    let phases = Arc::new(Phases::default());
    record(Arc::new(CancelOnTranscribing(phases.clone())), None, |id, events| {
        session::begin(id, PathBuf::from("absent"), events, Arc::new(SystemClock), |mut chunks| {
            chunks(&vec![0.0; 24_000]);
            Ok((Box::new(chunks), 48_000))
        })
    });
    let _ = session::toggle(Ok(PathBuf::from("absent")), phases.clone(), None);
    record(Arc::new(Phases::default()), None, listen);
    std::thread::sleep(Duration::from_millis(200));
    let newer_kept = session::is_recording();
    session::cancel(None, None);
    assert_eq!(phases.seen(), ["recording", "transcribing", "idle"]);
    assert!(newer_kept);
}

struct HandClock {
    now: Mutex<Moment>,
    pausing: mpsc::Sender<()>,
    turns: Mutex<mpsc::Receiver<Moment>>,
}

impl Clock for HandClock {
    fn now(&self) -> Moment {
        *self.now.lock().unwrap()
    }

    fn pause(&self, _length: Duration) {
        let _ = self.pausing.send(());
        if let Ok(next) = self.turns.lock().unwrap().recv() {
            *self.now.lock().unwrap() = next;
        }
    }
}

#[test]
fn a_recording_ends_after_sleep_or_two_minutes_even_without_any_sound() {
    let _one_at_a_time = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);
    let seconds = Duration::from_secs;
    for (real, awake) in [(session::MAX_SECONDS, session::MAX_SECONDS), (5, 1)] {
        let (pausing, paused) = mpsc::channel();
        let (turn, turns) = mpsc::channel();
        let clock = Arc::new(HandClock { now: Mutex::default(), pausing, turns: Mutex::new(turns) });
        let phases = Arc::new(Phases::default());
        record(phases.clone(), None, |id, events| {
            session::begin(id, PathBuf::from("absent"), events, clock, |chunks| Ok((Box::new(chunks), 48_000)))
        });
        let watched = paused.recv().is_ok();
        let _ = turn.send(Moment { real: seconds(session::MAX_SECONDS - 1), awake: seconds(session::MAX_SECONDS - 1) });
        let went_on = paused.recv().is_ok() && session::is_recording();
        let _ = turn.send(Moment { real: seconds(real), awake: seconds(awake) });
        let ended = paused.recv().is_err();
        let seen = phases.seen();
        session::cancel(None, None);
        assert!(watched, "nobody watched the time");
        assert!(went_on, "ended before its time");
        assert!(ended, "still recording after {real} s, {awake} s of them awake");
        assert_eq!(seen, ["recording", "result"], "after {real} s, {awake} s of them awake");
    }
}

#[test]
fn stopping_shows_at_once_while_the_microphone_is_slow_to_close() {
    let _one_at_a_time = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);

    struct SlowToClose(mpsc::Receiver<()>);

    impl Drop for SlowToClose {
        fn drop(&mut self) {
            let _ = self.0.recv_timeout(Duration::from_secs(5));
        }
    }

    for (cancels, expected) in [(true, "idle"), (false, "transcribing")] {
        let (close, closes) = mpsc::channel();
        let phases = Arc::new(Phases::default());
        record(phases.clone(), None, |id, events| {
            session::begin(id, PathBuf::from("absent"), events, Arc::new(SystemClock), |mut chunks| {
                chunks(&vec![0.0; 24_000]);
                std::mem::forget(chunks);
                Ok((Box::new(SlowToClose(closes)), 48_000))
            })
        });
        let used = phases.clone();
        let ending = std::thread::spawn(move || {
            if cancels {
                session::cancel(None, None);
            } else {
                let _ = session::toggle(Ok(PathBuf::from("absent")), used, None);
            }
        });
        let seen = phases.wait_for(expected);
        let _ = close.send(());
        ending.join().unwrap();
        session::cancel(None, None);
        assert_eq!(seen, ["recording", expected]);
    }
}

#[test]
fn stopping_right_when_recording_is_announced_is_not_swallowed() {
    let _one_at_a_time = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);

    struct ToggleOnRecording(Arc<Phases>);

    impl EventSink for ToggleOnRecording {
        fn send(&self, target: Target, name: &str, payload: serde_json::Value) {
            let recording = payload["phase"] == "recording";
            self.0.send(target, name, payload);
            if recording {
                let _ = session::toggle(Ok(PathBuf::from("absent")), self.0.clone(), None);
            }
        }
    }

    let phases = Arc::new(Phases::default());
    record(Arc::new(ToggleOnRecording(phases.clone())), None, listen);
    let stopped = !session::is_recording();
    session::cancel(None, None);
    assert!(stopped);
    assert_eq!(phases.seen(), ["recording", "result"]);
}

#[test]
fn a_cancel_that_overtakes_the_recording_notice_is_still_announced_last() {
    let _one_at_a_time = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);

    struct CancelBeforeRecording(Arc<Phases>);

    impl EventSink for CancelBeforeRecording {
        fn send(&self, target: Target, name: &str, payload: serde_json::Value) {
            if payload["phase"] == "recording" {
                std::thread::spawn(|| session::cancel(None, None)).join().unwrap();
            }
            self.0.send(target, name, payload);
        }
    }

    let phases = Arc::new(Phases::default());
    record(Arc::new(CancelBeforeRecording(phases.clone())), None, listen);
    assert!(!session::is_recording());
    assert_eq!(phases.wait_for("idle"), ["recording", "idle"]);
}

#[test]
fn an_abandoned_open_finishing_late_leaves_a_newer_recording_running() {
    let _one_at_a_time = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);
    for fails in [false, true] {
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let stale_phases = Arc::new(Phases::default());
        let stale_seen = Arc::clone(&stale_phases);
        let stale = std::thread::spawn(move || {
            record(stale_seen, None, |id, events| {
                let _ = entered_tx.send(());
                let _ = release_rx.recv();
                if fails {
                    Err(UserError::new("voiceInput.micFailed", "Could not use the microphone."))
                } else {
                    listen(id, events)
                }
            });
        });
        entered_rx.recv().unwrap();
        session::cancel(None, None);

        record(Arc::new(Phases::default()), None, listen);
        let started_fresh = session::is_recording();
        let _ = release_tx.send(());
        stale.join().unwrap();
        let still_recording = session::is_recording();
        session::cancel(None, None);
        assert!(started_fresh, "the newer recording could not start after cancelling the opening one (fails={fails})");
        assert!(still_recording, "the late finish of the cancelled open stopped the newer recording (fails={fails})");
        assert!(stale_phases.seen().is_empty());
    }
}

#[test]
fn cancelling_a_download_does_not_wait_for_a_silent_server() {
    use super::download::{cancel, fetch, reset_cancel, Failure, Progress};
    use crate::system::download_mirrors::{Lane, Source};
    struct ResetCancel;
    impl Drop for ResetCancel {
        fn drop(&mut self) {
            reset_cancel();
        }
    }
    let _one_at_a_time = DOWNLOAD_SWITCH.lock().unwrap_or_else(PoisonError::into_inner);
    let _reset = ResetCancel;
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/pack", silent.local_addr().unwrap());
    let dir = scratch("cancel");
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().unwrap();
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(200));
        cancel();
    });
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let result = runtime.block_on(fetch(&Phases::default(), &client, &Source { name: "test", url }, &Lane::solo(), &dir.join("part"), &NESTED, &Progress { done: 0, total: 1 }));
    assert!(matches!(result, Err(Failure::Cancelled)), "{result:?}");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_small_error_page_is_turned_away_before_it_reaches_the_file() {
    use super::download::{fetch, Failure, Progress};
    use crate::system::download_mirrors::{Lane, Source};
    let _one_at_a_time = DOWNLOAD_SWITCH.lock().unwrap_or_else(PoisonError::into_inner);
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/pack", server.server_addr());
    let page = std::thread::spawn(move || {
        if let Ok(Some(request)) = server.recv_timeout(Duration::from_secs(5)) {
            let _ = request.respond(tiny_http::Response::from_string("<html>not found</html>"));
        }
    });
    let dir = scratch("error-page");
    let part = dir.join("part");
    fs::write(&part, b"from another source").unwrap();
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let result = runtime.block_on(fetch(&Phases::default(), &client, &Source { name: "test", url }, &Lane::solo(), &part, &NESTED, &Progress { done: 0, total: 1 }));
    page.join().unwrap();
    assert!(matches!(&result, Err(Failure::Other(message)) if message.contains("Checksum")), "{result:?}");
    assert_eq!(fs::read(&part).unwrap(), b"from another source");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn the_model_download_carries_on_from_the_part_another_source_left() {
    use super::download::{fetch, Progress};
    use crate::system::download_mirrors::{Lane, Source};
    let _one_at_a_time = DOWNLOAD_SWITCH.lock().unwrap_or_else(PoisonError::into_inner);
    let payload: Vec<u8> = (0..400_000u32).map(|at| (at * 7 % 251) as u8).collect();
    let sha256: &'static str = Box::leak(super::model::sha256_hex(&sha2::Sha256::digest(&payload)).into_boxed_str());
    let pack = super::packs::Pack { sha256, bytes: payload.len() as u64, ..NESTED };
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    for (ranges, spoiled) in [(true, false), (false, false), (true, true), (false, true)] {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/pack", server.server_addr());
        let body = payload.clone();
        let serving = std::thread::spawn(move || {
            let mut asked = Vec::new();
            while let Ok(Some(request)) = server.recv_timeout(Duration::from_millis(1500)) {
                let from = request.headers().iter().find(|header| header.field.equiv("Range")).map(|header| header.value.as_str()["bytes=".len()..].trim_end_matches('-').parse::<usize>().unwrap());
                asked.push(from);
                let _ = match from.filter(|_| ranges) {
                    Some(from) => {
                        let header = tiny_http::Header::from_bytes("Content-Range", format!("bytes {from}-{}/{}", body.len() - 1, body.len())).unwrap();
                        request.respond(tiny_http::Response::from_data(&body[from..]).with_status_code(206).with_header(header))
                    }
                    None => request.respond(tiny_http::Response::from_data(body.clone())),
                };
            }
            asked
        });
        let dir = scratch("carried-on");
        let part = dir.join("part");
        let mut start = payload[..250_000].to_vec();
        if spoiled {
            start[10] ^= 0xff;
        }
        fs::write(&part, start).unwrap();
        let result = runtime.block_on(fetch(&Phases::default(), &client, &Source { name: "test", url }, &Lane::solo(), &part, &pack, &Progress { done: 0, total: 1 }));
        assert!(result.is_ok(), "ranges={ranges} spoiled={spoiled}: {result:?}");
        assert_eq!(fs::read(&part).unwrap(), payload, "ranges={ranges} spoiled={spoiled}");
        assert_eq!(serving.join().unwrap(), if spoiled { vec![Some(250_000), None] } else { vec![Some(250_000)] });
        let _ = fs::remove_dir_all(dir);
    }
}

#[test]
fn shortcuts_is_the_background_listed_for_voice_input() {
    let catalog = crate::builtins::catalog();
    let voice = catalog.iter().find(|plugin| plugin.id == super::PLUGIN_ID).expect("voice-input is a built-in plugin");
    let names = [super::SHORTCUTS.to_owned()];
    assert_eq!(voice.background.as_deref(), Some(&names[..]));
}

#[test]
fn the_shortcut_comes_from_the_saved_settings_and_an_emptied_one_stays_off() {
    let wanted = super::wanted_shortcut;
    assert_eq!(wanted(None).as_deref(), Some("Ctrl+Shift+Space"));
    assert_eq!(wanted(Some("not json")).as_deref(), Some("Ctrl+Shift+Space"));
    assert_eq!(wanted(Some(r#"{"enabled":true}"#)).as_deref(), Some("Ctrl+Shift+Space"));
    assert_eq!(wanted(Some(r#"{"shortcut":" Alt+V "}"#)).as_deref(), Some("Alt+V"));
    assert_eq!(wanted(Some(r#"{"shortcut":""}"#)), None);
}

#[test]
#[ignore = "records the real microphone for FUYU_VOICE_SECONDS (default 6) and recognizes it with the packs installed under FUYU_VOICE_ROOT"]
fn records_the_microphone_and_recognizes_it() {
    let root = PathBuf::from(std::env::var("FUYU_VOICE_ROOT").unwrap());
    let seconds = std::env::var("FUYU_VOICE_SECONDS").ok().and_then(|value| value.parse().ok()).unwrap_or(6);
    let samples = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&samples);
    let (capture, rate) = super::capture::start(move |chunk: &[f32]| sink.lock().unwrap().extend_from_slice(chunk)).unwrap();
    println!("recording at {rate} Hz");
    std::thread::sleep(std::time::Duration::from_secs(seconds));
    drop(capture);
    let samples = samples.lock().unwrap().clone();
    let peak = samples.iter().fold(0.0f32, |peak, sample| peak.max(sample.abs()));
    println!("{} samples, peak {peak:.3}", samples.len());
    let started = std::time::Instant::now();
    let text = super::engine::transcribe(&root, &samples, rate).unwrap();
    println!("recognized in {:?}: {text}", started.elapsed());
    assert!(samples.len() as u64 >= u64::from(rate) * seconds / 2);
}

