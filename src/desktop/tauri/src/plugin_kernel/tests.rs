use std::{
    path::PathBuf,
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};

use plugin_base::{find_node, Event, HostSpec, HostState, NodeSearch, NodeVersion, Supervisor, Timing, MINIMUM_NODE};
use serde_json::Value;

use super::{bisect, builtins_file, containment, node_status::{self, FailureCause, NodeGate, NodeStatus}, safe_mode::{self, Cause, Tracker}, enabled, host_args, on_by_default, host_env, host_files, host_origins, host_script, inspect_enabled, memory_of, resolve_max_old_space_mb, spec_for, track, window_origins, without_verbatim_prefix, HostFiles, HostMode, MEMORY_MEASURE};

#[test]
fn node_gets_the_installed_host_path_without_the_verbatim_prefix_it_cannot_resolve() {
    let plain = |text: &str| without_verbatim_prefix(std::path::Path::new(text)).to_string_lossy().into_owned();
    assert_eq!(plain(r"\\?\C:\Users\me\AppData\Local\Fuyu"), r"C:\Users\me\AppData\Local\Fuyu");
    assert_eq!(plain(r"C:\Users\me\AppData\Local\Fuyu"), r"C:\Users\me\AppData\Local\Fuyu");
    assert_eq!(plain(r"\\?\UNC\server\share\Fuyu"), r"\\?\UNC\server\share\Fuyu");
    assert_eq!(plain("/Applications/Fuyu.app/Contents/Resources"), "/Applications/Fuyu.app/Contents/Resources");
}

#[test]
fn on_windows_the_host_gets_a_smaller_threadpool_unless_the_user_already_chose_one() {
    let env = host_env(true, None);
    assert_eq!(env.len(), 1);
    assert_eq!((env[0].0.to_str(), env[0].1.to_str()), (Some("UV_THREADPOOL_SIZE"), Some("2")));
    assert!(host_env(true, Some("8")).is_empty(), "an explicit size from the environment is passed through unchanged");
    assert!(host_env(false, None).is_empty(), "other systems do not commit thread stacks up front");
}

#[test]
fn a_development_build_starts_the_host_unless_the_switch_is_exactly_0() {
    for on in [None, Some(""), Some("1"), Some("true"), Some(" 0")] {
        assert!(enabled(true, on), "{on:?}");
    }
    assert!(!enabled(true, Some("0")));
}

#[test]
fn a_release_build_starts_the_host_only_when_the_switch_is_exactly_1() {
    assert!(enabled(false, Some("1")));
    for off in [None, Some(""), Some("0"), Some("true"), Some(" 1"), Some("yes")] {
        assert!(!enabled(false, off), "{off:?}");
    }
}

#[test]
fn every_build_starts_the_host_by_default_and_zero_turns_it_off() {
    assert!(on_by_default(true, "0.3.10"));
    assert!(on_by_default(false, "0.3.10-beta.2"));
    assert!(on_by_default(false, "0.4.0-rc.1"));
    assert!(on_by_default(false, "0.3.10"));
    assert!(on_by_default(false, "0.4.0"));
    assert!(enabled(on_by_default(false, "0.4.0"), None));
    assert!(enabled(on_by_default(false, "0.3.10-beta.2"), None));
    assert!(!enabled(on_by_default(false, "0.4.0"), Some("0")));
    assert!(!enabled(on_by_default(false, "0.3.10-beta.2"), Some("0")));
}

#[test]
fn tauri_config_enforces_a_csp_without_eval_or_remote_scripts() {
    let config_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json");
    let config: Value = serde_json::from_str(&std::fs::read_to_string(config_path).unwrap()).unwrap();
    let csp = config["app"]["security"]["csp"].as_str().expect("app.security.csp must be a string");
    let directives: std::collections::BTreeMap<&str, Vec<&str>> = csp
        .split(';')
        .filter_map(|part| {
            let mut tokens = part.split_whitespace();
            Some((tokens.next()?, tokens.collect()))
        })
        .collect();
    let scripts = &directives["script-src"];
    assert!(!scripts.contains(&"'unsafe-eval'"));
    assert!(!scripts.contains(&"'unsafe-inline'"));
    assert!(!scripts.iter().any(|item| *item == "https:" || *item == "http:"));
    assert!(scripts.contains(&"'self'") && scripts.contains(&"fuyu-plugin:") && scripts.contains(&"http://fuyu-plugin.localhost"));
    assert_eq!(directives["object-src"], ["'none'"]);
    assert!(directives["connect-src"].contains(&"ipc:") && directives["connect-src"].contains(&"ws://127.0.0.1:*"));
}

#[test]
fn node_status_serializes_with_a_state_tag_for_the_window() {
    let downloading = serde_json::to_value(NodeStatus::Downloading { downloaded: 5, total: Some(9), source: None }).unwrap();
    assert_eq!(downloading, serde_json::json!({ "state": "downloading", "downloaded": 5, "total": 9 }));
    let mirrored = serde_json::to_value(NodeStatus::Downloading {
        downloaded: 5,
        total: Some(9),
        source: node_status::source_host("https://user:secret@cdn.npmmirror.com:443/binaries/node/v26.13.1/node.zip?token=abc"),
    }).unwrap();
    assert_eq!(mirrored, serde_json::json!({ "state": "downloading", "downloaded": 5, "total": 9, "source": "cdn.npmmirror.com" }));
    assert_eq!(node_status::source_host(""), None);
    let failed = serde_json::to_value(NodeStatus::Failed { error: "offline".into(), cause: FailureCause::Network, tried: Vec::new() }).unwrap();
    assert_eq!(failed, serde_json::json!({ "state": "failed", "error": "offline", "cause": "network" }));
    let minimum = NodeVersion(22, 15, 0);
    let skipped = NodeStatus::from(plugin_base::NodeFailure {
        message: "everything, for the log".into(),
        summary: "offline".into(),
        cause: plugin_base::FailureCause::Network,
        tried: vec![
            ("D:/nodejs/node.exe".into(), plugin_base::Unusable::Shared),
            ("bin/node".into(), plugin_base::Unusable::Relative),
            ("/old/node".into(), plugin_base::Unusable::TooOld { version: NodeVersion(20, 1, 0), minimum }),
            ("/broken/node".into(), plugin_base::Unusable::Broken("no answer".into())),
            ("/gone/node".into(), plugin_base::Unusable::Missing),
        ],
    });
    assert_eq!(
        serde_json::to_value(skipped).unwrap(),
        serde_json::json!({ "state": "failed", "error": "offline", "cause": "network", "tried": [
            { "path": "D:/nodejs/node.exe", "reason": "shared" },
            { "path": "bin/node", "reason": "relative" },
            { "path": "/old/node", "reason": "old", "version": "20.1.0", "minimum": "22.15.0" },
            { "path": "/broken/node", "reason": "broken", "detail": "no answer" },
        ] })
    );
    assert_eq!(serde_json::to_value(NodeStatus::Checking).unwrap(), serde_json::json!({ "state": "checking" }));
}

