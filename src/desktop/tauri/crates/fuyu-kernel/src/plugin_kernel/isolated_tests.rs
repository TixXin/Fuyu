use std::path::PathBuf;

use plugin_base::NodeVersion;

use super::{args_for_isolated, classify_down_kind, StartHistories};
use crate::plugin_kernel::restricted::{HostFiles, Launch};

fn root_path(unix: &str, win: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(win)
    } else {
        PathBuf::from(unix)
    }
}

fn launch() -> Launch {
    let app = root_path("/app/plugins-v3", r"C:\app\plugins-v3");
    Launch {
        node: root_path("/node/bin/node", r"C:\node\node.exe"),
        version: NodeVersion(26, 13, 1),
        dir: root_path("/home/me/.fuyu/plugins-v3", r"C:\home\me\.fuyu\plugins-v3"),
        files: HostFiles {
            script: app.join("host").join("main.mjs"),
            builtins: app.join("builtins"),
            bundled: true,
        },
        env: Vec::new(),
    }
}

fn text(args: &[std::ffi::OsString]) -> Vec<String> {
    args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect()
}

#[test]
fn isolated_process_args_pin_tier_process_single_plugin_and_heap_limit() {
    let all = text(&args_for_isolated(&launch(), "@ann/heavy", "zh-CN", "0.3.17").expect("valid isolated args"));
    let script_at = all.iter().position(|arg| arg.ends_with("main.mjs")).expect("script");
    let node = &all[..script_at];
    assert!(node.contains(&"--disallow-code-generation-from-strings".to_owned()));
    assert!(node.contains(&"--max-semi-space-size=2".to_owned()));
    assert!(node.contains(&"--max-old-space-size=192".to_owned()));
    assert!(node.contains(&"--disable-sigusr1".to_owned()));
    assert!(node.contains(&"--permission-audit".to_owned()));
    assert!(node.contains(&"--no-experimental-strip-types".to_owned()));
    assert!(!node.iter().any(|arg| arg == "--allow-inspector" || arg == "--permission"), "{node:?}");
    let host = &all[script_at..];
    assert!(host.windows(2).any(|pair| pair == ["--tier", "process"]));
    assert!(host.windows(2).any(|pair| pair == ["--plugin", "@ann/heavy"]));
    assert!(host.contains(&"--peer-rpc".to_owned()));
    assert!(!all.iter().any(|arg| arg.contains("peer-token")), "token passes in env only");
}

#[test]
fn args_for_isolated_rejects_bad_plugin_ids_and_relative_dirs() {
    let base = launch();
    for bad in ["", "../evil", "@ann/..", "@ann/heavy~1", "@ann/heavy.", "@a/b/c", "a\\b"] {
        assert!(args_for_isolated(&base, bad, "en", "0.3.17").is_err(), "{bad:?} must fail closed");
    }
    let mut relative = base.clone();
    relative.dir = PathBuf::from("relative/plugins-v3");
    assert!(args_for_isolated(&relative, "@ann/heavy", "en", "0.3.17").is_err());
    let mut empty = base;
    empty.dir = PathBuf::new();
    assert!(args_for_isolated(&empty, "@ann/heavy", "en", "0.3.17").is_err());
}

#[test]
fn isolated_process_gates_debug_hardening_flags_by_node_version() {
    let args_for = |version: NodeVersion| {
        let mut custom = launch();
        custom.version = version;
        let all = text(&args_for_isolated(&custom, "@ann/heavy", "en", "0.3.17").expect("valid isolated args"));
        let script_at = all.iter().position(|arg| arg.ends_with("main.mjs")).expect("script");
        all[..script_at].to_vec()
    };

    let v22 = args_for(NodeVersion(22, 15, 0));
    assert!(v22.contains(&"--disable-sigusr1".to_owned()) && !v22.contains(&"--permission-audit".to_owned()), "{v22:?}");

    let v23_6 = args_for(NodeVersion(23, 6, 0));
    assert!(!v23_6.contains(&"--disable-sigusr1".to_owned()) && !v23_6.contains(&"--permission-audit".to_owned()), "{v23_6:?}");

    let v26_8 = args_for(NodeVersion(26, 8, 2));
    assert!(v26_8.contains(&"--disable-sigusr1".to_owned()) && !v26_8.contains(&"--permission-audit".to_owned()), "{v26_8:?}");

    let v26_13 = args_for(NodeVersion(26, 13, 1));
    assert!(v26_13.contains(&"--disable-sigusr1".to_owned()) && v26_13.contains(&"--permission-audit".to_owned()), "{v26_13:?}");
    assert!(!v26_13.contains(&"--allow-inspector".to_owned()), "{v26_13:?}");
}

#[test]
fn classify_down_kind_distinguishes_hang_oom_and_crash() {
    assert_eq!(
        classify_down_kind("the plugin host did not answer 3 heartbeats in a row (3000 ms each)", ""),
        "hang"
    );
    assert_eq!(
        classify_down_kind("the plugin host exited (exit code: 134)", "FATAL ERROR: Reached heap limit Allocation failed - JavaScript heap out of memory"),
        "oom"
    );
    assert_eq!(
        classify_down_kind("the plugin host exited (exit code: 1)", "Error: boom"),
        "crash"
    );
    assert_eq!(
        classify_down_kind("the plugin host did not answer 24 heartbeats in a row (3000 ms each); the machine was too busy to run it [host CPU 60 ms in 120.0 s, slowdown up to 20.0x]", ""),
        "overloaded",
        "a plugin that never got the CPU is not a plugin that hangs"
    );
}

#[test]
fn hung_starts_are_remembered_per_plugin_until_it_starts_or_changes_version() {
    let mut histories = StartHistories::new();
    let mut hang = |plugin: &str, version: &str| histories.of(plugin, Some(version)).hung_again(Some("kernel"));
    assert_eq!([hang("@a/x", "1.0.0"), hang("@a/x", "1.0.0"), hang("@b/y", "1.0.0"), hang("@a/x", "1.0.0")], [false, false, false, true]);
    assert_eq!([hang("@a/x", "1.0.1"), hang("@a/x", "1.0.1")], [false, false]);
    histories.of("@a/x", Some("1.0.1")).ready();
    assert!(!histories.of("@a/x", Some("1.0.1")).hung_again(Some("kernel")));
}
