use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use serde_json::json;

use super::{
    antigravity_statusline, claude_statusline, install_agent_hook_scripts, AGENT_RUNNING_SCRIPT_FILE_NAME, AGENT_SESSION_SCRIPT_FILE_NAME,
    AGENT_STATUS_SCRIPT_FILE_NAME,
};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-script-folder-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(windows)]
fn script_command(script: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    let mut command = if script.extension().is_some_and(|extension| extension == "cmd") {
        Command::new(script)
    } else {
        let mut shell = Command::new("powershell.exe");
        shell.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(script);
        shell
    };
    command.creation_flags(super::command_flags::CREATE_NO_WINDOW);
    command
}

#[cfg(not(windows))]
fn script_command(script: &Path) -> Command {
    let mut command = Command::new("/bin/sh");
    command.arg(script);
    command
}

fn run(script: &Path, args: &[&str], variables: &[(&str, &str)], input: &str) -> Output {
    run_in(&std::env::temp_dir(), script, args, variables, input)
}

fn run_in(folder: &Path, script: &Path, args: &[&str], variables: &[(&str, &str)], input: &str) -> Output {
    let mut command = script_command(script);
    command.current_dir(folder).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for name in ["FUYU_AGENT_STATUS", "CURSOR_VERSION", "ORCA_AGENT_SESSION_ID", "ORCA_TERMINAL_HANDLE"] {
        command.env_remove(name);
    }
    command.envs(variables.iter().copied());
    let mut child = command.spawn().unwrap();
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn scripts_only_use_the_folder_they_are_in() {
    let root = temp_dir("own");
    let (home, other) = (root.join("home"), root.join("other"));
    let gemini = root.join("gemini");
    for dir in [&home, &other, &gemini.join("antigravity-cli")] {
        fs::create_dir_all(dir).unwrap();
    }
    install_agent_hook_scripts(&home).unwrap();
    claude_statusline::install(&root.join("settings.json"), &home).unwrap();
    antigravity_statusline::install(&gemini, &home).unwrap();
    for next in [claude_statusline::NEXT_FILE_NAME, antigravity_statusline::NEXT_FILE_NAME] {
        fs::write(home.join(next), "echo from-home").unwrap();
        fs::write(other.join(next), "echo from-other").unwrap();
    }
    let before = names(&other);
    let status_path = other.join("agent-status.json");
    let variables = [("FOCUSD_AGENT_STATUS_DIR", other.to_str().unwrap()), ("FOCUSD_AGENT_STATUS_PATH", status_path.to_str().unwrap())];

    let limits = json!({ "rate_limits": { "five_hour": { "used_percentage": 7 } } }).to_string();
    let context = json!({ "conversation_id": "c", "context_window": { "context_window_size": 5 } }).to_string();
    for (script, input, snapshot) in [
        (claude_statusline::SCRIPT_FILE_NAME, &limits, claude_statusline::SNAPSHOT_FILE_NAME),
        (antigravity_statusline::SCRIPT_FILE_NAME, &context, antigravity_statusline::SNAPSHOT_FILE_NAME),
    ] {
        let out = run(&home.join(script), &[], &variables, input);
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "from-home", "{script}: {out:?}");
        assert_eq!(&fs::read_to_string(home.join(snapshot)).unwrap(), input, "{script}");
    }

    let session = json!({ "session_id": "s-1", "cwd": "work", "source": "startup" }).to_string();
    run(&home.join(AGENT_RUNNING_SCRIPT_FILE_NAME), &["codex"], &variables, "");
    run(&home.join(AGENT_RUNNING_SCRIPT_FILE_NAME), &["codex", "notification"], &variables, &session);
    run(&home.join(AGENT_STATUS_SCRIPT_FILE_NAME), &["qwen", "running"], &variables, "");
    run(&home.join(AGENT_SESSION_SCRIPT_FILE_NAME), &["codex", "start"], &variables, &session);
    for made in ["agent-codex-running.flag", "agent-qwen-running.flag", "agent-sessions"] {
        assert!(home.join(made).exists(), "{made}");
    }
    assert_eq!(names(&home.join("agent-notifications")).len(), 1);
    assert_eq!(names(&other), before);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn orca_ids_are_saved_only_when_they_are_plain_names() {
    let home = temp_dir("orca");
    install_agent_hook_scripts(&home).unwrap();
    let script = home.join(AGENT_RUNNING_SCRIPT_FILE_NAME);
    for id in ["e11360bf-A_1", "a b", "a&b", "a!b", ";ab"] {
        run(&script, &["codex", "notification"], &[("ORCA_AGENT_SESSION_ID", id)], "{\"n\":1}\n");
        run(&script, &["codex", "session"], &[("ORCA_TERMINAL_HANDLE", id)], "{\"n\":2}\n");
    }
    run(&script, &["codex", "session"], &[("ORCA_TERMINAL_HANDLE", "term_ab-1.2")], "{\"n\":2}\n");
    assert_eq!(names(&home.join("agent-notifications")).len(), 5, "the input itself is always kept");
    assert_eq!(names(&home.join("agent-orca-chats")), ["e11360bf-A_1.json"]);
    assert_eq!(names(&home.join("agent-terminals")), ["e11360bf-A_1.json", "term_ab-1.2.json"]);
    let saved = fs::read_to_string(home.join("agent-terminals").join("e11360bf-A_1.json")).unwrap();
    assert_eq!(saved.trim(), "{\"n\":2}");
    fs::remove_dir_all(&home).unwrap();
}

#[cfg(windows)]
fn install_status_lines(root: &Path, next: &str) -> [PathBuf; 2] {
    let (home, gemini) = (root.join("home"), root.join("gemini"));
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(gemini.join("antigravity-cli")).unwrap();
    claude_statusline::install(&root.join("settings.json"), &home).unwrap();
    antigravity_statusline::install(&gemini, &home).unwrap();
    for name in [claude_statusline::NEXT_FILE_NAME, antigravity_statusline::NEXT_FILE_NAME] {
        fs::write(home.join(name), next).unwrap();
    }
    [home.join(claude_statusline::SCRIPT_FILE_NAME), home.join(antigravity_statusline::SCRIPT_FILE_NAME)]
}

#[cfg(windows)]
fn empty_files(root: &Path, names: &[&str]) {
    for name in names {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
}

#[cfg(windows)]
#[test]
fn status_line_scripts_look_for_git_only_in_full_paths() {
    let root = temp_dir("git-full");
    let scripts = install_status_lines(&root, "echo from-next");
    let work = root.join("work");
    empty_files(&work, &["git.exe", "bin/bash.exe", "bash.exe", "cmd/git.exe"]);
    let system = std::env::var("SystemRoot").unwrap() + r"\System32";
    let powershell = format!(r"{system};{system}\WindowsPowerShell\v1.0");
    let (drive, rooted) = work.to_str().unwrap().split_at(2);
    let path = format!(r#".;;cmd;.\cmd;..\work\cmd;".";{drive};{drive}cmd;{rooted};{rooted}\cmd;{powershell}"#);
    let variables = [("PATH", path.as_str()), ("CLAUDE_CODE_GIT_BASH_PATH", r"bin\bash.exe"), ("EXEPATH", ".")];
    for script in &scripts {
        let out = run_in(&work, script, &[], &variables, "{}");
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "from-next", "{variables:?}: {out:?}");
    }
    fs::remove_dir_all(&root).unwrap();
}

#[cfg(windows)]
#[test]
fn status_line_scripts_find_git_bash_in_every_way_a_path_is_written() {
    let root = temp_dir("git-found");
    let scripts = install_status_lines(&root, "");
    let layouts = [
        ("Program Files (x86)/Git", "cmd"),
        ("scoop/apps/git/current", "cmd"),
        ("PortableGit [1]", "cmd"),
        ("msys", "ucrt64/bin"),
    ];
    for (folder, inner) in layouts {
        empty_files(&root.join(folder), &["bin/bash.exe", &format!("{inner}/git.exe")]);
    }
    let place = |folder: &str| root.join(folder.replace('/', r"\")).to_str().unwrap().to_string();
    let share = |path: &str| format!(r"\\localhost\{}", path.replacen(':', "$", 1));
    let mut cases: Vec<(String, String, String, String)> = Vec::new();
    for (folder, inner) in layouts {
        let git = format!(r"{}\{}", place(folder), inner.replace('/', r"\"));
        let bash = format!(r"{}\bin\bash.exe", place(folder));
        for entry in [git.clone(), format!(r"{git}\"), format!("\"{git}\""), format!(" {git} "), format!(r".;;cmd;C:\missing;{git}")] {
            cases.push((entry, String::new(), String::new(), bash.clone()));
        }
        cases.push((git.replace('\\', "/"), String::new(), String::new(), bash.clone()));
        if Path::new(&share(&bash)).is_file() {
            cases.push((share(&git), String::new(), String::new(), share(&bash)));
        }
        cases.push((String::new(), bash.clone(), String::new(), bash.clone()));
        cases.push((String::new(), String::new(), place(folder), bash));
    }

    for script in &scripts {
        let text = fs::read_to_string(script).unwrap();
        let lookup = &text[text.find("function Find-GitBash").unwrap()..text.find("$start = New-Object").unwrap()];
        let probe = root.join("probe.ps1");
        let quoted = |text: &str| format!("'{}'", text.replace('\'', "''"));
        let mut lines = vec!["[Console]::OutputEncoding = [System.Text.Encoding]::UTF8".to_string()];
        for (path, git_bash, git_folder, _) in &cases {
            lines.push(format!("$env:PATH = {}; $env:CLAUDE_CODE_GIT_BASH_PATH = {}; $env:EXEPATH = {}", quoted(path), quoted(git_bash), quoted(git_folder)));
            lines.push(format!("{lookup}\n\"[$bash]\""));
        }
        fs::write(&probe, format!("\u{feff}{}", lines.join("\n"))).unwrap();
        let out = run_in(&root, &probe, &[], &[], "");
        let printed = String::from_utf8_lossy(&out.stdout);
        let found: Vec<String> = printed.lines().map(|line| line.trim_matches(['[', ']']).replace('/', r"\")).collect();
        assert_eq!(found.len(), cases.len(), "{out:?}");
        for (found, case) in found.iter().zip(&cases) {
            assert_eq!(found, &case.3, "{case:?}");
        }
    }
    fs::remove_dir_all(&root).unwrap();
}

#[cfg(not(windows))]
#[test]
fn shell_scripts_take_their_tools_only_from_full_paths() {
    use std::os::unix::fs::PermissionsExt;

    let root = temp_dir("tools");
    let (home, work) = (root.join("home"), root.join("work"));
    fs::create_dir_all(home.join(".fuyu")).unwrap();
    fs::create_dir_all(work.join("bin")).unwrap();
    install_agent_hook_scripts(&home).unwrap();
    let gemini = root.join("gemini");
    fs::create_dir_all(gemini.join("antigravity-cli")).unwrap();
    claude_statusline::install(&root.join("settings.json"), &home).unwrap();
    antigravity_statusline::install(&gemini, &home).unwrap();
    let remote = home.join("remote.sh");
    fs::write(&remote, super::remote_setup::REMOTE_APPROVAL_SCRIPT).unwrap();
    fs::write(home.join(".fuyu/approval-port"), format!("1 2 host {}\n", "a".repeat(64))).unwrap();
    for next in [claude_statusline::NEXT_FILE_NAME, antigravity_statusline::NEXT_FILE_NAME] {
        fs::write(home.join(next), "printf '%s' \"$PATH\"").unwrap();
    }
    let used = root.join("used");
    for tool in ["basename", "cat", "cp", "date", "dirname", "find", "mkdir", "mv", "ps", "rm", "sed", "stat", "tr", "uname"] {
        for folder in [&work, &work.join("bin")] {
            let path = folder.join(tool);
            fs::write(&path, format!("#!/bin/sh\necho {tool} >> '{}'\n", used.display())).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let input = json!({ "session_id": "s-1", "cwd": "work", "source": "startup" }).to_string();
    let statuslines = [claude_statusline::SCRIPT_FILE_NAME, antigravity_statusline::SCRIPT_FILE_NAME];
    for path in [".:bin:/usr/bin:/bin", ":/usr/bin::/bin:", "bin:./bin:../work:/usr/bin:/bin:."] {
        let variables = [("PATH", path), ("HOME", home.to_str().unwrap())];
        for script in statuslines {
            let out = run_in(&work, &home.join(script), &[], &variables, "{}");
            assert_eq!(String::from_utf8_lossy(&out.stdout), path, "the wrapped command keeps the path it was given: {out:?}");
        }
        for (script, args) in [
            (home.join(AGENT_RUNNING_SCRIPT_FILE_NAME), vec!["codex", "notification"]),
            (home.join(AGENT_SESSION_SCRIPT_FILE_NAME), vec!["codex", "start"]),
            (home.join(AGENT_STATUS_SCRIPT_FILE_NAME), vec!["codex", "completed"]),
            (home.join(super::AGENT_APPROVAL_SCRIPT_FILE_NAME), vec!["codex"]),
            (remote.clone(), vec!["claude/permission-request", "host", "5"]),
        ] {
            run_in(&work, &script, &args, &variables, &input);
        }
        assert_eq!(fs::read_to_string(&used).unwrap_or_default(), "", "{path}");
    }
    assert_eq!(names(&home.join("agent-notifications")).len(), 3);
    fs::remove_dir_all(&root).unwrap();
}