#[test]
fn a_retry_only_counts_after_a_failure_and_wakes_the_waiting_start() {
    let gate = std::sync::Arc::new(NodeGate::default());
    assert!(!gate.retry(), "nothing to retry while Node is still being looked for");
    gate.set(NodeStatus::Failed { error: "offline".into(), cause: FailureCause::Network, tried: Vec::new() });
    let waiting = {
        let gate = gate.clone();
        std::thread::spawn(move || gate.wait_for_retry())
    };
    std::thread::sleep(Duration::from_millis(20));
    assert!(gate.retry());
    assert_eq!(gate.current(), NodeStatus::Checking);
    assert!(!gate.retry(), "a second click while checking does nothing");
    assert!(waiting.join().unwrap(), "the start thread wakes up to try again");
}

#[test]
fn stopping_releases_a_start_that_waits_for_a_retry() {
    let gate = std::sync::Arc::new(NodeGate::default());
    gate.set(NodeStatus::Failed { error: "offline".into(), cause: FailureCause::Network, tried: Vec::new() });
    let waiting = {
        let gate = gate.clone();
        std::thread::spawn(move || gate.wait_for_retry())
    };
    std::thread::sleep(Duration::from_millis(20));
    gate.stop();
    assert!(!waiting.join().unwrap(), "the start thread gives up when Fuyu quits");
    assert!(!gate.retry(), "no retry after quitting");
}

#[test]
fn the_development_host_script_is_the_one_in_the_repository() {
    assert!(host_script().is_file(), "{}", host_script().display());
}

#[test]
fn windows_from_the_release_build_and_the_dev_server_may_connect() {
    assert_eq!(window_origins(None), ["tauri://localhost", "http://tauri.localhost", "https://tauri.localhost"]);
    assert_eq!(window_origins(Some("http://localhost:1420/")).last().map(String::as_str), Some("http://localhost:1420"));
    let args = host_args("/data".into(), &host_files(None, true), &window_origins(Some("http://localhost:1420")), &HostMode::default());
    let text: Vec<String> = args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
    assert_eq!(text.iter().filter(|arg| *arg == "--origin").count(), 4);
    assert!(text.windows(2).any(|pair| pair == ["--origin", "http://localhost:1420"]));
    assert_eq!(text[0], "--disallow-code-generation-from-strings");
}

#[test]
fn a_release_host_does_not_accept_the_dev_server_origin() {
    let dev_url = Some("http://localhost:1420/");
    let release = host_origins(false, dev_url);
    assert_eq!(release, window_origins(None));
    let args = host_args("/data".into(), &host_files(None, true), &release, &HostMode::default());
    assert!(!args.iter().any(|arg| arg.to_string_lossy().contains("localhost:1420")), "{args:?}");
    assert_eq!(host_origins(true, dev_url).last().map(String::as_str), Some("http://localhost:1420"));
}

fn mode(development: bool, variable: Option<&str>) -> HostMode {
    HostMode { development, safe: safe_mode::choose(variable, false, 0).map(|safe| safe.mode), ..HostMode::default() }
}

fn args_for(mode: &HostMode) -> Vec<String> {
    host_args("/data".into(), &host_files(None, true), &[], mode).iter().map(|arg| arg.to_string_lossy().into_owned()).collect()
}

#[test]
fn a_development_host_hot_reloads_and_a_release_host_never_does() {
    let release = args_for(&mode(false, None));
    assert!(!release.iter().any(|arg| arg == "--dev" || arg == "--expose-internals" || arg == "--enable-source-maps"), "{release:?}");
    let development = args_for(&mode(true, None));
    let script_at = development.iter().position(|arg| arg.ends_with("main.mjs")).expect("script");
    assert_eq!(
        &development[..script_at],
        [
            "--disallow-code-generation-from-strings",
            "--max-semi-space-size=2",
            "--max-old-space-size=192",
            "--expose-internals",
            "--enable-source-maps",
        ],
        "Node flags come before the script"
    );
    assert!(development.iter().position(|arg| arg == "--dev") > Some(script_at), "--dev is the host's own flag, after the script");
}

