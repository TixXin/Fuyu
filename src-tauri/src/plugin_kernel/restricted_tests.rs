use std::path::PathBuf;

use plugin_base::NodeVersion;
use serde_json::json;

use super::{args, builtins_file, ids_in, Launch};
use crate::plugin_kernel::HostFiles;

fn launch(version: NodeVersion) -> Launch {
    Launch {
        node: PathBuf::from("/node/bin/node"),
        version,
        dir: PathBuf::from("/home/me/.fuyu/plugins-v3"),
        files: HostFiles { script: PathBuf::from("/app/plugins-v3/host/main.mjs"), builtins: PathBuf::from("/app/plugins-v3/builtins"), bundled: true },
        env: Vec::new(),
    }
}

fn text(args: &[std::ffi::OsString]) -> Vec<String> {
    args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect()
}

#[test]
fn the_restricted_host_may_read_only_its_plugins_folders_and_write_only_their_data() {
    let ids = vec!["@ann/hand".to_owned()];
    let all = text(&args(&launch(NodeVersion(26, 13, 1)), &ids, 4321, "zh-CN"));
    let script_at = all.iter().position(|arg| arg.ends_with("main.mjs")).expect("script");
    let node = &all[..script_at];
    let dir = PathBuf::from("/home/me/.fuyu/plugins-v3");
    let read = |path: PathBuf| format!("--allow-fs-read={}", path.display());
    let write = |path: PathBuf| format!("--allow-fs-write={}", path.display());
    assert!(node.contains(&"--permission".to_owned()), "{node:?}");
    assert!(node.contains(&read(PathBuf::from("/app/plugins-v3"))), "the host reads its own code: {node:?}");
    assert!(node.contains(&read(dir.join("plugins.yml"))));
    assert!(node.contains(&read(dir.join("packages").join("@ann").join("hand"))));
    assert!(node.contains(&write(dir.join("data").join("@ann").join("hand"))));
    assert!(node.contains(&read(PathBuf::from("/home/me").join("package.json"))), "the loader looks for package.json up the tree");
    assert!(node.contains(&"--allow-net".to_owned()));
    let writes: Vec<&String> = node.iter().filter(|arg| arg.starts_with("--allow-fs-write=")).collect();
    assert_eq!(writes, [&write(dir.join("data").join("@ann").join("hand"))], "nothing else is writable");
    for forbidden in ["--allow-child-process", "--allow-worker", "--allow-addons", "--allow-wasi", "--permission-audit"] {
        assert!(!node.iter().any(|arg| arg.starts_with(forbidden)), "{forbidden} must not be passed: {node:?}");
    }
    let host = &all[script_at..];
    assert!(host.windows(2).any(|pair| pair == ["--tier", "restricted"]));
    assert!(host.windows(2).any(|pair| pair == ["--peer-port", "4321"]));
    assert!(!all.iter().any(|arg| arg.contains("peer-token")), "the token travels in the environment, not on the command line");
}

#[test]
fn node_before_25_gets_no_allow_net_since_its_permission_model_does_not_limit_the_network() {
    let all = text(&args(&launch(NodeVersion(24, 20, 0)), &[], 1, "en"));
    assert!(!all.contains(&"--allow-net".to_owned()), "{all:?}");
}

#[test]
fn only_plain_plugin_ids_are_taken_from_the_host() {
    let ready = json!({ "restricted": ["@ann/hand", "plain", "@ann/hand", "../evil", "@a/b/c", "", 3, "@x/..", "ok.name"] });
    assert_eq!(ids_in(&ready, "restricted"), ["@ann/hand", "ok.name", "plain"]);
    assert!(ids_in(&json!({}), "restricted").is_empty());
}

#[test]
fn trusting_a_plugin_installed_by_hand_writes_trusted_and_untrusting_removes_it() {
    let text = "- id: \"@ann/hand\"\n  source: manual\n- id: \"@ann/shop\"\n  source: market\n";
    let trusted = builtins_file::set_trusted(text, "@ann/hand", true).expect("trust");
    assert_eq!(trusted, "- id: \"@ann/hand\"\n  source: manual\n  trusted: true\n- id: \"@ann/shop\"\n  source: market\n");
    assert_eq!(builtins_file::set_trusted(&trusted, "@ann/hand", true).expect("again"), trusted);
    assert_eq!(builtins_file::set_trusted(&trusted, "@ann/hand", false).expect("untrust"), text);
    assert!(builtins_file::set_trusted(text, "@ann/shop", true).is_err(), "a market plugin is not trusted by hand");
    assert!(builtins_file::set_trusted(text, "@ann/none", true).is_err());
    assert!(builtins_file::set_trusted("[]\n", "@ann/hand", true).is_err());
}
