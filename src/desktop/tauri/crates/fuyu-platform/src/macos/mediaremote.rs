use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const PERL: &str = "/usr/bin/perl";
const SHELL: &str = "/bin/sh";
const END_WITH_PARENT: &str = r#""$@" & child=$!; exec >/dev/null; read -r _; kill "$child" 2>/dev/null"#;
const SCRIPT: &str = "mediaremote-adapter.pl";
const FRAMEWORK: &str = "MediaRemoteAdapter.framework";
const COMMAND_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterPaths {
    pub script: PathBuf,
    pub framework: PathBuf,
}

pub fn in_framework(framework: PathBuf) -> AdapterPaths {
    AdapterPaths {
        script: framework.join("Resources").join(SCRIPT),
        framework,
    }
}

pub fn bundled_framework_path(resource_dir: &Path) -> Option<PathBuf> {
    Some(resource_dir.parent()?.join("Frameworks").join(FRAMEWORK))
}

pub fn dev_framework_path() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let tauri_dir = manifest.parent().and_then(Path::parent).unwrap_or(manifest);
    tauri_dir.join("target").join("mediaremote-adapter").join(FRAMEWORK)
}

pub fn locate(resource_dir: Option<&Path>) -> Option<AdapterPaths> {
    let bundled = resource_dir.and_then(bundled_framework_path).map(in_framework);
    let dev = cfg!(debug_assertions).then(|| in_framework(dev_framework_path()));
    bundled
        .into_iter()
        .chain(dev)
        .find(|paths| paths.script.is_file() && paths.framework.is_dir())
}

pub fn spawn_stream(paths: &AdapterPaths) -> std::io::Result<Child> {
    Command::new(SHELL)
        .args(["-c", END_WITH_PARENT, "fuyu-media-adapter", PERL])
        .arg(&paths.script)
        .arg(&paths.framework)
        .arg("stream")
        .arg("--micros")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
}

pub fn finish_stream(mut child: Child) {
    drop(child.stdin.take());
    let _ = child.wait();
}

pub fn run_command(paths: &AdapterPaths, args: &[String]) -> Result<(), String> {
    let mut child = Command::new(PERL)
        .arg(&paths.script)
        .arg(&paths.framework)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("Could not run the MediaRemote adapter: {error}"))?;
    let deadline = Instant::now() + COMMAND_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("The MediaRemote adapter failed ({status}).")),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            Ok(None) | Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("The MediaRemote adapter did not answer.".to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{bundled_framework_path, dev_framework_path, in_framework};

    #[test]
    fn bundled_and_dev_paths_point_to_framework_and_perl_script() {
        let Some(bundled_dir) = bundled_framework_path(Path::new("/Applications/Fuyu.app/Contents/Resources")) else {
            panic!("bundled framework path must resolve");
        };
        let bundled = in_framework(bundled_dir);
        assert_eq!(
            bundled.framework,
            Path::new("/Applications/Fuyu.app/Contents/Frameworks/MediaRemoteAdapter.framework")
        );
        assert_eq!(
            bundled.script,
            Path::new("/Applications/Fuyu.app/Contents/Frameworks/MediaRemoteAdapter.framework/Resources/mediaremote-adapter.pl")
        );
        let dev = in_framework(dev_framework_path());
        assert!(dev.framework.ends_with("src/desktop/tauri/target/mediaremote-adapter/MediaRemoteAdapter.framework"));
        assert!(dev.script.ends_with("src/desktop/tauri/target/mediaremote-adapter/MediaRemoteAdapter.framework/Resources/mediaremote-adapter.pl"));
    }
}
