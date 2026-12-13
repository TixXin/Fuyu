use std::path::PathBuf;

use super::engine::tidy;
use super::session::{long_enough, published, sample_limit, Purpose, VoiceInputState, MAX_SECONDS};

#[test]
fn recordings_are_capped_and_very_short_ones_are_skipped() {
    assert_eq!(sample_limit(48_000), 48_000 * MAX_SECONDS as usize);
    assert!(!long_enough(4_800, 48_000));
    assert!(long_enough(14_400, 48_000));
    assert!(!long_enough(100, 0));
}

#[test]
fn recognized_text_is_trimmed() {
    assert_eq!(tidy("  hello   world \n"), "hello world");
    assert_eq!(tidy("今天下午三点开会。"), "今天下午三点开会。");
}

#[test]
fn states_are_tagged_by_phase() {
    let recording = serde_json::to_value(VoiceInputState::Recording { started_at_ms: 5, limit_seconds: 120 }).unwrap();
    assert_eq!(recording, serde_json::json!({ "phase": "recording", "startedAtMs": 5, "limitSeconds": 120 }));
    let result = serde_json::to_value(VoiceInputState::Result { text: "hi".to_string() }).unwrap();
    assert_eq!(result, serde_json::json!({ "phase": "result", "text": "hi" }));
}

#[test]
fn a_recording_started_for_quick_ask_says_so_until_it_ends() {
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

#[test]
fn shortcuts_is_the_background_listed_for_voice_input() {
    let catalog = crate::plugin_kernel::builtins::catalog();
    let voice = catalog.iter().find(|plugin| plugin.id == super::PLUGIN_ID).expect("voice-input is a built-in plugin");
    let names = [super::background::SHORTCUTS.to_owned()];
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
    use std::sync::{Arc, Mutex};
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
