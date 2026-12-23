use std::path::{Path, PathBuf};

use plugin_base::NodeVersion;
use serde_json::json;

use super::{
    args_for_plugin, change_trust, ids_in, is_strictly_inside, plain_path, prepare_verified_plugin_dirs,
    require_settings_window, trust_confirm_text, trust_failed, valid_id, HostFiles, Launch,
};

fn root_path(unix: &str, win: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(win)
    } else {
        PathBuf::from(unix)
    }
}

fn launch(version: NodeVersion) -> Launch {
    let app = root_path("/app/plugins-v3", r"C:\app\plugins-v3");
    Launch {
        node: root_path("/node/bin/node", r"C:\node\node.exe"),
        version,
        dir: root_path("/home/me/.fuyu/plugins-v3", r"C:\home\me\.fuyu\plugins-v3"),
        files: HostFiles { script: app.join("host").join("main.mjs"), builtins: app.join("builtins"), bundled: true },
        env: Vec::new(),
    }
}

fn dev_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../..")
}

fn text(args: &[std::ffi::OsString]) -> Vec<String> {
    args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect()
}

#[test]
fn the_restricted_host_may_read_only_its_plugins_folders_write_only_their_data_and_never_gets_allow_net() {
    let all = text(&args_for_plugin(&launch(NodeVersion(26, 13, 1)), "@ann/hand", "zh-CN", "0.3.17", &dev_root()).expect("valid args"));
    let script_at = all.iter().position(|arg| arg.ends_with("main.mjs")).expect("script");
    let node = &all[..script_at];
    let dir = root_path("/home/me/.fuyu/plugins-v3", r"C:\home\me\.fuyu\plugins-v3");
    let app = root_path("/app/plugins-v3", r"C:\app\plugins-v3");
    let home = root_path("/home/me", r"C:\home\me");
    let read = |path: PathBuf| format!("--allow-fs-read={}", path.display());
    let write = |path: PathBuf| format!("--allow-fs-write={}", path.display());
    assert!(node.contains(&"--permission".to_owned()), "{node:?}");
    assert!(node.contains(&"--disable-sigusr1".to_owned()), "{node:?}");
    assert!(node.contains(&read(app.join("host"))), "the host reads its own code: {node:?}");
    assert!(!node.contains(&read(app)), "the folder above can hold other plugins' data: {node:?}");
    assert!(node.contains(&read(dir.join("plugins.yml"))));
    assert!(node.contains(&read(dir.join("packages").join("@ann").join("hand"))));
    assert!(node.contains(&write(dir.join("data").join("@ann").join("hand"))));
    assert!(!node.iter().any(|arg| arg.contains("@bob")), "sibling restricted plugins are never granted: {node:?}");
    assert!(node.contains(&read(home.join("package.json"))), "the loader looks for package.json up the tree");
    let writes: Vec<&String> = node.iter().filter(|arg| arg.starts_with("--allow-fs-write=")).collect();
    let writable_tail = PathBuf::from("plugins-v3").join("data").join("@ann").join("hand").display().to_string();
    assert!((1..=2).contains(&writes.len()) && writes.iter().all(|arg| arg.ends_with(&writable_tail)), "nothing else is writable: {writes:?}");
    for forbidden in ["--allow-net", "--allow-child-process", "--allow-worker", "--allow-addons", "--allow-wasi", "--allow-inspector", "--permission-audit"] {
        assert!(!node.iter().any(|arg| arg.starts_with(forbidden)), "{forbidden} must never be passed: {node:?}");
    }
    let host = &all[script_at..];
    assert!(host.windows(2).any(|pair| pair == ["--tier", "restricted"]));
    assert!(host.windows(2).any(|pair| pair == ["--plugin", "@ann/hand"]));
    assert!(host.contains(&"--peer-rpc".to_owned()));
    assert!(!all.iter().any(|arg| arg.contains("peer-token")), "the token travels in the environment, not on the command line");
}

