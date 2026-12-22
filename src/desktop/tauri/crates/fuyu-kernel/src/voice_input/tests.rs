use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::{mpsc, Arc, Mutex, PoisonError},
    time::Duration,
};

use sha2::Digest;

use crate::events::{EventSink, Target};

use super::model;
use super::packs::{file_name, Pack, PackFile, MODEL, MODEL_FILE, RUNTIME, TOKENS_FILE};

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
    use super::session::{published, Purpose, VoiceInputState};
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
        self.0.lock().unwrap().clone()
    }
}

#[test]
fn a_microphone_that_goes_away_ends_the_recording_and_keeps_what_was_said() {
    use super::session::{begin, is_recording};
    let _one_at_a_time = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);
    for (samples, expected) in [(100, &["recording", "failed"][..]), (24_000, &["recording", "transcribing", "failed"][..])] {
        let phases = Arc::new(Phases::default());
        let (unplug, unplugged) = mpsc::channel::<()>();
        begin(PathBuf::from("absent"), phases.clone(), |mut chunks| {
            std::thread::spawn(move || {
                chunks(&vec![0.0; samples]);
                let _ = unplugged.recv();
            });
            Ok((Box::new(()), 48_000))
        })
        .unwrap();
        assert!(is_recording());
        std::thread::sleep(Duration::from_millis(50));
        drop(unplug);
        assert_eq!(phases.wait_for("failed"), expected);
        assert!(!is_recording());
    }
}

#[test]
fn cancelling_while_the_microphone_opens_leaves_nothing_recording() {
    use super::session::{begin, is_recording, start_with, stop};
    let _one_at_a_time = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);
    let phases = Arc::new(Phases::default());
    start_with(phases.clone(), None, |events| {
        stop(false).unwrap();
        begin(PathBuf::from("absent"), events, |chunks| Ok((Box::new(chunks), 48_000)))
    })
    .unwrap();
    assert!(!is_recording());
    assert_eq!(phases.wait_for("idle"), ["recording", "idle"]);
}

#[test]
fn cancelling_a_download_does_not_wait_for_a_silent_server() {
    use super::download::{cancel, fetch, Failure, Progress};
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/pack", silent.local_addr().unwrap());
    let dir = scratch("cancel");
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().unwrap();
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(200));
        cancel();
    });
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let result = runtime.block_on(fetch(&Phases::default(), &client, &url, &dir.join("part"), &NESTED, "test", &Progress { done: 0, total: 1 }));
    assert!(matches!(result, Err(Failure::Cancelled)), "{result:?}");
    let _ = fs::remove_dir_all(dir);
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

