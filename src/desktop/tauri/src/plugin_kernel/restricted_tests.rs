use std::path::{Path, PathBuf};

use plugin_base::NodeVersion;
use serde_json::json;

use super::{args, builtins_file, ids_in, plain_path, Launch};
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
    let writable_tail = PathBuf::from("plugins-v3").join("data").join("@ann").join("hand").display().to_string();
    assert!((1..=2).contains(&writes.len()) && writes.iter().all(|arg| arg.ends_with(&writable_tail)), "nothing else is writable: {writes:?}");
    for forbidden in ["--allow-child-process", "--allow-worker", "--allow-addons", "--allow-wasi", "--allow-inspector", "--permission-audit"] {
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
    let text = "- id: \"@ann/hand\"\n  source: manual\n- id: \"@ann/shop\"\n  source: market\n- id: \"@acme/team\"\n  source: market\n  unreviewed: true\n- id: \"@fuyu/signed\"\n  source: manual\n  verified: true\n";
    let trusted = builtins_file::set_trusted(text, "@ann/hand", true).expect("trust");
    assert_eq!(trusted, "- id: \"@ann/hand\"\n  source: manual\n  trusted: true\n- id: \"@ann/shop\"\n  source: market\n- id: \"@acme/team\"\n  source: market\n  unreviewed: true\n- id: \"@fuyu/signed\"\n  source: manual\n  verified: true\n");
    assert_eq!(builtins_file::set_trusted(&trusted, "@ann/hand", true).expect("again"), trusted);
    assert_eq!(builtins_file::set_trusted(&trusted, "@ann/hand", false).expect("untrust"), text);
    let team_trusted = builtins_file::set_trusted(text, "@acme/team", true).expect("trust team");
    assert!(team_trusted.contains("- id: \"@acme/team\"\n  source: market\n  unreviewed: true\n  trusted: true\n"));
    assert_eq!(builtins_file::set_trusted(&team_trusted, "@acme/team", false).expect("untrust team"), text);
    assert!(builtins_file::set_trusted(text, "@ann/shop", true).is_err(), "an official market plugin is not trusted by hand");
    assert!(builtins_file::set_trusted(text, "@fuyu/signed", true).is_err(), "a verified-market manual package already runs in the main host");
    assert!(builtins_file::set_trusted(text, "@ann/none", true).is_err());
    assert!(builtins_file::set_trusted("[]\n", "@ann/hand", true).is_err());
}

#[test]
fn plain_path_strips_windows_extended_length_and_unc_prefixes() {
    assert_eq!(plain_path(Path::new(r"\\?\C:\Users\me\plugins-v3")), PathBuf::from(r"C:\Users\me\plugins-v3"));
    assert_eq!(plain_path(Path::new(r"\\?\UNC\nas\share\plugins-v3")), PathBuf::from(r"\\nas\share\plugins-v3"));
    assert_eq!(plain_path(Path::new("/Users/me/plugins-v3")), PathBuf::from("/Users/me/plugins-v3"));
}

#[test]
fn node_23_before_23_5_gets_the_experimental_permission_flag() {
    let all = text(&args(&launch(NodeVersion(23, 4, 0)), &[], 1, "en"));
    assert!(all.contains(&"--experimental-permission".to_owned()), "{all:?}");
    assert!(!all.contains(&"--permission".to_owned()), "{all:?}");
}

#[cfg(any(unix, windows))]
#[test]
fn aliased_host_and_data_folders_grant_both_given_and_canonical_paths() {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock").as_nanos();
    let root = std::env::temp_dir().join(format!("fuyu-restricted-test-{}-{stamp}", std::process::id()));
    let real_app = root.join("real-app");
    let real_data = root.join("real-data");
    std::fs::create_dir_all(real_app.join("plugins-v3").join("host")).expect("app dir");
    std::fs::write(real_app.join("plugins-v3").join("host").join("main.mjs"), "").expect("main.mjs");
    std::fs::create_dir_all(real_data.join("plugins-v3")).expect("data dir");
    #[cfg(unix)]
    let (alias_app, alias_data) = {
        let link_app = root.join("link-app");
        let link_data = root.join("link-data");
        std::os::unix::fs::symlink(&real_app, &link_app).expect("symlink app");
        std::os::unix::fs::symlink(&real_data, &link_data).expect("symlink data");
        (link_app, link_data)
    };
    #[cfg(windows)]
    let (alias_app, alias_data) = (root.join("REAL-APP"), root.join("REAL-DATA"));

    let custom = Launch {
        node: PathBuf::from("/node/bin/node"),
        version: NodeVersion(26, 13, 1),
        dir: alias_data.join("plugins-v3"),
        files: HostFiles {
            script: alias_app.join("plugins-v3").join("host").join("main.mjs"),
            builtins: alias_app.join("plugins-v3").join("builtins"),
            bundled: true,
        },
        env: Vec::new(),
    };
    let all = text(&args(&custom, &["@ann/hand".to_owned()], 4321, "zh-CN"));
    let canon_app = plain_path(&std::fs::canonicalize(real_app.join("plugins-v3")).expect("canon app"));
    let canon_data = plain_path(&std::fs::canonicalize(real_data.join("plugins-v3")).expect("canon data"));
    let read = |path: PathBuf| format!("--allow-fs-read={}", path.display());
    let write = |path: PathBuf| format!("--allow-fs-write={}", path.display());

    assert!(all.contains(&read(alias_app.join("plugins-v3"))), "{all:?}");
    assert!(all.contains(&read(canon_app.clone())), "{all:?}");
    assert!(all.contains(&read(alias_data.join("plugins-v3").join("packages").join("@ann").join("hand"))), "{all:?}");
    assert!(all.contains(&read(canon_data.join("packages").join("@ann").join("hand"))), "{all:?}");
    assert!(all.contains(&write(alias_data.join("plugins-v3").join("data").join("@ann").join("hand"))), "{all:?}");
    assert!(all.contains(&write(canon_data.join("data").join("@ann").join("hand"))), "{all:?}");
    assert!(all.contains(&canon_app.join("host").join("main.mjs").display().to_string()), "{all:?}");
    assert!(all.windows(2).any(|pair| pair == ["--dir", &canon_data.display().to_string()]), "{all:?}");
    assert!(!all.iter().any(|arg| arg.contains(r"\\?\")), "Windows verbatim prefix must be stripped: {all:?}");

    let _ = std::fs::remove_dir_all(&root);
}