#[test]
fn args_for_plugin_refuses_invalid_ids_short_names_and_relative_dirs_by_default() {
    let base = launch(NodeVersion(26, 13, 1));
    let root = dev_root();
    for bad in ["", "../evil", "@ann/..", "@ann/hand~1", "@ann/hand.", "@", "@ann", "@@ann/hand", "@ann/@hand", "@a/b/c", "a\\b", "hand\0x"] {
        assert!(!valid_id(bad), "{bad:?} must be rejected");
        assert!(args_for_plugin(&base, bad, "en", "0.3.17", &root).is_err(), "{bad:?} must fail closed");
    }
    let mut relative = base.clone();
    relative.dir = PathBuf::from("relative/plugins-v3");
    assert!(args_for_plugin(&relative, "@ann/hand", "en", "0.3.17", &root).is_err());
    let mut empty = base;
    empty.dir = PathBuf::new();
    assert!(args_for_plugin(&empty, "@ann/hand", "en", "0.3.17", &root).is_err());
}

#[test]
fn is_strictly_inside_checks_segment_boundaries_case_and_dot_dot() {
    assert!(is_strictly_inside(Path::new("/a/data/@ann/hand"), Path::new("/a/data"), true));
    assert!(is_strictly_inside(Path::new("/A/DATA/@ANN/HAND"), Path::new("/a/data"), true));
    assert!(!is_strictly_inside(Path::new("/A/DATA/@ANN/HAND"), Path::new("/a/data"), false));
    assert!(!is_strictly_inside(Path::new("/a/data"), Path::new("/a/data"), true));
    assert!(!is_strictly_inside(Path::new("/a/data-evil/x"), Path::new("/a/data"), true));
    assert!(!is_strictly_inside(Path::new("/a/data/../secret"), Path::new("/a/data"), true));
}

#[test]
fn neither_node_24_nor_node_26_ever_gets_allow_net_on_restricted_hosts() {
    let root = dev_root();
    for version in [NodeVersion(23, 4, 0), NodeVersion(24, 20, 0), NodeVersion(25, 0, 0), NodeVersion(26, 13, 1)] {
        let all = text(&args_for_plugin(&launch(version), "@ann/hand", "en", "0.3.17", &root).expect("valid args"));
        assert!(!all.iter().any(|arg| arg.starts_with("--allow-net")), "{version:?} must never pass --allow-net: {all:?}");
    }
}

#[test]
fn only_plain_plugin_ids_are_taken_from_the_host() {
    let ready = json!({ "restricted": ["@ann/hand", "plain", "@ann/hand", "../evil", "@a/b/c", "", 3, "@x/..", "@x/SHRT~1", "bad.", "ok.name"] });
    assert_eq!(ids_in(&ready, "restricted"), ["@ann/hand", "ok.name", "plain"]);
    assert!(ids_in(&json!({}), "restricted").is_empty());
}

#[test]
fn plain_path_strips_windows_extended_length_and_unc_prefixes() {
    assert_eq!(plain_path(Path::new(r"\\?\C:\Users\me\plugins-v3")), PathBuf::from(r"C:\Users\me\plugins-v3"));
    assert_eq!(plain_path(Path::new(r"\\?\UNC\nas\share\plugins-v3")), PathBuf::from(r"\\nas\share\plugins-v3"));
    assert_eq!(plain_path(Path::new("/Users/me/plugins-v3")), PathBuf::from("/Users/me/plugins-v3"));
}

#[test]
fn node_23_before_23_5_gets_the_experimental_permission_flag() {
    let all = text(&args_for_plugin(&launch(NodeVersion(23, 4, 0)), "@ann/hand", "en", "0.3.17", &dev_root()).expect("valid args"));
    assert!(all.contains(&"--experimental-permission".to_owned()), "{all:?}");
    assert!(!all.contains(&"--permission".to_owned()), "{all:?}");
    assert!(!all.contains(&"--disable-sigusr1".to_owned()), "{all:?}");
}

