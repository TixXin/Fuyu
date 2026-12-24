#![cfg(windows)]

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use fuyu_relay::{bash_hook, new_id, plain_hook, statusline_bash_hook, system_directory};

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("fuyu 钩子 {}", new_id().unwrap()));
        std::fs::create_dir_all(path.join("bin")).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn run(shell: &Path, raw: &str) -> Output {
    Command::new(shell).raw_arg(raw).stdin(Stdio::null()).output().unwrap()
}

fn quiet(output: &Output) -> bool {
    output.status.success() && output.stdout.is_empty() && output.stderr.is_empty()
}

fn git_bash() -> Option<PathBuf> {
    let bash = PathBuf::from(std::env::var_os("ProgramFiles")?).join("Git").join("bin").join("bash.exe");
    bash.is_file().then_some(bash)
}

fn as_one_argument(command: &str) -> String {
    format!("\"{}\"", command.replace('\\', "\\\\").replace('"', "\\\""))
}

#[test]
fn a_hook_stays_quiet_when_the_program_is_broken_or_gone() {
    let system = system_directory().unwrap();
    let cmd = Path::new(&system).join("cmd.exe");
    let powershell = Path::new(&system).join("WindowsPowerShell").join("v1.0").join("powershell.exe");
    let folder = Folder::new();
    let program = folder.0.join("bin").join("fuyu.exe");
    let program_text = program.to_str().unwrap();
    let plain = plain_hook(&system, program_text, &["relay", "approval", "codex"]);
    let direct = bash_hook(program_text, &["relay", "approval", "claudeCode"]);
    std::fs::copy(&cmd, &program).unwrap();
    let output = run(&cmd, &format!("/d /s /c \"{plain}\""));
    assert!(!output.stdout.is_empty(), "the hook did not start the program: {output:?}");
    for broken in [true, false] {
        if broken {
            std::fs::write(&program, [0u8; 512]).unwrap();
        } else {
            std::fs::remove_file(&program).unwrap();
        }
        let output = run(&cmd, &format!("/d /s /c \"{plain}\""));
        assert!(quiet(&output), "cmd, broken={broken}: {output:?}");
        let output = run(&powershell, &format!("-NoProfile -Command {}", as_one_argument(&plain)));
        assert!(quiet(&output), "powershell, broken={broken}: {output:?}");
        if let Some(bash) = git_bash() {
            for command in [&plain, &direct] {
                let output = run(&bash, &format!("-c {}", as_one_argument(command)));
                assert!(quiet(&output), "bash, broken={broken}: {output:?}");
            }
        }
    }
}

#[test]
fn a_status_line_hook_still_runs_the_users_command() {
    let Some(bash) = git_bash() else { return };
    let folder = Folder::new();
    let program = folder.0.join("bin").join("fuyu.exe");
    let saved = folder.0.join("claude-statusline-next.txt");
    std::fs::write(&saved, "echo mine").unwrap();
    let command = statusline_bash_hook(program.to_str().unwrap(), saved.to_str().unwrap(), "claude");
    for broken in [true, false] {
        if broken {
            std::fs::write(&program, [0u8; 512]).unwrap();
        } else {
            std::fs::remove_file(&program).unwrap();
        }
        let output = run(&bash, &format!("-c {}", as_one_argument(&command)));
        assert!(output.status.success(), "broken={broken}: {output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "mine", "broken={broken}: {output:?}");
    }
}
