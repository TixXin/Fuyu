use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

use super::*;

fn temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("fuyu-startup-trace-{label}-{}-{n}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    dir
}

#[test]
fn trace_is_disabled_by_default_and_enables_via_env_or_marker_file() {
    let dir = temp_dir("gate");
    assert!(!is_trace_enabled_for(None, Some(&dir)));
    assert!(!is_trace_enabled_for(Some("0"), Some(&dir)));
    assert!(!is_trace_enabled_for(Some("false"), Some(&dir)));
    assert!(is_trace_enabled_for(Some("1"), Some(&dir)));
    assert!(is_trace_enabled_for(Some("true"), Some(&dir)));

    fs::write(dir.join(ENABLED_MARKER_FILE), b"1\n").unwrap();
    assert!(is_trace_enabled_for(None, Some(&dir)));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn recorder_ranks_top_slowest_merges_frontend_timestamps_and_persists_json() {
    let dir = temp_dir("report");
    let path = dir.join(TRACE_FILE_NAME);
    let boot = Instant::now();
    let mut recorder = StartupRecorder::new(boot, 1_700_000_000_000, true);
    recorder.set_output_path(path.clone());
    recorder.record_milestone("rust.run_start", 0.0, None);
    recorder.record_span("rust.setup", "tray.build", 4.0, 12.5, None);
    recorder.record_span("rust.setup", "island.main_window", 16.5, 85.25, None);
    recorder.record_span("rust.deferred", "plugin_kernel.init", 120.0, 44.0, None);
    recorder.record_frontend(FrontendStartupTracePayload {
        window: "main".to_owned(),
        spans: vec![FrontendStartupSpanInput {
            name: "load_window".to_owned(),
            start_epoch_ms: 1_700_000_000_110.0,
            duration_ms: 63.4,
            detail: None,
        }],
        milestones: vec![FrontendStartupMilestoneInput {
            name: "first_frame".to_owned(),
            epoch_ms: 1_700_000_000_210.0,
            detail: None,
        }],
    });

    assert!(recorder.flush().unwrap());
    let raw = fs::read_to_string(&path).unwrap();
    let parsed: StartupTraceReport = serde_json::from_str(&raw).unwrap();
    assert_eq!(parsed.schema_version, SCHEMA_VERSION);
    assert!(parsed.deferred_mode);
    assert_eq!(parsed.spans.len(), 4);
    assert_eq!(parsed.milestones.len(), 2);
    assert_eq!(parsed.top_slowest[0].name, "island.main_window");
    assert_eq!(parsed.top_slowest[1].name, "frontend.main.load_window");
    assert_eq!(parsed.top_slowest[2].name, "plugin_kernel.init");
    assert_eq!(parsed.milestones[1].name, "frontend.main.first_frame");
    assert_eq!(parsed.milestones[1].at_ms, 210.0);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn deferred_gate_releases_immediately_on_first_frame_and_falls_back_on_timeout() {
    let gate = Arc::new(DeferredGate::new());
    let signaler = Arc::clone(&gate);
    let handle = thread::spawn(move || {
        thread::sleep(Duration::from_millis(20));
        assert!(signaler.release());
        assert!(!signaler.release());
    });
    let begin = Instant::now();
    assert!(gate.wait_until_released(Duration::from_secs(2)));
    assert!(begin.elapsed() < Duration::from_millis(500));
    handle.join().unwrap();

    let unnotified = DeferredGate::new();
    let begin = Instant::now();
    assert!(!unnotified.wait_until_released(Duration::from_millis(30)));
    assert!(begin.elapsed() >= Duration::from_millis(20));
}

#[test]
fn deferred_policy_defaults_on_and_starts_plugin_host_immediately_for_deep_links() {
    assert!(should_defer_startup_from(None));
    assert!(should_defer_startup_from(Some("1")));
    assert!(!should_defer_startup_from(Some("0")));
    assert!(!should_defer_startup_from(Some("false")));

    assert!(!should_start_plugin_host_immediately(false, true));
    assert!(should_start_plugin_host_immediately(true, true));
    assert!(should_start_plugin_host_immediately(false, false));
}
