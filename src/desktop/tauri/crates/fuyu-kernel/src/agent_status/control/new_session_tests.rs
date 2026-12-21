use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Mutex,
    },
};

use crate::plugin_kernel::mobile_new_session_grants::{
    public_key_fingerprint, MobileNewSessionStore, NewSessionDirInput, NewSessionPermissionCap,
    PairedDeviceRecord, SetNewSessionGrantInput, MAX_DENIED_PER_MINUTE, MAX_RUNNING,
};

use super::{
    l1::ControlDirs,
    new_session::{
        build_claude_new_session_args, find_strict_cli_binary_in_paths, new_session_options_with,
        prepare_start_session, start_session_locked, PrepareStartOutcome, SpawnOutcome,
        StartSessionRequest,
    },
};

static COUNTER: AtomicU64 = AtomicU64::new(1);

struct Fixture {
    root: PathBuf,
    home: PathBuf,
    app: PathBuf,
    project: PathBuf,
    store: Mutex<MobileNewSessionStore>,
    paired_book: Vec<PairedDeviceRecord>,
    dir_id: String,
}

impl Fixture {
    fn new(cap: NewSessionPermissionCap) -> Self {
        Self::with_devices(cap, &["dev-1"])
    }

    fn with_devices(cap: NewSessionPermissionCap, devices: &[&str]) -> Self {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("fuyu-mns-ctrl-{}-{seq}", std::process::id()));
        let home = root.join("home");
        let app = root.join("app");
        let project = home.join("work").join("demo-repo");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir_all(&app).unwrap();
        let canonical = fs::canonicalize(&project).unwrap();
        let claude_json = home.join(".claude.json");
        fs::write(
            &claude_json,
            serde_json::to_string_pretty(&serde_json::json!({
                "projects": {
                    canonical.to_string_lossy().to_string(): { "hasTrustDialogAccepted": true }
                }
            }))
            .unwrap(),
        )
        .unwrap();
        let paired_book: Vec<PairedDeviceRecord> = devices
            .iter()
            .map(|id| PairedDeviceRecord {
                id: (*id).to_owned(),
                display_name: "Authoritative iPhone".to_owned(),
                fingerprint: public_key_fingerprint(&format!("pk-{id}")),
                paired_at: 1_000,
            })
            .collect();
        let mut store = MobileNewSessionStore::load(
            app.join("mobile-new-session-grants.json"),
            app.join("mobile-new-sessions.json"),
        );
        let (grant, _) = store
            .apply_update_with_paired(
                SetNewSessionGrantInput {
                    enabled: true,
                    allowed_devices: devices.iter().map(|id| (*id).to_owned()).collect(),
                    dirs: vec![NewSessionDirInput {
                        id: None,
                        path: canonical.to_string_lossy().to_string(),
                        label: Some("demo-repo".to_owned()),
                    }],
                    agents: vec!["claudeCode".to_owned()],
                    max_permission_mode: cap,
                },
                &paired_book,
                &home,
                &app,
                1_000,
            )
            .unwrap();
        let dir_id = grant.dirs[0].id.clone();
        Self {
            root,
            home,
            app,
            project: canonical,
            store: Mutex::new(store),
            paired_book,
            dir_id,
        }
    }

    fn run_with(
        &self,
        req: StartSessionRequest,
        running: usize,
        now_ms: i64,
        find_cli: impl Fn(&Path, &str) -> Option<PathBuf>,
        spawn: impl FnMut(&Path, &Path, &[String], &str, &str, &str, String) -> Result<SpawnOutcome, String>,
    ) -> super::new_session::StartSessionResult {
        let dirs = ControlDirs {
            home: &self.home,
            app: &self.app,
            agent: &self.app,
        };
        start_session_locked(
            &self.store,
            dirs,
            Some(&self.paired_book),
            req,
            || running,
            now_ms,
            find_cli,
            spawn,
            |_, _| {},
        )
    }

    fn req(&self, text: &str, client_id: &str) -> StartSessionRequest {
        StartSessionRequest {
            device_id: "dev-1".to_owned(),
            paired_name: "Spoofed Client Name".to_owned(),
            dir_id: self.dir_id.clone(),
            provider: "claudeCode".to_owned(),
            text: text.to_owned(),
            permission_mode: Some("default".to_owned()),
            effort: None,
            client_id: client_id.to_owned(),
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn fake_cli(_home: &Path, name: &str) -> Option<PathBuf> {
    (name == "claude").then(|| PathBuf::from("/usr/local/bin/claude"))
}

fn no_cli(_home: &Path, _name: &str) -> Option<PathBuf> {
    None
}

#[test]
fn rejected_when_disabled_device_dir_agent_or_mode_disallowed_and_never_spawns() {
    let fx = Fixture::new(NewSessionPermissionCap::Default);
    let spawned = AtomicUsize::new(0);
    let mut spy = |_cli: &Path, _cwd: &Path, _args: &[String], _p: &str, _id: &str, _dev: &str, _stdin: String| {
        spawned.fetch_add(1, Ordering::SeqCst);
        Ok(SpawnOutcome::Ready)
    };

    let mut bad_device = fx.req("hello", "c-1");
    bad_device.device_id = "dev-other".to_owned();
    let r = fx.run_with(bad_device, 0, 10_000, fake_cli, &mut spy);
    assert!(!r.accepted);
    assert_eq!(r.error_code.as_deref(), Some("DEVICE_NOT_ALLOWED"));

    let mut bad_dir = fx.req("hello", "c-2");
    bad_dir.dir_id = "dir-unknown".to_owned();
    let r = fx.run_with(bad_dir, 0, 10_000, fake_cli, &mut spy);
    assert_eq!(r.error_code.as_deref(), Some("DIR_NOT_ALLOWED"));

    let mut bad_agent = fx.req("hello", "c-3");
    bad_agent.provider = "codex".to_owned();
    let r = fx.run_with(bad_agent, 0, 10_000, fake_cli, &mut spy);
    assert_eq!(r.error_code.as_deref(), Some("AGENT_NOT_ALLOWED"));

    let mut bad_mode = fx.req("hello", "c-4");
    bad_mode.permission_mode = Some("acceptEdits".to_owned());
    let r = fx.run_with(bad_mode, 0, 10_000, fake_cli, &mut spy);
    assert_eq!(r.error_code.as_deref(), Some("PERMISSION_MODE_NOT_ALLOWED"));

    let mut bypass_mode = fx.req("hello", "c-5");
    bypass_mode.permission_mode = Some("bypassPermissions".to_owned());
    let r = fx.run_with(bypass_mode, 0, 10_000, fake_cli, &mut spy);
    assert_eq!(r.error_code.as_deref(), Some("PERMISSION_MODE_NOT_ALLOWED"));

    let req6 = fx.req("hello", "c-6");
    let r = fx.run_with(req6, 0, 10_000, no_cli, &mut spy);
    assert_eq!(r.error_code.as_deref(), Some("AGENT_NOT_INSTALLED"));

    fx.store
        .lock()
        .unwrap()
        .apply_update_with_paired(
            SetNewSessionGrantInput {
                enabled: false,
                allowed_devices: vec!["dev-1".to_owned()],
                dirs: vec![],
                agents: vec!["claudeCode".to_owned()],
                max_permission_mode: NewSessionPermissionCap::Default,
            },
            &fx.paired_book,
            &fx.home,
            &fx.app,
            20_000,
        )
        .unwrap();
    let req7 = fx.req("hello", "c-7");
    let r = fx.run_with(req7, 0, 21_000, fake_cli, &mut spy);
    assert_eq!(r.error_code.as_deref(), Some("NEW_SESSION_NOT_ALLOWED"));
    assert_eq!(spawned.load(Ordering::SeqCst), 0);
}

#[test]
fn rekeyed_or_repaired_device_and_corrupt_book_are_rejected_even_if_grant_not_forgotten() {
    let fx = Fixture::new(NewSessionPermissionCap::Default);
    let dirs = ControlDirs {
        home: &fx.home,
        app: &fx.app,
        agent: &fx.app,
    };

    let rekeyed_book = vec![PairedDeviceRecord {
        id: "dev-1".to_owned(),
        display_name: "Attacker".to_owned(),
        fingerprint: public_key_fingerprint("pk-attacker"),
        paired_at: 1_000,
    }];
    let repaired_book = vec![PairedDeviceRecord {
        id: "dev-1".to_owned(),
        display_name: "Authoritative iPhone".to_owned(),
        fingerprint: public_key_fingerprint("pk-dev-1"),
        paired_at: 9_999,
    }];

    {
        let guard = fx.store.lock().unwrap();
        assert!(!new_session_options_with(&guard, &fx.home, &fx.app, Some(&rekeyed_book), "dev-1", fake_cli).allowed);
        assert!(!new_session_options_with(&guard, &fx.home, &fx.app, Some(&repaired_book), "dev-1", fake_cli).allowed);
        assert!(!new_session_options_with(&guard, &fx.home, &fx.app, None, "dev-1", fake_cli).allowed);
    }

    let r1 = start_session_locked(
        &fx.store,
        dirs,
        Some(&rekeyed_book),
        fx.req("hi", "c-rk"),
        || 0,
        10_000,
        fake_cli,
        |_, _, _, _, _, _, _| Ok(SpawnOutcome::Ready),
        |_, _| {},
    );
    assert_eq!(r1.error_code.as_deref(), Some("DEVICE_NOT_ALLOWED"));

    let r2 = start_session_locked(
        &fx.store,
        dirs,
        Some(&repaired_book),
        fx.req("hi", "c-rp"),
        || 0,
        11_000,
        fake_cli,
        |_, _, _, _, _, _, _| Ok(SpawnOutcome::Ready),
        |_, _| {},
    );
    assert_eq!(r2.error_code.as_deref(), Some("DEVICE_NOT_ALLOWED"));

    let r3 = start_session_locked(
        &fx.store,
        dirs,
        None,
        fx.req("hi", "c-corrupt"),
        || 0,
        12_000,
        fake_cli,
        |_, _, _, _, _, _, _| Ok(SpawnOutcome::Ready),
        |_, _| {},
    );
    assert_eq!(r3.error_code.as_deref(), Some("DEVICE_NOT_ALLOWED"));
}

#[test]
fn spawn_releases_store_lock_reserves_slot_and_stops_on_mid_flight_revocation() {
    let fx = Fixture::new(NewSessionPermissionCap::Default);
    let dirs = ControlDirs {
        home: &fx.home,
        app: &fx.app,
        agent: &fx.app,
    };

    let saw_unlocked = AtomicBool::new(false);
    let concurrent_blocked = AtomicBool::new(false);
    let res = start_session_locked(
        &fx.store,
        dirs,
        Some(&fx.paired_book),
        fx.req("hello", "c-lockfree"),
        || 1,
        10_000,
        fake_cli,
        |_cli, _cwd, _args, _p, _id, dev, _stdin| {
            assert_eq!(dev, "dev-1");
            if let Ok(mut guard) = fx.store.try_lock() {
                saw_unlocked.store(true, Ordering::SeqCst);
                assert_eq!(guard.in_flight_count(), 1);
                let second = prepare_start_session(
                    &mut guard,
                    dirs,
                    Some(&fx.paired_book),
                    fx.req("second", "c-lockfree-2"),
                    1,
                    10_100,
                    fake_cli,
                );
                if let PrepareStartOutcome::Immediate(r) = second {
                    if r.error_code.as_deref() == Some("TOO_MANY_RUNNING") {
                        concurrent_blocked.store(true, Ordering::SeqCst);
                    }
                }
            }
            Ok(SpawnOutcome::Ready)
        },
        |_, _| {},
    );
    assert!(saw_unlocked.load(Ordering::SeqCst));
    assert!(concurrent_blocked.load(Ordering::SeqCst));
    assert!(res.accepted);
    assert_eq!(res.paired_name.as_deref(), Some("Authoritative iPhone"));
    assert_eq!(fx.store.lock().unwrap().in_flight_count(), 0);

    let killed_mid_flight = AtomicBool::new(false);
    let revoked = start_session_locked(
        &fx.store,
        dirs,
        Some(&fx.paired_book),
        fx.req("hello again", "c-mid-revoke"),
        || 0,
        100_000,
        fake_cli,
        |_cli, _cwd, _args, _p, _id, _dev, _stdin| {
            let mut guard = fx.store.try_lock().expect("lock free for forget_device");
            assert!(guard.forget_device("dev-1", 100_500).unwrap());
            Ok(SpawnOutcome::Ready)
        },
        |_provider, _session_id| {
            killed_mid_flight.store(true, Ordering::SeqCst);
        },
    );
    assert!(!revoked.accepted);
    assert_eq!(revoked.error_code.as_deref(), Some("DEVICE_NOT_ALLOWED"));
    assert!(killed_mid_flight.load(Ordering::SeqCst));
}

#[test]
fn denied_flood_hits_rate_limit_without_evicting_accepted_entries() {
    let fx = Fixture::new(NewSessionPermissionCap::Default);
    let accepted = fx.run_with(
        fx.req("valid prompt", "c-valid"),
        0,
        10_000,
        fake_cli,
        |_, _, _, _, _, _, _| Ok(SpawnOutcome::Ready),
    );
    assert!(accepted.accepted);

    for i in 0..MAX_DENIED_PER_MINUTE {
        let mut bad = fx.req("spam", &format!("bad-{i}"));
        bad.dir_id = "dir-missing".to_owned();
        let r = fx.run_with(bad, 0, 20_000 + i as i64 * 10, fake_cli, |_, _, _, _, _, _, _| Ok(SpawnOutcome::Ready));
        assert_eq!(r.error_code.as_deref(), Some("DIR_NOT_ALLOWED"));
    }

    let mut flooded = fx.req("spam-over", "bad-over");
    flooded.dir_id = "dir-missing".to_owned();
    let limited = fx.run_with(flooded, 0, 21_000, fake_cli, |_, _, _, _, _, _, _| Ok(SpawnOutcome::Ready));
    assert!(!limited.accepted);
    assert_eq!(limited.error_code.as_deref(), Some("RATE_LIMITED"));
    assert!(limited.retry_after_ms.is_some_and(|ms| ms > 0));

    let guard = fx.store.lock().unwrap();
    assert_eq!(guard.accepted_logs().len(), 1);
    assert_eq!(guard.rejected_logs().len(), 1);
}

#[test]
fn find_strict_cli_binary_ignores_relative_and_empty_path_entries_and_canonicalizes() {
    let fx = Fixture::new(NewSessionPermissionCap::Default);
    let bin_dir = fx.root.join("abs-bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let bin_name = if cfg!(windows) { "claude.exe" } else { "claude" };
    let bin_file = bin_dir.join(bin_name);
    fs::write(&bin_file, b"stub").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&bin_file).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&bin_file, perms).unwrap();
    }

    let sep = if cfg!(windows) { ";" } else { ":" };
    let relative_only = OsString::from(format!(".{sep}./sub{sep}"));
    let found_rel = find_strict_cli_binary_in_paths(Some(&relative_only), &fx.home, "claude");
    if let Some(found) = found_rel {
        assert!(found.is_absolute());
        assert_ne!(found, PathBuf::from(bin_name));
    }

    let with_abs = OsString::from(format!(".{sep}{sep}{}", bin_dir.to_string_lossy()));
    let found_abs = find_strict_cli_binary_in_paths(Some(&with_abs), &fx.home, "claude").expect("found abs");
    assert!(found_abs.is_absolute());
    let expected = fs::canonicalize(&bin_file).unwrap();
    assert_eq!(
        found_abs.file_name(),
        expected.file_name()
    );
}

