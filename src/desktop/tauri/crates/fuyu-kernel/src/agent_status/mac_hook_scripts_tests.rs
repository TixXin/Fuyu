use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command},
    thread,
    time::{Duration, Instant, SystemTime},
};

use serde_json::json;

use super::{install_agent_hook_scripts, read_agent_status_in, AGENT_STATUS_FILE_NAME, AGENT_STATUS_SCRIPT_FILE_NAME};

const TOGETHER: [&str; 8] = ["codex", "claudeCode", "workbuddy", "antigravity", "dsh", "qoder", "codebuddy", "qwen"];

fn app_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu 钩子 {name} {}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    install_agent_hook_scripts(&dir).unwrap();
    dir
}

fn start(dir: &Path, provider: &str, phase: &str) -> Child {
    Command::new("/bin/sh")
        .arg(dir.join(AGENT_STATUS_SCRIPT_FILE_NAME))
        .args([provider, phase])
        .env_remove("FUYU_AGENT_STATUS")
        .env_remove("FOCUSD_AGENT_STATUS_PATH")
        .env_remove("CURSOR_VERSION")
        .spawn()
        .unwrap()
}

fn finish(mut child: Child) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success());
            return;
        }
        if Instant::now() > deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("the status script never finished");
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn saved_phase(dir: &Path, provider: &str) -> Option<String> {
    let text = fs::read_to_string(dir.join(AGENT_STATUS_FILE_NAME)).ok()?;
    let saved: serde_json::Value = serde_json::from_str(&text).unwrap();
    saved[provider]["phase"].as_str().map(str::to_owned)
}

fn names(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect()
}

fn pending(dir: &Path) -> usize {
    names(&dir.join("agent-status-pending")).len()
}

fn leave_lock(dir: &Path, pid: &str) -> PathBuf {
    let lock = dir.join("agent-status.json.lock");
    fs::create_dir_all(&lock).unwrap();
    fs::write(lock.join("pid"), pid).unwrap();
    lock
}

fn rewrite_script(dir: &Path, from: &str, to: &str) {
    let script = dir.join(AGENT_STATUS_SCRIPT_FILE_NAME);
    let text = fs::read_to_string(&script).unwrap();
    assert!(text.contains(from), "{from}");
    fs::write(&script, text.replace(from, to)).unwrap();
}

fn age(path: &Path, seconds: u64) {
    let file = fs::File::options().append(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(seconds)).unwrap();
}