#[test]
fn a_new_enough_node_records_plugin_access_with_permission_audit_before_the_script() {
    assert!(!args_for(&HostMode::default()).iter().any(|arg| arg.starts_with("--permission") || arg == "--allow-inspector"));
    let release_audited = args_for(&HostMode { audit: true, ..HostMode::default() });
    let script_at = release_audited.iter().position(|arg| arg.ends_with("main.mjs")).expect("script");
    assert_eq!(release_audited.iter().position(|arg| arg == "--permission-audit").map(|at| at < script_at), Some(true));
    assert!(
        !release_audited.iter().any(|arg| arg == "--allow-inspector"),
        "release hosts without active plugin debugging must not pass --allow-inspector: {release_audited:?}"
    );
    assert!(
        !release_audited.iter().any(|arg| arg == "--permission" || arg.starts_with("--allow-")),
        "audit only records in release mode, it must not enable enforcement or allow flags: {release_audited:?}"
    );

    let debug_audited = args_for(&HostMode { audit: true, inspect: true, ..HostMode::default() });
    let debug_script_at = debug_audited.iter().position(|arg| arg.ends_with("main.mjs")).expect("script");
    assert_eq!(debug_audited.iter().position(|arg| arg == "--permission-audit").map(|at| at < debug_script_at), Some(true));
    assert_eq!(debug_audited.iter().position(|arg| arg == "--allow-inspector").map(|at| at < debug_script_at), Some(true));
    assert!(
        !debug_audited.iter().any(|arg| arg == "--permission" || (arg.starts_with("--allow-") && arg != "--allow-inspector")),
        "audit with inspect keeps inspector attachable without switching on enforcement: {debug_audited:?}"
    );
}