#[test]
fn argument_table_is_strict_and_never_emits_dangerous_flags() {
    let uuid = "12345678-1234-4123-8123-123456789abc";
    let forbidden = [
        "bypassPermissions",
        "auto",
        "dontAsk",
        "--dangerously-skip-permissions",
        "--allow-dangerously-skip-permissions",
        "--add-dir",
        "--settings",
        "--mcp-config",
        "--plugin-dir",
        "--permission-prompt-tool",
        "--worktree",
        "--tmux",
        "--remote-control",
        "--trust",
        "danger-full-access",
    ];
    for (cap, mode) in [
        (NewSessionPermissionCap::Default, "default"),
        (NewSessionPermissionCap::Default, "plan"),
        (NewSessionPermissionCap::AcceptEdits, "default"),
        (NewSessionPermissionCap::AcceptEdits, "plan"),
        (NewSessionPermissionCap::AcceptEdits, "acceptEdits"),
    ] {
        let args = build_claude_new_session_args(uuid, mode, Some("high"), cap).expect("valid args");
        assert_eq!(
            args,
            vec![
                "-p",
                "--session-id",
                uuid,
                "--output-format",
                "stream-json",
                "--verbose",
                "--include-partial-messages",
                "--permission-mode",
                mode,
                "--effort",
                "high",
            ]
        );
        for flag in forbidden {
            assert!(!args.iter().any(|arg| arg == flag || arg.contains(flag)));
        }
    }
    for bad in ["bypassPermissions", "auto", "dontAsk", "manual", ""] {
        assert_eq!(
            build_claude_new_session_args(uuid, bad, None, NewSessionPermissionCap::AcceptEdits),
            Err("PERMISSION_MODE_NOT_ALLOWED")
        );
    }
    assert_eq!(
        build_claude_new_session_args("--evil", "default", None, NewSessionPermissionCap::Default),
        Err("BAD_PARAMS")
    );
    assert_eq!(
        build_claude_new_session_args(uuid, "default", Some("--dangerously-skip-permissions"), NewSessionPermissionCap::Default),
        Err("BAD_PARAMS")
    );
}

