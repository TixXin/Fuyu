use std::{
    io::{BufRead, BufReader, Write},
    sync::{mpsc, Arc},
    thread,
    time::{Duration, Instant},
};

use fuyu_kernel::agent_status::host::{has_baseline, label, watcher_stop_flag};
use serde_json::{json, Value};

use super::*;

struct FakeHost {
    to_rust: Option<std::io::PipeWriter>,
    from_rust: mpsc::Receiver<Value>,
}

impl FakeHost {
    fn connect() -> Self {
        let serve = plugin_base::Serve::registered().expect("registered host services");
        let (host_reads, rust_writes) = std::io::pipe().expect("host_reads pipe");
        let (rust_reads, host_writes) = std::io::pipe().expect("rust_reads pipe");
        let _rpc = plugin_base::Rpc::start_serving(rust_reads, rust_writes, Some(Arc::new(serve)), |_, _| {}, |_| {});
        let (tx, from_rust) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(host_reads).lines().map_while(Result::ok) {
                if let Ok(value) = serde_json::from_str::<Value>(&line) {
                    if tx.send(value).is_err() {
                        return;
                    }
                }
            }
        });
        Self { to_rust: Some(host_writes), from_rust }
    }

    fn call(&mut self, id: u64, method: &str, params: Value) -> Value {
        let writer = self.to_rust.as_mut().expect("host pipe open");
        writeln!(writer, "{}", json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).expect("write request");
        writer.flush().expect("flush request");
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let message = self.from_rust.recv_timeout(left).expect("host response");
            if message.get("id") == Some(&json!(id)) {
                return message;
            }
        }
    }

    fn crash(&mut self) {
        self.to_rust.take();
    }
}

fn wait_until(timeout: Duration, mut check: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if check() {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    check()
}

#[test]
fn usage_labels_are_the_names_the_window_already_reads() {
    assert_eq!(label(&fuyu_kernel::agent_status::usage::UsageSource::Codex), "codex");
    assert_eq!(label(&crate::claude_usage::UsageErrorKind::TokenExpired), "tokenExpired");
}

#[test]
fn watching_starts_and_stops_on_demand_and_registers_agents_watch() {
    let _guard = watch_test_lock();
    let serve = plugin_base::Serve::registered().unwrap_or_default();
    assert!(serve.names().contains(&"agents.watch"));
    set_watching(true).expect("start watching");
    assert!(is_watching());
    set_watching(false).expect("stop watching");
    assert!(!is_watching());
}

#[test]
fn host_disconnect_or_reconnect_stops_agents_watching_without_explicit_unwatch() {
    let _guard = watch_test_lock();
    let _ = set_watching(false);

    let mut first = FakeHost::connect();
    let reply = first.call(1, "agents.watch", json!({ "watching": true }));
    assert_eq!(reply.get("result"), Some(&json!({ "watching": true })));
    assert!(is_watching());
    let first_thread = watcher_stop_flag().expect("watcher thread started");

    first.crash();
    let stopped_after_crash = wait_until(Duration::from_millis(600), || {
        !is_watching() && first_thread.upgrade().is_none()
    });

    let mut old_host = FakeHost::connect();
    assert_eq!(old_host.call(1, "agents.watch", json!({ "watching": true })).get("result"), Some(&json!({ "watching": true })));
    let old_thread = watcher_stop_flag().expect("old watcher thread started");
    let baseline_dir = std::env::temp_dir().join(format!("fuyu-host-reconnect-baseline-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&baseline_dir);
    fuyu_kernel::agent_status::host::observe_scan(&[], &baseline_dir, 1_000);
    let _ = std::fs::remove_dir_all(&baseline_dir);
    assert!(has_baseline());

    let mut reconnected = FakeHost::connect();
    assert_eq!(reconnected.call(1, "agents.watch", json!({ "watching": true })).get("result"), Some(&json!({ "watching": true })));
    let baseline_reset_on_reconnect = !has_baseline();
    let old_thread_stopped_on_reconnect = wait_until(Duration::from_millis(600), || old_thread.upgrade().is_none());
    let reconnected_thread = watcher_stop_flag().expect("reconnected watcher thread started");

    old_host.crash();
    thread::sleep(Duration::from_millis(80));
    let stayed_watching_for_new_host = is_watching() && reconnected_thread.upgrade().is_some();

    reconnected.crash();
    let stopped_after_second_crash = wait_until(Duration::from_millis(600), || {
        !is_watching() && reconnected_thread.upgrade().is_none()
    });

    let _ = set_watching(false);
    assert!(stopped_after_crash, "watching and thread must stop automatically when the plugin host disconnects");
    assert!(baseline_reset_on_reconnect, "reconnecting host must reset the previous host digest baseline");
    assert!(old_thread_stopped_on_reconnect, "reconnecting host must stop the previous watcher thread");
    assert!(stayed_watching_for_new_host, "old host pipe closing late must not stop the reconnected host watcher");
    assert!(stopped_after_second_crash, "watching and thread must stop when the reconnected host disconnects");
}

#[test]
fn a_watch_start_overtaken_by_a_later_stop_is_dropped() {
    let _guard = watch_test_lock();
    let _ = set_watching(false);
    let mut host = FakeHost::connect();
    let stop = host.call(1, "agents.watch", json!({ "watching": false, "seq": 20 }));
    let late_start = host.call(2, "agents.watch", json!({ "watching": true, "seq": 10 }));
    let after_late_start = is_watching();
    let restart = host.call(3, "agents.watch", json!({ "watching": true, "seq": 30 }));
    let after_restart = is_watching();
    let _ = host.call(4, "agents.watch", json!({ "watching": false, "seq": 40 }));
    let after_stop = is_watching();
    host.crash();
    let _ = set_watching(false);
    assert!(stop.get("result").is_some(), "{stop}");
    assert!(!after_late_start, "a start older than the last stop must not start watching: {late_start}");
    assert_eq!(late_start.get("result"), Some(&json!({ "watching": false })));
    assert!(after_restart, "a newer start still starts watching: {restart}");
    assert!(!after_stop);
}
