use std::{
    sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}},
    time::{Duration, Instant},
};

use nsh_core::{ApproxTextEngine, MountBatch};
use nsh_engine::{AppError, AppErrorKind, Engine, EngineConfig, MountSink, Trial};
use serde_json::json;

use super::{SCRIPT_BYTES, Watch, bundle_source, channel_with};

struct QuietSink;

impl MountSink for QuietSink {
    fn submit(&self, _: MountBatch) {}
}

fn run_script(code: &str) -> (Engine, Arc<AtomicBool>, Arc<AtomicBool>) {
    let failed = Arc::new(AtomicBool::new(false));
    let fail_called = Arc::new(AtomicBool::new(false));
    let shown = Arc::new(AtomicBool::new(false));
    let fail_flag = Arc::clone(&fail_called);
    let watch = Watch::new(Arc::clone(&failed), move || fail_flag.store(true, Ordering::Release));
    let bundle = bundle_source(code.to_owned(), watch).unwrap();
    let show_flag = Arc::clone(&shown);
    let channel = channel_with(
        json!({ "dark": false }),
        failed,
        move || show_flag.store(true, Ordering::Release),
        || {},
    );
    let mut config = EngineConfig::new(bundle);
    config.host = channel;
    config.context = nsh_engine::desktop_context(false);
    config.limits.memory_bytes = SCRIPT_BYTES;
    let engine = Engine::start(config, || ApproxTextEngine, QuietSink).unwrap();
    (engine, fail_called, shown)
}

fn wait_for(flag: &AtomicBool, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if flag.load(Ordering::Acquire) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    flag.load(Ordering::Acquire)
}

#[test]
fn mount_throw_fails_instead_of_signalling_ready() {
    let code = r#"
import { host, mount } from "nsh";
setTimeout(() => host.post("ready"), 0);
mount(() => { throw new Error("boom"); });
"#;
    let (_engine, failed, shown) = run_script(code);
    assert!(wait_for(&failed, Duration::from_secs(5)));
    std::thread::sleep(Duration::from_millis(80));
    assert!(!shown.load(Ordering::Acquire));
}

#[test]
fn valid_mount_signals_ready_without_failing() {
    let code = r#"
import { host, mount } from "nsh";
setTimeout(() => host.post("ready"), 0);
mount(() => null);
"#;
    let (_engine, failed, shown) = run_script(code);
    assert!(wait_for(&shown, Duration::from_secs(5)));
    assert!(!failed.load(Ordering::Acquire));
}

#[test]
fn watch_only_fails_once_and_ignores_uncaught_errors() {
    let failed = Arc::new(AtomicBool::new(false));
    let calls = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&calls);
    let watch = Watch::new(Arc::clone(&failed), move || {
        count.fetch_add(1, Ordering::AcqRel);
    });
    watch.failed(&AppError::new(AppErrorKind::Uncaught, "Error: click"));
    assert!(!failed.load(Ordering::Acquire));
    assert_eq!(calls.load(Ordering::Acquire), 0);

    watch.failed(&AppError::new(AppErrorKind::Load, "Error: mount"));
    watch.failed(&AppError::new(AppErrorKind::Stopped, "out of memory"));
    assert!(failed.load(Ordering::Acquire));
    assert_eq!(calls.load(Ordering::Acquire), 1);
}

#[test]
fn script_without_fuyu_ready_is_rejected_at_startup() {
    let watch = || Watch::new(Arc::new(AtomicBool::new(false)), || {});
    for bad in [
        "import { mount, View } from \"nsh\"; mount(() => null);",
        "import { host } from \"nsh\"; host.post(\"send\", 1);",
        "import { mount as host } from \"nsh\"; host.post(\"ready\");",
        "import { host } from \"nsh\"; repost(\"ready\");",
        "import /* * */ { View } from \"nsh\"; host.post(\"ready\");",
        "imported({ host }, \"nsh\"); host.post(\"ready\");",
    ] {
        let error = bundle_source(bad.to_owned(), watch()).unwrap_err();
        assert!(error.contains("./fuyu") && error.contains("ready"), "{bad}: {error}");
    }
    for good in [
        "import{host as e,mount as t}from\"nsh\";setTimeout(()=>e.post(\"ready\"),0);t(()=>null);",
        "import * as n from 'nsh'; n.host.post('ready');",
        "import { host } from 'nsh'; host.post(`ready`, null);",
        "\u{feff}/*! license */\nimport { element } from \"nsh:rt\";\n//#region page/main.tsx\nimport { host as e } from \"nsh\";\ne.post(\"ready\");",
    ] {
        assert!(bundle_source(good.to_owned(), watch()).is_ok(), "{good}");
    }
}