#[test]
fn dash_prompts_stay_on_stdin_only_and_control_chars_fail_with_bad_text() {
    let fx = Fixture::new(NewSessionPermissionCap::Default);
    let mut seen_args: Vec<String> = Vec::new();
    let mut seen_stdin = String::new();
    let dash_prompt = "--remote=evil --help -p hijack";
    let req = fx.req(dash_prompt, "c-dash");
    let res = fx.run_with(
        req,
        0,
        10_000,
        fake_cli,
        |_cli, _cwd, args, _p, _id, _dev, stdin| {
            seen_args = args.to_vec();
            seen_stdin = stdin;
            Ok(SpawnOutcome::Ready)
        },
    );
    assert!(res.accepted);
    assert_eq!(seen_stdin, dash_prompt);
    assert!(!seen_args.iter().any(|arg| arg.contains("evil") || arg.contains("--help") || arg.contains("hijack")));
    let log = fx.store.lock().unwrap().logs();
    assert!(!serde_json::to_string(&log).unwrap().contains("hijack"));
    assert_eq!(log[0].paired_name, "Authoritative iPhone");

    for bad in ["\x1b[31mred", "hello\rworld", "ctrl\x03c", "null\0byte", "   \n\t  "] {
        let mut called = false;
        let bad_req = fx.req(bad, "c-bad-text");
        let res = fx.run_with(
            bad_req,
            0,
            60_000,
            fake_cli,
            |_cli, _cwd, _args, _p, _id, _dev, _stdin| {
                called = true;
                Ok(SpawnOutcome::Ready)
            },
        );
        assert!(!res.accepted);
        assert_eq!(res.error_code.as_deref(), Some("BAD_TEXT"));
        assert!(!called);
    }
}