#[test]
fn a_lock_left_by_an_earlier_script_holds_nothing_up() {
    let dir = app_dir("left-lock");
    leave_lock(&dir, "");
    finish(start(&dir, "codex", "completed"));
    assert_eq!(saved_phase(&dir, "codex").as_deref(), Some("completed"), "nobody's lock");

    leave_lock(&dir, &format!("{}\n", std::process::id()));
    finish(start(&dir, "qwen", "completed"));
    assert_eq!(saved_phase(&dir, "qwen").as_deref(), Some("completed"), "a running script's lock");

    let lock = leave_lock(&dir, "99999999\n");
    fs::set_permissions(&lock, fs::Permissions::from_mode(0o555)).unwrap();
    let child = start(&dir, "pi", "completed");
    let finished = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| finish(child)));
    fs::set_permissions(&lock, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(finished.is_ok(), "a lock that cannot be removed");
    assert_eq!(saved_phase(&dir, "pi").as_deref(), Some("completed"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn agents_that_finish_together_after_one_was_killed_all_keep_their_status() {
    let dir = app_dir("together");
    for round in 0..8 {
        leave_lock(&dir, "99999999\n");
        let phase = if round % 2 == 0 { "completed" } else { "failed" };
        let children: Vec<Child> = TOGETHER.iter().map(|provider| start(&dir, provider, phase)).collect();
        children.into_iter().for_each(finish);
        let shown = read_agent_status_in(&dir);
        for provider in TOGETHER {
            assert_eq!(shown.agents[provider].phase, phase, "round {round}: {provider}");
        }
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_status_waits_for_a_busy_script_only_briefly_and_is_saved_by_the_next_one() {
    let dir = app_dir("busy");
    finish(start(&dir, "codex", "running"));
    let held = fs::File::options().append(true).create(true).open(dir.join("agent-status.json.flock")).unwrap();
    held.lock().unwrap();
    finish(start(&dir, "codex", "failed"));
    finish(start(&dir, "codex", "completed"));
    assert_eq!(saved_phase(&dir, "codex").as_deref(), Some("running"));
    assert_eq!(pending(&dir), 1, "only the newest status of an agent waits");
    assert_eq!(read_agent_status_in(&dir).agents["codex"].phase, "completed");

    drop(held);
    finish(start(&dir, "qwen", "completed"));
    assert_eq!(saved_phase(&dir, "codex").as_deref(), Some("completed"));
    assert_eq!(pending(&dir), 0);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_status_is_kept_when_this_computer_cannot_lock_or_has_no_perl() {
    let dir = app_dir("no-lock");
    fs::create_dir_all(dir.join("agent-status.json.flock")).unwrap();
    finish(start(&dir, "codex", "completed"));
    assert_eq!(saved_phase(&dir, "codex").as_deref(), Some("completed"), "written without a lock");
    fs::remove_dir_all(&dir).unwrap();

    for (name, from, to) in [("no-perl", "perl_bin=/usr/bin/perl\n", "perl_bin=/nowhere/perl\nPATH=/bin\n"), ("no-json", "-MJSON::PP", "-MFuyu::Missing")] {
        let dir = app_dir(name);
        let marker = dir.join("agent-codex-running.flag");
        fs::write(&marker, "").unwrap();
        age(&marker, 10);
        rewrite_script(&dir, from, to);
        finish(start(&dir, "codex", "failed"));
        finish(start(&dir, "my-agent", "completed"));
        finish(start(&dir, "my", "running"));
        let shown = read_agent_status_in(&dir);
        assert_eq!(shown.agents["codex"].phase, "failed", "{name}");
        assert!(shown.others.iter().any(|agent| agent.id == "my-agent" && agent.phase == "completed"), "{name}");
        assert!(!marker.exists(), "{name}");
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn a_status_that_cannot_be_written_leaves_no_temporary_file() {
    let dir = app_dir("temporary");
    let two_hours = 7_200;
    let pending_dir = dir.join("agent-status-pending");
    fs::create_dir_all(&pending_dir).unwrap();
    let old = [dir.join("agent-status.json.41.hook.tmp"), dir.join("agent-status.json.hook.tmp"), pending_dir.join("my-agent-30-41.tmp")];
    let kept = [dir.join("agent-status.json.mine.hook.tmp"), dir.join("agent-status.json.41.hook.tmp.bak"), pending_dir.join("notes.tmp")];
    for path in old.iter().chain(&kept) {
        fs::write(path, "x").unwrap();
        age(path, two_hours);
    }
    let fresh = dir.join("agent-status.json.42.hook.tmp");
    fs::write(&fresh, "x").unwrap();
    finish(start(&dir, "codex", "idle"));
    assert!(old.iter().all(|path| !path.exists()), "{:?}", names(&dir));
    assert!(kept.iter().all(|path| path.exists()) && fresh.exists(), "{:?}", names(&dir));

    fs::remove_file(&fresh).unwrap();
    fs::remove_file(dir.join(AGENT_STATUS_FILE_NAME)).unwrap();
    fs::create_dir_all(dir.join(AGENT_STATUS_FILE_NAME)).unwrap();
    finish(start(&dir, "codex", "completed"));
    let left: Vec<String> = names(&dir).into_iter().filter(|name| name.ends_with(".hook.tmp") && !name.contains("mine")).collect();
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(read_agent_status_in(&dir).agents["codex"].phase, "completed");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_lock_file_that_cannot_be_opened_is_made_again() {
    let dir = app_dir("closed-lock");
    let lock = dir.join("agent-status.json.flock");
    fs::write(&lock, "").unwrap();
    fs::set_permissions(&lock, fs::Permissions::from_mode(0o000)).unwrap();
    finish(start(&dir, "codex", "completed"));
    assert_eq!(saved_phase(&dir, "codex").as_deref(), Some("completed"));
    let held = fs::File::options().append(true).open(&lock).expect("the script locks a file it can open");
    held.lock().unwrap();
    finish(start(&dir, "qwen", "completed"));
    assert_eq!(pending(&dir), 1, "the new file is the lock");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_status_merged_while_the_island_reads_is_not_missed() {
    let dir = app_dir("merged-while-reading");
    let status = dir.join(AGENT_STATUS_FILE_NAME);
    let waiting = dir.join("agent-status-pending/codex-20-7.json");
    fs::create_dir_all(waiting.parent().unwrap()).unwrap();
    fs::write(&waiting, json!({ "phase": "completed", "updatedAt": 20 }).to_string()).unwrap();
    assert!(Command::new("mkfifo").arg(&status).status().unwrap().success());
    let merge = thread::spawn({
        let status = status.clone();
        move || {
            let mut opened_by_the_island = fs::File::options().write(true).open(status).unwrap();
            fs::remove_file(waiting).unwrap();
            let before = json!({ "codex": { "phase": "running", "updatedAt": 10 }, "updatedAt": 10 }).to_string();
            opened_by_the_island.write_all(before.as_bytes()).unwrap();
        }
    });
    assert_eq!(read_agent_status_in(&dir).agents["codex"].phase, "completed");
    merge.join().unwrap();
    fs::remove_dir_all(&dir).unwrap();
}