#[test]
fn restricted_host_gates_disable_sigusr1_by_node_version() {
    let root = dev_root();
    for version in [NodeVersion(22, 15, 0), NodeVersion(23, 7, 0), NodeVersion(24, 20, 0), NodeVersion(26, 13, 1)] {
        let all = text(&args_for_plugin(&launch(version), "@ann/hand", "en", "0.3.17", &root).expect("valid args"));
        let script_at = all.iter().position(|arg| arg.ends_with("main.mjs")).expect("script");
        assert!(all[..script_at].contains(&"--disable-sigusr1".to_owned()), "{version:?}: {all:?}");
    }
    for version in [NodeVersion(22, 13, 9), NodeVersion(23, 6, 9)] {
        let all = text(&args_for_plugin(&launch(version), "@ann/hand", "en", "0.3.17", &root).expect("valid args"));
        assert!(!all.contains(&"--disable-sigusr1".to_owned()), "{version:?}: {all:?}");
    }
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
    let all = text(&args_for_plugin(&custom, "@ann/hand", "zh-CN", "0.3.17", &dev_root()).expect("valid args"));
    let canon_app = plain_path(&std::fs::canonicalize(real_app.join("plugins-v3")).expect("canon app"));
    let canon_data = plain_path(&std::fs::canonicalize(real_data.join("plugins-v3")).expect("canon data"));
    let read = |path: PathBuf| format!("--allow-fs-read={}", path.display());
    let write = |path: PathBuf| format!("--allow-fs-write={}", path.display());

    assert!(all.contains(&read(alias_app.join("plugins-v3").join("host"))), "{all:?}");
    assert!(all.contains(&read(canon_app.join("host"))), "{all:?}");
    assert!(all.contains(&read(alias_data.join("plugins-v3").join("packages").join("@ann").join("hand"))), "{all:?}");
    assert!(all.contains(&read(canon_data.join("packages").join("@ann").join("hand"))), "{all:?}");
    assert!(all.contains(&write(alias_data.join("plugins-v3").join("data").join("@ann").join("hand"))), "{all:?}");
    assert!(all.contains(&write(canon_data.join("data").join("@ann").join("hand"))), "{all:?}");
    assert!(all.contains(&canon_app.join("host").join("main.mjs").display().to_string()), "{all:?}");
    assert!(all.windows(2).any(|pair| pair == ["--dir", &canon_data.display().to_string()]), "{all:?}");
    assert!(!all.iter().any(|arg| arg.contains(r"\\?\")), "Windows verbatim prefix must be stripped: {all:?}");

    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(any(unix, windows))]
#[test]
fn prepare_verified_plugin_dirs_rejects_symlinks_junctions_and_missing_packages() {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock").as_nanos();
    let root = std::env::temp_dir().join(format!("fuyu-restricted-verify-{}-{stamp}", std::process::id()));
    let dir = root.join("plugins-v3");
    let outside = root.join("outside");
    std::fs::create_dir_all(dir.join("packages").join("@ann").join("hand")).expect("pkg");
    std::fs::create_dir_all(&outside).expect("outside");

    assert!(prepare_verified_plugin_dirs(&root.join("missing"), "@ann/hand").is_err(), "missing base dir must fail closed");
    assert!(prepare_verified_plugin_dirs(&dir, "@bob/missing").is_err(), "missing package dir must fail closed");
    assert!(prepare_verified_plugin_dirs(&dir, "@ann/hand~1").is_err(), "8.3 short-name id must fail closed");

    let (pkg, data) = prepare_verified_plugin_dirs(&dir, "@ann/hand").expect("valid plain dirs");
    assert!(pkg.ends_with(Path::new("packages").join("@ann").join("hand")));
    assert!(data.ends_with(Path::new("data").join("@ann").join("hand")));

    std::fs::remove_dir_all(dir.join("data").join("@ann").join("hand")).expect("rm data");
    std::fs::write(dir.join("data").join("@ann").join("hand"), "not-a-dir").expect("file data");
    assert!(prepare_verified_plugin_dirs(&dir, "@ann/hand").is_err(), "file in place of data dir must be refused");
    std::fs::remove_file(dir.join("data").join("@ann").join("hand")).expect("rm file data");

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, dir.join("data").join("@ann").join("hand")).expect("symlink data");
        assert!(prepare_verified_plugin_dirs(&dir, "@ann/hand").is_err(), "symlinked data dir must be refused");
        std::fs::remove_file(dir.join("data").join("@ann").join("hand")).expect("rm symlink");

        std::fs::remove_dir_all(dir.join("packages").join("@ann").join("hand")).expect("rm pkg");
        std::os::unix::fs::symlink(&outside, dir.join("packages").join("@ann").join("hand")).expect("symlink pkg");
        assert!(prepare_verified_plugin_dirs(&dir, "@ann/hand").is_err(), "symlinked package dir must be refused");
    }

    #[cfg(windows)]
    {
        let link_data = dir.join("data").join("@ann").join("hand");
        let status = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J", &link_data.display().to_string(), &outside.display().to_string()])
            .status()
            .expect("mklink data");
        assert!(status.success());
        assert!(prepare_verified_plugin_dirs(&dir, "@ann/hand").is_err(), "junction data dir escaping base must be refused");
        let _ = std::fs::remove_dir(&link_data);
    }

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn set_plugin_trusted_requires_settings_window() {
    assert!(require_settings_window("settings").is_ok());
    assert!(require_settings_window("main").is_err());
    assert!(require_settings_window("desktop-widgets-0").is_err());
    assert!(require_settings_window("plugin-window-1").is_err());
}

fn trust_file(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-trust-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("trust dir");
    let file = dir.join("plugins.yml");
    std::fs::write(&file, "- id: \"@ann/hand\"\n  source: manual\n- id: \"@ann/shop\"\n  source: market\n").expect("plugins.yml");
    file
}

#[test]
fn trusting_a_plugin_is_written_only_after_the_user_confirms() {
    let file = trust_file("confirm");
    let before = std::fs::read_to_string(&file).expect("before");

    assert!(!change_trust(&file, "@ann/hand", true, || Ok(false)).expect("declined"));
    assert_eq!(std::fs::read_to_string(&file).expect("declined"), before);
    assert!(change_trust(&file, "@ann/hand", true, || Err(trust_failed("@ann/hand", "busy"))).is_err());
    assert_eq!(std::fs::read_to_string(&file).expect("failed"), before);

    assert!(change_trust(&file, "@ann/hand", true, || Ok(true)).expect("accepted"));
    assert!(std::fs::read_to_string(&file).expect("accepted").contains("  trusted: true\n"));
    let _ = std::fs::remove_dir_all(file.parent().expect("dir"));
}

#[test]
fn only_a_change_that_grants_trust_asks_the_user() {
    let file = trust_file("ask");
    let never = || -> Result<bool, fuyu_base::user_error::UserError> { panic!("nothing to confirm") };
    assert!(change_trust(&file, "@ann/shop", true, never).is_err(), "a reviewed market plugin has nothing to trust");
    assert!(change_trust(&file, "@ann/none", true, never).is_err());
    assert!(change_trust(&file, "@ann/hand\n\nfake", true, never).is_err());
    assert!(change_trust(&file, "@ann/hand", true, || Ok(true)).expect("trust"));
    assert!(change_trust(&file, "@ann/hand", true, never).expect("already trusted"));
    assert!(!change_trust(&file, "@ann/hand", false, never).expect("untrust"));
    assert!(!std::fs::read_to_string(&file).expect("untrusted").contains("trusted"));
    let _ = std::fs::remove_dir_all(file.parent().expect("dir"));
}

#[test]
fn the_trust_question_names_the_package_and_what_trust_allows_in_both_languages() {
    for (locale, words) in [("zh-CN", ["没有审核", "界面", "文件", "运行程序", "密钥"]), ("en", ["not reviewed", "interface", "files", "run programs", "keys"])] {
        let (title, body, confirm, cancel) = trust_confirm_text(locale, "@ann/hand");
        assert!(body.contains("@ann/hand"));
        for word in words {
            assert!(body.contains(word), "{locale}: {word}");
        }
        assert!(!title.is_empty() && !confirm.is_empty() && confirm != cancel);
    }
}
