use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, AtomicUsize, Ordering},
};

use crate::plugin_kernel::mobile_new_session_grants::{
    MobileNewSessionStore, NewSessionDirInput, NewSessionPermissionCap, SetNewSessionGrantInput,
};

use super::{
    l1::ControlDirs,
    new_session::{
        build_claude_new_session_args, new_session_options_with, start_session_with, SpawnOutcome,
        StartSessionRequest,
    },
};

static COUNTER: AtomicU64 = AtomicU64::new(1);

struct Fixture {
    root: PathBuf,
    home: PathBuf,
    app: PathBuf,
    project: PathBuf,
    store: MobileNewSessionStore,
    dir_id: String,
}

impl Fixture {
    fn new(cap: NewSessionPermissionCap) -> Self {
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
        let mut store = MobileNewSessionStore::load(
            app.join("mobile-new-session-grants.json"),
            app.join("mobile-new-sessions.json"),
        );
        let grant = store
            .apply_update(
                SetNewSessionGrantInput {
                    enabled: true,
                    allowed_devices: vec!["dev-1".to_owned()],
                    dirs: vec![NewSessionDirInput {
                        id: None,
                        path: canonical.to_string_lossy().to_string(),
                        label: Some("demo-repo".to_owned()),
                    }],
                    agents: vec!["claudeCode".to_owned()],
                    max_permission_mode: cap,
                },
                &home,
                &app,
                1_000,
            )
            .unwrap();
        let dir_id = grant.dirs[0].id.clone();
        Self { root, home, app, project: canonical, store, dir_id }
    }

    fn run_with(
        &mut self,
        req: StartSessionRequest,
        running: usize,
        now_ms: i64,
        find_cli: impl Fn(&Path, &str) -> Option<PathBuf>,
        spawn: impl FnMut(&Path, &Path, &[String], &str, &str, String) -> Result<SpawnOutcome, String>,
    ) -> super::new_session::StartSessionResult {
        let dirs = ControlDirs {
            home: &self.home,
            app: &self.app,
            agent: &self.app,
        };
        start_session_with(&mut self.store, dirs, req, running, now_ms, find_cli, spawn)
    }

    fn req(&self, text: &str, client_id: &str) -> StartSessionRequest {
        StartSessionRequest {
            device_id: "dev-1".to_owned(),
            paired_name: "My iPhone".to_owned(),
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
    let mut fx = Fixture::new(NewSessionPermissionCap::Default);
    let spawned = AtomicUsize::new(0);
    let mut spy = |_cli: &Path, _cwd: &Path, _args: &[String], _p: &str, _id: &str, _stdin: String| {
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
        .apply_update(
            SetNewSessionGrantInput {
                enabled: false,
                allowed_devices: vec!["dev-1".to_owned()],
                dirs: vec![],
                agents: vec!["claudeCode".to_owned()],
                max_permission_mode: NewSessionPermissionCap::Default,
            },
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
    let mut fx = Fixture::new(NewSessionPermissionCap::Default);
    let mut seen_args: Vec<String> = Vec::new();
    let mut seen_stdin = String::new();
    let dash_prompt = "--remote=evil --help -p hijack";
    let req = fx.req(dash_prompt, "c-dash");
    let res = fx.run_with(
        req,
        0,
        10_000,
        fake_cli,
        |_cli, _cwd, args, _p, _id, stdin| {
            seen_args = args.to_vec();
            seen_stdin = stdin;
            Ok(SpawnOutcome::Ready)
        },
    );
    assert!(res.accepted);
    assert_eq!(seen_stdin, dash_prompt);
    assert!(!seen_args.iter().any(|arg| arg.contains("evil") || arg.contains("--help") || arg.contains("hijack")));
    let log = fx.store.logs();
    assert!(!serde_json::to_string(&log).unwrap().contains("hijack"));

    for bad in ["\x1b[31mred", "hello\rworld", "ctrl\x03c", "null\0byte", "   \n\t  "] {
        let mut called = false;
        let bad_req = fx.req(bad, "c-bad-text");
        let res = fx.run_with(
            bad_req,
            0,
            60_000,
            fake_cli,
            |_cli, _cwd, _args, _p, _id, _stdin| {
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
    let mut fx = Fixture::new(NewSessionPermissionCap::Default);
    let denied = new_session_options_with(&fx.store, &fx.home, &fx.app, "dev-other", fake_cli);
    assert!(!denied.allowed);
    assert!(denied.dirs.is_none());
    assert!(denied.agents.is_none());
    assert!(denied.limits.is_none());

    let allowed = new_session_options_with(&fx.store, &fx.home, &fx.app, "dev-1", fake_cli);
    assert!(allowed.allowed);
    assert_eq!(allowed.dirs.as_ref().unwrap()[0].path, "~/work/demo-repo");
    assert_eq!(allowed.agents.as_ref().unwrap()[0].permission_modes, vec!["default", "plan"]);

    let calls = AtomicUsize::new(0);
    let first_req = fx.req("create hello.txt", "same-client-id");
    let first = fx.run_with(
        first_req,
        0,
        100_000,
        fake_cli,
        |_cli, _cwd, _args, _p, _id, _stdin| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(SpawnOutcome::Pending)
        },
    );
    assert!(first.accepted);
    assert_eq!(first.pending, Some(true));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let mut reloaded = MobileNewSessionStore::load(
        fx.app.join("mobile-new-session-grants.json"),
        fx.app.join("mobile-new-sessions.json"),
    );
    let dirs = ControlDirs {
        home: &fx.home,
        app: &fx.app,
        agent: &fx.app,
    };
    let second = start_session_with(
        &mut reloaded,
        dirs,
        fx.req("create hello.txt", "same-client-id"),
        0,
        105_000,
        fake_cli,
        |_cli, _cwd, _args, _p, _id, _stdin| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(SpawnOutcome::Ready)
        },
    );
    assert!(second.accepted);
    assert_eq!(second.session_id, first.session_id);
    assert_eq!(second.pending, Some(true));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let _ = fs::remove_dir_all(&fx.project);
    let gone = start_session_with(
        &mut reloaded,
        dirs,
        fx.req("another", "new-client-id"),
        0,
        200_000,
        fake_cli,
        |_cli, _cwd, _args, _p, _id, _stdin| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(SpawnOutcome::Ready)
        },
    );
    assert!(!gone.accepted);
    assert_eq!(gone.error_code.as_deref(), Some("DIR_GONE"));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
