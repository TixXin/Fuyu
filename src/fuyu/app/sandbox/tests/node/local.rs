use std::{path::PathBuf, process::Command};

pub(super) fn node() -> Option<PathBuf> {
    let program = std::env::var_os("FUYU_NODE_PATH").unwrap_or_else(|| "node".into());
    let result = Command::new(program)
        .args(["-p", "process.execPath"])
        .env_remove("NODE_OPTIONS")
        .output();
    let output = match result {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("跳过 Node 插件用例，未找到本机 Node / skipped, Node is not installed");
            return None;
        }
        result => result.unwrap(),
    };
    assert!(output.status.success(), "Node failed to report its path");
    Some(PathBuf::from(String::from_utf8(output.stdout).unwrap().trim()))
}