#[test]
fn disable_sigusr1_is_passed_before_the_script_and_driven_by_node_version() {
    let hardened = args_for(&HostMode { disable_sigusr1: true, audit: true, ..HostMode::default() });
    let script_at = hardened.iter().position(|arg| arg.ends_with("main.mjs")).expect("script");
    assert_eq!(hardened.iter().position(|arg| arg == "--disable-sigusr1").map(|at| at < script_at), Some(true), "{hardened:?}");
    assert!(!hardened.iter().any(|arg| arg == "--allow-inspector"), "{hardened:?}");

    let dev_hardened = args_for(&HostMode { development: true, disable_sigusr1: true, audit: true, inspect: true, ..HostMode::default() });
    let dev_script_at = dev_hardened.iter().position(|arg| arg.ends_with("main.mjs")).expect("script");
    assert_eq!(dev_hardened.iter().position(|arg| arg == "--disable-sigusr1").map(|at| at < dev_script_at), Some(true), "{dev_hardened:?}");
    assert_eq!(dev_hardened.iter().position(|arg| arg == "--allow-inspector").map(|at| at < dev_script_at), Some(true), "{dev_hardened:?}");

    let dir = scratch("spec-sigusr1");
    let files = host_files(None, false);
    let build = |version: NodeVersion, development: bool| -> Vec<String> {
        let mut make = spec_for(PathBuf::from("node"), version, dir.clone(), files.clone(), Vec::new(), development);
        make(1).args.into_iter().map(|arg| arg.to_string_lossy().into_owned()).collect()
    };

    let release_26 = build(NodeVersion(26, 13, 1), false);
    let release_26_script = release_26.iter().position(|arg| arg.ends_with("main.mjs")).expect("script");
    assert!(release_26[..release_26_script].contains(&"--disable-sigusr1".to_owned()), "{release_26:?}");
    assert!(release_26[..release_26_script].contains(&"--permission-audit".to_owned()), "{release_26:?}");
    if std::env::var("FUYU_PLUGIN_INSPECT").ok().as_deref() != Some("1") {
        assert!(!release_26[..release_26_script].contains(&"--allow-inspector".to_owned()), "{release_26:?}");
    }

    let dev_26 = build(NodeVersion(26, 13, 1), true);
    let dev_26_script = dev_26.iter().position(|arg| arg.ends_with("main.mjs")).expect("script");
    assert!(dev_26[..dev_26_script].contains(&"--disable-sigusr1".to_owned()), "{dev_26:?}");
    assert!(dev_26[..dev_26_script].contains(&"--allow-inspector".to_owned()), "{dev_26:?}");

    let release_22 = build(NodeVersion(22, 15, 0), false);
    let release_22_script = release_22.iter().position(|arg| arg.ends_with("main.mjs")).expect("script");
    assert!(release_22[..release_22_script].contains(&"--disable-sigusr1".to_owned()), "{release_22:?}");
    assert!(!release_22[..release_22_script].contains(&"--permission-audit".to_owned()), "{release_22:?}");

    let release_23_6 = build(NodeVersion(23, 6, 0), false);
    assert!(!release_23_6.iter().any(|arg| arg == "--disable-sigusr1"), "{release_23_6:?}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn inspect_is_enabled_only_for_dev_builds_dev_plugins_or_explicit_switch() {
    let dir = scratch("inspect-gate");
    assert!(!inspect_enabled(false, None, &dir));
    assert!(!inspect_enabled(false, Some("0"), &dir));
    assert!(!inspect_enabled(false, Some("true"), &dir));
    assert!(inspect_enabled(true, None, &dir));
    assert!(inspect_enabled(false, Some("1"), &dir));

    std::fs::write(dir.join("plugins.yml"), "- id: \"@fuyu/weather\"\n  source: market\n# - id: \"@me/dev\"\n#   source: dev\n").unwrap();
    assert!(!builtins_file::has_dev_plugins(&std::fs::read_to_string(dir.join("plugins.yml")).unwrap()));
    assert!(!inspect_enabled(false, None, &dir));

    std::fs::write(dir.join("plugins.yml"), "- id: \"@me/dev\"\n  source: dev\n  disabled: true\n").unwrap();
    assert!(!inspect_enabled(false, None, &dir));

    std::fs::write(dir.join("plugins.yml"), "- id: \"@me/dev\"\n  source: dev\n  path: ../dev\n").unwrap();
    assert!(builtins_file::has_dev_plugins(&std::fs::read_to_string(dir.join("plugins.yml")).unwrap()));
    assert!(inspect_enabled(false, None, &dir));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn host_v8_memory_flags_clamp_overrides_and_disable_type_stripping_for_bundled_release() {
    assert_eq!(resolve_max_old_space_mb(None), 192);
    assert_eq!(resolve_max_old_space_mb(Some("invalid")), 192);
    assert_eq!(resolve_max_old_space_mb(Some("16")), 64);
    assert_eq!(resolve_max_old_space_mb(Some("512")), 512);
    assert_eq!(resolve_max_old_space_mb(Some("9999")), 2048);

    let bundled = HostFiles { script: PathBuf::from("/res/plugins-v3/host/main.mjs"), builtins: PathBuf::from("/res/plugins-v3/builtins"), bundled: true };
    let release: Vec<String> = host_args(
        "/data".into(),
        &bundled,
        &[],
        &HostMode { max_old_space_mb: Some(256), ..HostMode::default() },
    )
    .iter()
    .map(|arg| arg.to_string_lossy().into_owned())
    .collect();
    let script_at = release.iter().position(|arg| arg.ends_with("main.mjs")).expect("script");
    assert_eq!(
        &release[..script_at],
        [
            "--disallow-code-generation-from-strings",
            "--max-semi-space-size=2",
            "--max-old-space-size=256",
            "--no-experimental-strip-types",
        ]
    );

    let dev_source = args_for(&mode(true, None));
    assert!(!dev_source.iter().any(|arg| arg == "--no-experimental-strip-types"));
}

#[test]
fn safe_mode_is_passed_on_only_when_it_names_a_known_mode() {
    assert!(args_for(&mode(true, Some("third-party"))).windows(2).any(|pair| pair == ["--safe", "third-party"]));
    assert!(args_for(&mode(true, Some("foundation"))).windows(2).any(|pair| pair == ["--safe", "foundation"]));
    assert!(args_for(&mode(true, Some(" minimal "))).windows(2).any(|pair| pair == ["--safe", "minimal"]));
    for odd in ["", "everything", "1"] {
        assert!(!args_for(&mode(true, Some(odd))).iter().any(|arg| arg == "--safe"), "{odd}");
    }
}

#[test]
fn the_bisect_list_goes_to_the_host_as_one_flag_per_plugin_after_the_script() {
    assert!(!args_for(&HostMode::default()).iter().any(|arg| arg.starts_with("--bisect")));
    let args = args_for(&HostMode { bisect: vec!["one".into(), "-dash".into()], ..HostMode::default() });
    let flags: Vec<&String> = args.iter().filter(|arg| arg.starts_with("--bisect")).collect();
    assert_eq!(flags, ["--bisect=one", "--bisect=-dash"], "the id rides in the same argument, so one starting with a dash is not read as a flag");
    assert!(args.iter().position(|arg| arg == "--bisect=one") > args.iter().position(|arg| arg.ends_with("main.mjs")));
}

#[test]
fn the_host_gets_the_built_in_plugin_list_and_the_app_version() {
    let args = args_for(&HostMode::default());
    let builtins = args.windows(2).find(|pair| pair[0] == "--builtins").map(|pair| std::path::PathBuf::from(&pair[1])).expect("--builtins is passed");
    assert!(builtins.join("builtins.json").is_file(), "{}", builtins.display());
    assert!(args.windows(2).any(|pair| pair == ["--app-version", env!("CARGO_PKG_VERSION")]), "{args:?}");
    assert!(args.iter().position(|arg| arg == "--app-version") > args.iter().position(|arg| arg.ends_with("main.mjs")), "--app-version is the host's own flag, after the script");
}

#[test]
fn the_host_receives_the_locale_flag() {
    let args = args_for(&HostMode { locale: Some("en".into()), ..HostMode::default() });
    assert!(args.windows(2).any(|pair| pair == ["--locale", "en"]), "{args:?}");
    assert!(args.iter().position(|arg| arg == "--locale") > args.iter().position(|arg| arg.ends_with("main.mjs")));
}

#[test]
fn a_release_build_runs_the_bundled_host_and_falls_back_to_the_repository() {
    let resources = scratch("bundled-resources");
    let repository = host_files(None, false);
    assert_eq!(repository.script, host_script());
    assert_eq!(host_files(Some(&resources), false), repository, "no bundled host: the repository's");
    std::fs::create_dir_all(resources.join("plugins-v3/host")).unwrap();
    std::fs::write(resources.join("plugins-v3/host/main.mjs"), "").unwrap();
    let bundled = host_files(Some(&resources), false);
    assert_eq!(bundled.script, resources.join("plugins-v3/host/main.mjs"));
    assert_eq!(bundled.builtins, resources.join("plugins-v3/builtins"), "the built bundle, never the TypeScript sources");
    assert_eq!(host_files(Some(&resources), true), repository, "a development build keeps hot reloading the sources");
    let args = host_args("/data".into(), &bundled, &[], &HostMode::default());
    assert!(args.windows(2).any(|pair| pair[0] == "--builtins" && std::path::Path::new(&pair[1]) == resources.join("plugins-v3/builtins")));
    let _ = std::fs::remove_dir_all(&resources);
}

fn wait_for(states: &mpsc::Receiver<HostState>, ready: bool) -> HostState {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let state = states.recv_timeout(deadline.saturating_duration_since(Instant::now())).expect("the host's state did not change in time");
        match (&state, ready) {
            (HostState::Ready { .. }, true) | (HostState::Down { .. }, false) => return state,
            _ => {}
        }
    }
}

#[test]
#[ignore = "needs `pnpm install` and Node 22.15 or newer; run with `cargo test -- --ignored plugin_kernel`"]
fn the_real_host_starts_under_the_supervisor_reports_its_plugins_and_comes_back_after_a_crash() {
    let node = find_node(&NodeSearch::from_env(), MINIMUM_NODE).expect("Node 22.15 or newer");
    let dir = std::env::temp_dir().join(format!("fuyu-plugin-kernel-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("hello.mjs"), "export const name = \"hello\";\nexport function apply(ctx) {\n  ctx.effect(() => {\n    const timer = setInterval(() => {}, 1000);\n    return () => clearInterval(timer);\n  });\n}\n").unwrap();
    std::fs::create_dir_all(dir.join("builtins/asks")).unwrap();
    std::fs::write(dir.join("builtins/builtins.json"), r#"{ "format": 1, "plugins": [{ "id": "asks", "kind": "essential", "root": "asks", "host": "host.mjs" }] }"#).unwrap();
    std::fs::write(dir.join("builtins/asks/host.mjs"), "import { writeFileSync } from \"node:fs\";\nexport const name = \"asks\";\nexport async function apply(ctx) {\n  const version = await ctx.rust.call(\"app.version\");\n  const echo = await ctx.rust.call(\"app.echo\", { value: [1] });\n  const platform = await ctx.rust.call(\"app.platformSupport\");\n  const missing = await ctx.rust.call(\"app.nope\").catch((error) => error.code);\n  writeFileSync(new URL(\"../../asked.json\", import.meta.url), JSON.stringify({ version, echo, missing, platform: platform.os }));\n}\n").unwrap();
    std::fs::write(dir.join("pokes.mjs"), "import { writeFileSync } from \"node:fs\";\nexport const name = \"pokes\";\nexport async function apply(ctx) {\n  const code = await ctx.rust.call(\"app.version\").then(() => \"answered\", (error) => error.code);\n  writeFileSync(new URL(\"./poked.json\", import.meta.url), JSON.stringify({ code }));\n}\n").unwrap();
    std::fs::write(dir.join("plugins.yml"), "- id: hello\n  name: ./hello.mjs\n- id: pokes\n  name: ./pokes.mjs\n").unwrap();
    let spec = HostSpec {
        program: node.path,
        args: vec!["--disallow-code-generation-from-strings".into(), host_script().into(), "--dir".into(), dir.clone().into(), "--builtins".into(), dir.join("builtins").into()],
        env: Vec::new(),
        current_dir: None,
    };
    let (tx, states) = mpsc::channel();
    let tx = Mutex::new(tx);
    let serve = std::sync::Arc::new(super::methods::registered().unwrap());
    let timing = Timing { ping_every: Duration::from_millis(200), ..Timing::default() };
    let supervisor = Supervisor::start_serving(move |_| spec.clone(), containment::shared(), timing, Some(serve), move |event| {
        if let Event::State(state) = event {
            let _ = tx.lock().map(|tx| tx.send(state));
        }
    })
    .unwrap();

    let HostState::Ready { pid, ready, .. } = wait_for(&states, true) else { unreachable!() };
    assert_eq!(ready["protocol"], 2);
    let hello = ready["plugins"].as_array().and_then(|plugins| plugins.iter().find(|plugin| plugin["id"] == "hello")).cloned().unwrap_or_default();
    assert_eq!(hello["state"], "running", "{ready}");
    assert!(ready["windows"]["port"].as_u64().is_some_and(|port| port > 0));
    assert_eq!(ready["windows"]["token"].as_str().map(str::len), Some(64));
    let status = supervisor.call("status", Value::Null, Duration::from_secs(5)).unwrap();
    assert!(status.as_array().is_some_and(|plugins| plugins.iter().any(|plugin| plugin["id"] == "hello" && plugin["state"] == "running")), "{status}");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !(dir.join("asked.json").exists() && dir.join("poked.json").exists()) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let asked: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("asked.json")).unwrap()).unwrap();
    assert_eq!(asked, serde_json::json!({ "version": { "version": env!("CARGO_PKG_VERSION"), "platform": std::env::consts::OS }, "echo": { "echo": [1] }, "missing": "no-method", "platform": if cfg!(target_os = "macos") { "macos" } else { "windows" } }));
    let poked: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("poked.json")).unwrap()).unwrap();
    assert_eq!(poked, serde_json::json!({ "code": "forbidden" }));

    let killed = Instant::now();
    #[cfg(unix)]
    let _ = std::process::Command::new("kill").args(["-9", &pid.to_string()]).status();
    #[cfg(windows)]
    let _ = std::process::Command::new("taskkill").args(["/F", "/PID", &pid.to_string()]).status();
    wait_for(&states, false);
    let HostState::Ready { pid: again, .. } = wait_for(&states, true) else { unreachable!() };
    assert_ne!(pid, again);
    assert!(killed.elapsed() < Duration::from_secs(10), "back after {:?}", killed.elapsed());

    supervisor.stop();
    assert_eq!(supervisor.state(), HostState::Stopped);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "needs `pnpm install` and Node 22.15 or newer; run with `cargo test -- --ignored plugin_kernel`"]