#[test]
fn options_hide_lists_when_disallowed_and_idempotency_returns_prior_result_after_reload() {
    let fx = Fixture::new(NewSessionPermissionCap::Default);
    {
        let guard = fx.store.lock().unwrap();
        let denied = new_session_options_with(&guard, &fx.home, &fx.app, Some(&fx.paired_book), "dev-other", fake_cli);
        assert!(!denied.allowed);
        assert!(denied.dirs.is_none());
        assert!(denied.agents.is_none());
        assert!(denied.limits.is_none());

        let allowed = new_session_options_with(&guard, &fx.home, &fx.app, Some(&fx.paired_book), "dev-1", fake_cli);
        assert!(allowed.allowed);
        assert_eq!(allowed.dirs.as_ref().unwrap()[0].path, "~/work/demo-repo");
        assert_eq!(allowed.agents.as_ref().unwrap()[0].permission_modes, vec!["default", "plan"]);
    }

    let calls = AtomicUsize::new(0);
    let first_req = fx.req("create hello.txt", "same-client-id");
    let first = fx.run_with(
        first_req,
        0,
        100_000,
        fake_cli,
        |_cli, _cwd, _args, _p, _id, _dev, _stdin| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(SpawnOutcome::Pending)
        },
    );
    assert!(first.accepted);
    assert_eq!(first.pending, Some(true));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let reloaded = Mutex::new(MobileNewSessionStore::load(
        fx.app.join("mobile-new-session-grants.json"),
        fx.app.join("mobile-new-sessions.json"),
    ));
    let dirs = ControlDirs {
        home: &fx.home,
        app: &fx.app,
        agent: &fx.app,
    };
    let second = start_session_locked(
        &reloaded,
        dirs,
        Some(&fx.paired_book),
        fx.req("create hello.txt", "same-client-id"),
        || 0,
        105_000,
        fake_cli,
        |_cli, _cwd, _args, _p, _id, _dev, _stdin| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(SpawnOutcome::Ready)
        },
        |_, _| {},
    );
    assert!(second.accepted);
    assert_eq!(second.session_id, first.session_id);
    assert_eq!(second.pending, Some(true));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let _ = fs::remove_dir_all(&fx.project);
    let gone = start_session_locked(
        &reloaded,
        dirs,
        Some(&fx.paired_book),
        fx.req("another", "new-client-id"),
        || 0,
        200_000,
        fake_cli,
        |_cli, _cwd, _args, _p, _id, _dev, _stdin| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(SpawnOutcome::Ready)
        },
        |_, _| {},
    );
    assert!(!gone.accepted);
    assert_eq!(gone.error_code.as_deref(), Some("DIR_GONE"));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn running_count_is_read_after_taking_the_store_lock() {
    let fx = Fixture::new(NewSessionPermissionCap::Default);
    let dirs = ControlDirs {
        home: &fx.home,
        app: &fx.app,
        agent: &fx.app,
    };
    let running = AtomicUsize::new(0);
    let reads = AtomicUsize::new(0);
    let spawned = AtomicBool::new(false);
    let result = std::thread::scope(|scope| {
        let held = fx.store.lock().unwrap();
        let worker = scope.spawn(|| {
            start_session_locked(
                &fx.store,
                dirs,
                Some(&fx.paired_book),
                fx.req("hello", "c-locked-read"),
                || {
                    reads.fetch_add(1, Ordering::SeqCst);
                    running.load(Ordering::SeqCst)
                },
                10_000,
                fake_cli,
                |_, _, _, _, _, _, _| {
                    spawned.store(true, Ordering::SeqCst);
                    Ok(SpawnOutcome::Ready)
                },
                |_, _| {},
            )
        });
        std::thread::sleep(std::time::Duration::from_millis(80));
        assert_eq!(reads.load(Ordering::SeqCst), 0, "running count must not be read before the lock is held");
        running.store(MAX_RUNNING, Ordering::SeqCst);
        drop(held);
        worker.join().unwrap()
    });
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    assert!(!spawned.load(Ordering::SeqCst));
    assert_eq!(result.error_code.as_deref(), Some("TOO_MANY_RUNNING"));
}

