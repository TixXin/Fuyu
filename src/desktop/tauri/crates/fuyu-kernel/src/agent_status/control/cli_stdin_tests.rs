use std::{fs, path::{Path, PathBuf}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

use super::l1::spawn_cli_command;

fn temp_dir() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("fuyu-cli-stdin-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(unix)]
fn fake_cli(dir: &Path, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("fake-cli.sh");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(windows)]
fn fake_cli(dir: &Path, body: &str) -> PathBuf {
    let path = dir.join("fake-cli.cmd");
    fs::write(&path, format!("@echo off\r\n{body}\r\n")).unwrap();
    path
}

#[cfg(unix)]
const COPY_STDIN: &str = "cat > \"$1\"";
#[cfg(windows)]
const COPY_STDIN: &str = "findstr \"^\" > \"%~1\"";
#[cfg(unix)]
const IGNORE_STDIN: &str = "exit 0";
#[cfg(windows)]
const IGNORE_STDIN: &str = "exit /b 0";

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").trim_end_matches('\n').to_string()
}

#[test]
fn delivers_special_characters_through_stdin_unchanged() {
    let dir = temp_dir();
    let cli = fake_cli(&dir, COPY_STDIN);
    let out = dir.join("received.txt");
    let text = "say \"hi\" 'there' %PATH% %1 <in >out & | ^ !x!\nsecond line\n\n- bullet\n中文 🙂";
    let mut child = spawn_cli_command(&cli, &dir, &[out.to_string_lossy().into_owned()], false, Some(text.to_string())).unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(normalize(&fs::read_to_string(&out).unwrap()), text);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn delivers_a_large_body_without_blocking() {
    let dir = temp_dir();
    let cli = fake_cli(&dir, COPY_STDIN);
    let out = dir.join("received.txt");
    let text = "0123456789 abcdefghij\n".repeat(50_000);
    let mut child = spawn_cli_command(&cli, &dir, &[out.to_string_lossy().into_owned()], false, Some(text.clone())).unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(normalize(&fs::read_to_string(&out).unwrap()), normalize(&text));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn survives_a_child_that_exits_without_reading() {
    let dir = temp_dir();
    let cli = fake_cli(&dir, IGNORE_STDIN);
    let started = Instant::now();
    let mut child = spawn_cli_command(&cli, &dir, &[], false, Some("x".repeat(4_000_000))).unwrap();
    assert!(child.wait().unwrap().success());
    assert!(started.elapsed() < Duration::from_secs(10));
    let _ = fs::remove_dir_all(&dir);
}