fn the_real_host_takes_the_bisect_list_from_its_flags_then_from_rust() {
    let node = find_node(&NodeSearch::from_env(), MINIMUM_NODE).expect("Node 22.15 or newer");
    let dir = std::env::temp_dir().join(format!("fuyu-plugin-kernel-bisect-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("builtins/inside")).unwrap();
    let plain = "export const name = \"plain\";\nexport function apply() {}\n";
    std::fs::write(dir.join("plain.mjs"), plain).unwrap();
    std::fs::write(dir.join("builtins/inside/plain.mjs"), plain).unwrap();
    std::fs::write(dir.join("builtins/builtins.json"), r#"{ "format": 1, "plugins": [{ "id": "inside", "kind": "builtin", "root": "inside", "host": "plain.mjs" }] }"#).unwrap();
    std::fs::write(dir.join("plugins.yml"), "- id: one\n  name: ./plain.mjs\n- id: two\n  name: ./plain.mjs\n").unwrap();
    let step = |off: &[&str]| bisect::Bisect { suspects: vec!["one".into(), "two".into()], off: off.iter().map(|id| (*id).to_owned()).collect(), step: 1, started_at: 1 };
    bisect::write(&dir, &step(&["one", "inside"])).unwrap();
    let files = HostFiles { script: host_script(), builtins: dir.join("builtins"), bundled: false };
    let args = host_args(dir.clone(), &files, &[], &HostMode { bisect: bisect::off(&dir), ..HostMode::default() });
    let spec = HostSpec { program: node.path, args, env: Vec::new(), current_dir: None };
    let (tx, states) = mpsc::channel();
    let tx = Mutex::new(tx);
    let supervisor = Supervisor::start(spec, containment::shared(), Timing::default(), move |event| {
        if let Event::State(state) = event {
            let _ = tx.lock().map(|tx| tx.send(state));
        }
    })
    .unwrap();
    let states_of = |plugins: &Value| plugins.as_array().unwrap().iter().map(|plugin| (plugin["id"].as_str().unwrap().to_owned(), plugin["state"].as_str().unwrap().to_owned())).collect::<std::collections::BTreeMap<_, _>>();
    let HostState::Ready { ready, .. } = wait_for(&states, true) else { unreachable!() };
    let started = states_of(&ready["plugins"]);
    assert_eq!((started["one"].as_str(), started["two"].as_str(), started["inside"].as_str()), ("bisect", "running", "running"), "{ready}");

    let send = |params| supervisor.call(bisect::METHOD, params, Duration::from_secs(5)).map(Some);
    assert!(bisect::apply(&dir, Some(&step(&["two"])), send).unwrap().now);
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut now = states_of(&supervisor.call("status", Value::Null, Duration::from_secs(5)).unwrap());
    while now["one"] != "running" && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        now = states_of(&supervisor.call("status", Value::Null, Duration::from_secs(5)).unwrap());
    }
    assert_eq!((now["one"].as_str(), now["two"].as_str()), ("running", "bisect"));
    let refused = bisect::apply(&dir, Some(&step(&["inside"])), send).unwrap_err();
    assert!(refused.contains("inside is builtin"), "{refused}");
    assert_eq!(bisect::off(&dir), ["two"], "a refused step leaves the file as it was");

    supervisor.stop();
    let _ = std::fs::remove_dir_all(dir);
}

mod protocol_and_command {
    use std::sync::{mpsc, Arc, Mutex};

    use plugin_base::{find_node, Event, HostSpec, HostState, NodeSearch, Supervisor, Timing, MINIMUM_NODE};
    use serde_json::json;

    use super::super::{connection_from, connection_now, containment, host_script, window_ipc::window_connection, HostConnection};
    use super::wait_for;

    #[test]
    #[ignore = "needs `pnpm install` and Node 22.15 or newer; run with `cargo test -- --ignored plugin_kernel`"]
    fn each_window_gets_the_token_the_real_host_accepts_for_it_also_after_a_restart() {
        let node = find_node(&NodeSearch::from_env(), MINIMUM_NODE).expect("Node 22.15 or newer");
        let dir = std::env::temp_dir().join(format!("fuyu-plugin-kernel-tokens-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("demo.mjs"), "export const name = \"demo\";\nexport function apply() {}\n").unwrap();
        std::fs::write(dir.join("plugins.yml"), "- id: demo\n  name: ./demo.mjs\n").unwrap();
        let args = vec![host_script().into(), "--dir".into(), dir.clone().into()];
        let spec = HostSpec { program: node.path, args, env: Vec::new(), current_dir: None };
        let (tx, states) = mpsc::channel();
        let tx = Mutex::new(tx);
        let supervisor = Supervisor::start(spec, containment::shared(), Timing::default(), move |event| {
            if let Event::State(state) = event {
                let _ = tx.lock().map(|tx| tx.send(state));
            }
        })
        .unwrap();
        let supervisor = Arc::new(supervisor);
        let slot = Mutex::new(Some(Arc::clone(&supervisor)));
        let owner = |label: &str| match label {
            "plugin-window-1" => Some(("demo".to_owned(), "panel".to_owned())),
            "plugin-window-2" => Some(("gone".to_owned(), "panel".to_owned())),
            _ => None,
        };
        let ask = |label: &str| {
            let running = slot.lock().unwrap().clone();
            tauri::async_runtime::block_on(window_connection(label.to_owned(), connection_now(true, Some(&slot)), running, owner))
        };
        let labels = ["main", "plugin-window-1", "desktop-widgets-0"];
        let mut seen = Vec::new();
        for round in 0..2 {
            let HostState::Ready { ready, .. } = wait_for(&states, true) else { unreachable!() };
            let main = ready["windows"]["token"].as_str().map(str::to_owned);
            let given = labels.map(&ask);
            assert_eq!(given[0].token, main);
            for (label, connection) in labels.iter().zip(&given) {
                assert_eq!(connection.port, ready["windows"]["port"].as_u64(), "{label}");
                assert_eq!(connection.token.as_deref().map(str::len), Some(64), "{label}");
                assert_eq!(connection.token, ask(label).token, "{label} keeps its token when it connects again");
            }
            for label in ["plugin-window-2", "plugin-window-3", "tray-menu"] {
                assert_eq!(ask(label), HostConnection { token: None, safe_mode: None, node: None, ..given[0].clone() }, "{label}");
            }
            seen.extend(given.into_iter().filter_map(|connection| connection.token));
            if round == 0 {
                supervisor.restart();
            }
        }
        let different = seen.iter().collect::<std::collections::BTreeSet<_>>();
        assert_eq!(different.len(), labels.len() * 2, "no two windows share a token and a restarted host gives new ones");

        supervisor.stop();
        let stopped = ask("plugin-window-1");
        assert_eq!((stopped.enabled, stopped.port, stopped.token), (true, None, None));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_window_learns_the_port_and_token_only_once_the_host_is_ready() {
        assert!(!connection_from(false, None).enabled);
        let preparing = connection_from(true, None);
        assert!(preparing.enabled && preparing.port.is_none(), "Node is still being found or downloaded");
        let starting = connection_from(true, Some(&HostState::Starting { generation: 1 }));
        assert!(starting.enabled && starting.port.is_none() && starting.token.is_none());
        let ready = connection_from(true, Some(&HostState::Ready { generation: 3, pid: 9, ready: json!({ "windows": { "port": 51234, "token": "abc" } }) }));
        assert_eq!((ready.port, ready.token.as_deref(), ready.generation), (Some(51234), Some("abc"), Some(3)));
    }

    #[test]
    fn a_window_that_asks_before_the_kernel_is_set_up_is_told_to_wait_not_that_it_is_off() {
        let early = connection_now(true, None);
        assert!(early.enabled && early.port.is_none(), "the island window can load before setup reaches the plugin kernel");
        assert!(!connection_now(false, None).enabled);
        let empty = Mutex::new(None);
        assert!(connection_now(true, Some(&empty)).enabled);
    }
}

#[test]
fn the_plugin_page_gets_the_hosts_private_memory_only_while_it_runs() {
    assert_eq!(memory_of(None, |_| Some(1)), None);
    assert_eq!(memory_of(Some(7), |_| None), None);
    let memory = memory_of(Some(7), |pid| Some(u64::from(pid) * 1024)).map(|memory| serde_json::to_value(memory).unwrap_or_default());
    assert_eq!(memory, Some(serde_json::json!({ "pid": 7, "bytes": 7168, "measure": MEMORY_MEASURE })));
    assert_eq!(MEMORY_MEASURE, if cfg!(windows) { "private-working-set" } else { "phys-footprint" });
    assert!(crate::platform::private_memory::private_bytes(std::process::id()).is_some());
}

#[test]
fn safe_mode_comes_from_the_variable_then_repeated_failures_then_shift() {
    let pick = |variable, shift, failures| safe_mode::choose(variable, shift, failures).map(|safe| (safe.mode, safe.cause));
    assert_eq!(pick(None, false, 0), None);
    assert_eq!(pick(None, false, 1), None);
    assert_eq!(pick(None, true, 0), Some(("third-party".into(), Cause::Shift)));
    assert_eq!(pick(None, false, 2), Some(("third-party".into(), Cause::Failures)));
    assert_eq!(pick(None, true, 3), Some(("foundation".into(), Cause::Failures)));
    assert_eq!(pick(None, true, 4), Some(("minimal".into(), Cause::Failures)));
    assert_eq!(pick(Some("minimal"), true, 9), Some(("minimal".into(), Cause::Variable)));
    assert_eq!(pick(Some("foundation"), false, 1), Some(("foundation".into(), Cause::Variable)));
    assert_eq!(pick(Some("third-party"), false, 9), Some(("third-party".into(), Cause::Variable)));
    assert_eq!(pick(Some("bogus"), false, 2), Some(("third-party".into(), Cause::Failures)));
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-safe-mode-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn two_starts_that_fail_early_put_the_next_start_in_safe_mode_and_the_count_survives_a_relaunch() {
    let dir = scratch("count");
    let mut tracker = Tracker::new(Some(&dir), None, false);
    assert_eq!(tracker.starting(1), None);
    tracker.went_down_after(1, Some(Duration::from_secs(3)));
    assert_eq!(tracker.starting(2), None);
    tracker.went_down_after(2, Some(Duration::from_secs(59)));
    let safe = tracker.starting(3).unwrap();
    assert_eq!((safe.mode.as_str(), safe.cause, safe.failures), ("third-party", Cause::Failures, 2));
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join(safe_mode::FILE)).unwrap()).unwrap();
    assert_eq!(saved["failures"], 2);
    assert!(saved["updatedAt"].as_u64().unwrap() > 0);

    let mut relaunched = Tracker::new(Some(&dir), None, false);
    assert_eq!(relaunched.starting(1).map(|safe| safe.failures), Some(2), "a new run picks the count up from the file");
    relaunched.went_down_after(1, Some(Duration::from_secs(1)));
    relaunched.went_down_after(2, Some(Duration::from_secs(1)));
    assert_eq!(relaunched.starting(3).map(|safe| safe.mode), Some("minimal".into()), "still failing in safe mode goes down to the minimal set");
    relaunched.went_down_after(3, Some(Duration::from_secs(61)));
    assert_eq!(relaunched.starting(4), None, "a start that ran a full minute clears the count");
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join(safe_mode::FILE)).unwrap()).unwrap();
    assert_eq!(saved["failures"], 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_down_for_a_start_that_is_not_the_current_one_is_not_counted() {
    let mut tracker = Tracker::new(None, None, false);
    tracker.starting(5);
    tracker.went_down(4, "the plugin host exited (exit status: 1)");
    tracker.went_down(5, "the plugin host exited (exit status: 1)");
    tracker.went_down(5, "the plugin host exited (exit status: 1)");
    assert_eq!(tracker.starting(6), None, "only the first down of start 5 counts, and one failure is not enough");
}

#[test]
fn shift_holds_only_this_run_and_leaving_safe_mode_clears_shift_and_failures_but_not_the_variable() {
    let dir = scratch("leave");
    let mut held = Tracker::new(Some(&dir), None, true);
    assert_eq!(held.starting(1).map(|safe| safe.cause), Some(Cause::Shift));
    assert!(!dir.join(safe_mode::FILE).exists(), "holding Shift is not written down");
    assert!(held.leave());
    held.went_down(1, "asked to restart");
    assert_eq!(held.starting(2), None, "the restart after leaving is a normal start and its down is not a failure");
    assert_eq!(Tracker::new(Some(&dir), None, false).starting(1), None, "the next launch without Shift is normal");

    let mut failing = Tracker::new(Some(&dir), None, false);
    failing.starting(1);
    failing.went_down_after(1, Some(Duration::from_secs(1)));
    failing.starting(2);
    failing.went_down_after(2, Some(Duration::from_secs(1)));
    assert!(failing.starting(3).is_some());
    assert!(failing.leave());
    assert_eq!(failing.starting(4), None);
    assert_eq!(Tracker::new(Some(&dir), None, false).starting(1), None, "leaving clears the saved count too");

    let mut variable = Tracker::new(Some(&dir), Some("third-party".into()), false);
    assert_eq!(variable.starting(1).map(|safe| safe.cause), Some(Cause::Variable));
    assert!(!variable.leave(), "safe mode from the variable stays until the variable is removed");
    assert!(variable.starting(2).is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn safe_mode_after_failures_is_left_on_its_own_a_few_times_with_longer_waits() {
    let mut tracker = Tracker::new(None, None, false);
    let mut generation = 0;
    for wait in safe_mode::RETRY_AFTER {
        for _ in 0..4 {
            generation += 1;
            tracker.starting(generation);
            tracker.went_down_after(generation, Some(Duration::from_secs(1)));
        }
        generation += 1;
        assert_eq!(tracker.starting(generation).map(|safe| safe.mode), Some("minimal".into()));
        assert_eq!(tracker.retry_after(generation - 1), None, "an earlier start does not speak for this one");
        assert_eq!(tracker.retry_after(generation), Some(wait));
        assert!(tracker.retry(generation));
        assert!(!tracker.retry(generation), "one start is left once");
        tracker.went_down(generation, "asked to restart");
        assert_eq!(tracker.starting(generation + 1), None, "the restart brings every plugin back");
    }
    for _ in 0..4 {
        generation += 1;
        tracker.starting(generation);
        tracker.went_down_after(generation, Some(Duration::from_secs(1)));
    }
    tracker.starting(generation + 1);
    assert_eq!(tracker.retry_after(generation + 1), None, "a host that keeps failing stays in safe mode");

    let mut shift = Tracker::new(None, None, true);
    shift.starting(1);
    assert_eq!(shift.retry_after(1), None, "safe mode the user asked for stays");
    let mut variable = Tracker::new(None, Some("minimal".into()), false);
    variable.starting(1);
    assert_eq!(variable.retry_after(1), None);
}

#[test]
fn restarts_that_were_asked_for_and_heartbeats_missed_across_sleep_are_not_failures() {
    let second = Duration::from_secs(1);
    assert!(safe_mode::counts_as_failure("the plugin host exited (exit status: 1)", 3 * second, 3 * second));
    assert!(safe_mode::counts_as_failure("the plugin host was not ready in 60000 ms", 59 * second, 59 * second));
    assert!(safe_mode::counts_as_failure("the plugin host did not answer a heartbeat in 2000 ms", 10 * second, 11 * second), "a host that hangs while the computer is awake counts");
    assert!(!safe_mode::counts_as_failure("asked to restart", second, second), "restarting from the plugin page is not a failure");
    assert!(!safe_mode::counts_as_failure("the plugin host did not answer a heartbeat in 2000 ms", 10 * second, 40 * second), "the wall clock ran ahead of the monotonic one: the computer slept, so the missed heartbeat does not count");
    assert!(!safe_mode::counts_as_failure("the plugin host did not answer a heartbeat in 2000 ms", 70 * second, 70 * second), "a host that ran a full minute is healthy however it went down");
    assert!(safe_mode::counts_as_failure("the plugin host was not ready in 60 s [host CPU 0 ms in 60.0 s, slowdown up to 1.0x]", 61 * second, 61 * second), "a host that was never ready did not run healthily for that minute");
    let overloaded = format!("the plugin host was not ready in 300 s; {} [host CPU 31 ms in 300.0 s, slowdown up to 20.0x]", plugin_base::patience::OVERLOADED);
    assert!(!safe_mode::counts_as_failure(&overloaded, 10 * second, 10 * second), "a machine too busy to run the host says nothing about the plugins");

    let mut tracker = Tracker::new(None, None, false);
    for generation in 1..=3 {
        tracker.starting(generation);
        tracker.went_down(generation, "asked to restart");
    }
    assert_eq!(tracker.starting(4), None, "restarts on request never add up to safe mode");
    tracker.went_down(4, "the plugin host exited (exit status: 1)");
    tracker.starting(5);
    tracker.went_down(5, "the plugin host exited (exit status: 1)");
    assert_eq!(tracker.starting(6).map(|safe| safe.cause), Some(Cause::Failures));
}

const GENERATED: &str = "../../../packages/plugin-services/src/generated";

#[test]
fn the_apps_own_rust_methods_are_registered_once() {
    let serve = super::methods::registered().unwrap();
    for name in [
        "app.echo",
        "app.platformSupport",
        "app.version",
        "pluginKernel.syncHotkeys",
        "pluginKernel.windowClaim",
        "pluginKernel.windowControl",
        "pluginKernel.windowList",
        "pluginKernel.windowOpen",
    ] {
        assert!(serve.names().contains(&name), "{name} is missing from {:?}", serve.names());
    }
}

#[test]
fn the_generated_typescript_for_rust_methods_is_up_to_date() {
    let (declarations, list) = plugin_base::ts::typescript(&plugin_base::ts::described());
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(GENERATED);
    let files = [("rust.d.mts", declarations), ("rust.mjs", list)];
    if std::env::var("FUYU_WRITE_RUST_TYPES").as_deref() == Ok("1") {
        std::fs::create_dir_all(&dir).unwrap();
        for (name, text) in &files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        return;
    }
    for (name, text) in &files {
        let written = std::fs::read_to_string(dir.join(name)).unwrap_or_default().replace("\r\n", "\n");
        assert!(&written == text, "packages/plugin-services/src/generated/{name} is out of date; run pnpm gen:rust-types\n--- expected ---\n{text}");
    }
}

#[test]
fn the_timers_hear_when_the_plugin_host_goes_away_and_comes_back() {
    use fuyu_kernel::timer::standby::StandbyTimer;

    let service = &crate::timer::background::timers().service;
    let due_at = chrono::Utc::now().timestamp_millis() + 1000;
    service.countdown_plugin_checked_in(vec![StandbyTimer { id: "wiring".into(), duration_ms: 60_000, due_at }], &[]);
    assert_eq!(service.standby_rings_in(), None);

    track(&Event::State(HostState::Down { generation: 1, reason: "asked to restart".into(), retry_in: Duration::ZERO }));
    let away = service.standby_rings_in().expect("the kernel stands in once the host is down");
    assert!(away > Duration::from_secs(10), "{away:?}");
    track(&Event::State(HostState::Ready { generation: 2, pid: 1, ready: Value::Null }));
    let ready = service.standby_rings_in().expect("the timer plugin has not reported yet");
    assert!(ready < Duration::from_secs(5), "{ready:?}");

    service.countdown_plugin_checked_in(Vec::new(), &[]);
    assert_eq!(service.standby_rings_in(), None);
}