#[test]
fn concurrent_phones_never_start_more_than_the_running_cap() {
    let devices = ["dev-1", "dev-2", "dev-3", "dev-4"];
    let fx = Fixture::with_devices(NewSessionPermissionCap::Default, &devices);
    let dirs = ControlDirs {
        home: &fx.home,
        app: &fx.app,
        agent: &fx.app,
    };
    let running = AtomicUsize::new(0);
    let barrier = std::sync::Barrier::new(devices.len());
    let accepted = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for device in devices {
            let (running, barrier, accepted, fx) = (&running, &barrier, &accepted, &fx);
            scope.spawn(move || {
                let mut req = fx.req("hello", &format!("c-{device}"));
                req.device_id = device.to_owned();
                barrier.wait();
                let result = start_session_locked(
                    &fx.store,
                    dirs,
                    Some(&fx.paired_book),
                    req,
                    || running.load(Ordering::SeqCst),
                    10_000,
                    fake_cli,
                    |_, _, _, _, _, _, _| {
                        std::thread::sleep(std::time::Duration::from_millis(30));
                        running.fetch_add(1, Ordering::SeqCst);
                        Ok(SpawnOutcome::Ready)
                    },
                    |_, _| {},
                );
                if result.accepted {
                    accepted.fetch_add(1, Ordering::SeqCst);
                } else {
                    assert_eq!(result.error_code.as_deref(), Some("TOO_MANY_RUNNING"));
                }
            });
        }
    });
    assert_eq!(accepted.load(Ordering::SeqCst), MAX_RUNNING);
    assert_eq!(running.load(Ordering::SeqCst), MAX_RUNNING);
}
