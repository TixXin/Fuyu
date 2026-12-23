use std::{
    collections::HashSet,
    fs,
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    time::Duration,
};

use serde_json::{json, Value};

use super::antigravity_statusline::{NEXT_FILE_NAME, SCRIPT_FILE_NAME, SNAPSHOT_FILE_NAME};
use super::command_flags::CREATE_NO_WINDOW;
use super::{
    install_agent_hook_scripts, AGENT_RUNNING_SCRIPT_FILE_NAME, AGENT_SESSION_SCRIPT_FILE_NAME, AGENT_STATUS_FILE_NAME,
    AGENT_STATUS_SCRIPT_FILE_NAME,
};

fn app_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu 钩子&'x [{name}] {}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    install_agent_hook_scripts(&dir).unwrap();
    dir
}

fn quiet(command: &mut Command, flags: u32) -> &mut Command {
    command
        .env_remove("FUYU_AGENT_STATUS")
        .env_remove("FOCUSD_AGENT_STATUS_DIR")
        .env_remove("FOCUSD_AGENT_STATUS_PATH")
        .env_remove("CURSOR_VERSION")
        .env_remove("ORCA_AGENT_SESSION_ID")
        .creation_flags(flags)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
}

fn powershell(script: &Path, args: &[&str], flags: u32, input: &str) -> Output {
    let mut command = Command::new("powershell.exe");
    command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(script).args(args);
    feed(quiet(&mut command, flags).spawn().unwrap(), input).wait_with_output().unwrap()
}

fn feed(mut child: Child, input: &str) -> Child {
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    child
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_status_script_keeps_the_text_other_agents_saved() {
    let dir = app_dir("status");
    let path = dir.join(AGENT_STATUS_FILE_NAME);
    for name in ["中", "我的代理"] {
        let other = json!({ "phase": "running", "name": name, "title": "修复😀", "cwd": "D:\\项目", "updatedAt": 7 });
        fs::write(&path, json!({ "codex": { "phase": "running", "updatedAt": 5 }, "my-agent": other, "updatedAt": 7 }).to_string()).unwrap();
        let out = powershell(&dir.join(AGENT_STATUS_SCRIPT_FILE_NAME), &["claudeCode", "completed"], CREATE_NO_WINDOW, "");
        assert!(out.status.success(), "{out:?}");
        let status = read_json(&path);
        assert_eq!(status["my-agent"], other);
        assert_eq!(status["codex"]["phase"], json!("running"));
        assert_eq!(status["claudeCode"]["phase"], json!("completed"));
    }
    fs::remove_dir_all(&dir).unwrap();
}

fn private_lock(dir: &Path, test: &str) -> (PathBuf, String) {
    let name = format!("FocuSD.AgentStatus.test-{test}-{}", std::process::id());
    let script = dir.join(AGENT_STATUS_SCRIPT_FILE_NAME);
    let text = fs::read_to_string(&script).unwrap();
    fs::write(&script, text.replace("\"FocuSD.AgentStatus\"", &format!("\"{name}\""))).unwrap();
    (script, name)
}

fn hold_lock(name: &str, take: &str) -> Child {
    let mut command = Command::new("powershell.exe");
    command.env("LOCK", name).args([
        "-NoProfile",
        "-Command",
        &format!("$m = New-Object System.Threading.Mutex($false, $env:LOCK); {take}; [Console]::Out.WriteLine('ready'); [Console]::In.ReadLine()"),
    ]);
    let mut child = quiet(&mut command, CREATE_NO_WINDOW).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "ready");
    child
}

#[test]
fn the_status_script_still_saves_after_another_hook_was_killed_holding_the_lock() {
    let dir = app_dir("lock");
    let (script, name) = private_lock(&dir, "killed");
    let mut open = hold_lock(&name, "$null");
    let mut owner = hold_lock(&name, "$m.WaitOne() | Out-Null");
    owner.kill().unwrap();
    owner.wait().unwrap();
    let out = powershell(&script, &["codex", "completed"], CREATE_NO_WINDOW, "");
    open.kill().unwrap();
    open.wait().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(read_json(&dir.join(AGENT_STATUS_FILE_NAME))["codex"]["phase"], json!("completed"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_status_that_cannot_wait_for_the_lock_is_saved_by_the_next_hook() {
    let dir = app_dir("late");
    let (script, name) = private_lock(&dir, "late");
    let status = dir.join(AGENT_STATUS_FILE_NAME);
    let pending = || fs::read_dir(dir.join("agent-status-pending")).map(|entries| entries.count()).unwrap_or(0);
    let save = |provider: &str, phase: &str| {
        let out = powershell(&script, &[provider, phase], CREATE_NO_WINDOW, "");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };
    save("codex", "running");
    fs::write(dir.join("agent-claudeCode-running.flag"), "").unwrap();
    let mut owner = hold_lock(&name, "$m.WaitOne() | Out-Null");
    save("codex", "failed");
    save("codex", "completed");
    save("claudeCode", "completed");
    assert_eq!(read_json(&status)["codex"]["phase"], json!("running"));
    assert_eq!(pending(), 2, "one file for each agent");
    assert!(!dir.join("agent-claudeCode-running.flag").exists());
    let shown = super::read_agent_status_in(&dir);
    assert_eq!(shown.agents["codex"].phase, "completed");

    owner.kill().unwrap();
    owner.wait().unwrap();
    save("qwen", "completed");
    let saved = read_json(&status);
    for provider in ["codex", "claudeCode", "qwen"] {
        assert_eq!(saved[provider]["phase"], json!("completed"), "{provider}");
    }
    assert_eq!(pending(), 0);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_status_that_cannot_be_written_waits_and_leaves_no_temporary_file() {
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_SHARE_READ: u32 = 1;
    let dir = app_dir("temporary");
    let (script, _) = private_lock(&dir, "temporary");
    let status = dir.join(AGENT_STATUS_FILE_NAME);
    let pending_dir = dir.join("agent-status-pending");
    let temporary = |id: &str| dir.join(format!("agent-status.json.{id}.hook.tmp"));
    let old = [temporary("41"), dir.join("agent-status.json.hook.tmp"), pending_dir.join("my-agent-30-41.tmp")];
    let kept = [temporary("mine"), pending_dir.join("notes.tmp"), temporary("42")];
    fs::create_dir_all(&pending_dir).unwrap();
    for path in old.iter().chain(&kept) {
        fs::write(path, "x").unwrap();
        if *path != temporary("42") {
            let file = fs::File::options().append(true).open(path).unwrap();
            file.set_modified(std::time::SystemTime::now() - Duration::from_secs(7_200)).unwrap();
        }
    }
    let save = |phase: &str| {
        let out = powershell(&script, &["codex", phase], CREATE_NO_WINDOW, "");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };
    save("idle");
    assert!(old.iter().all(|path| !path.exists()));
    assert!(kept.iter().all(|path| path.exists()));

    let reader = fs::File::options().read(true).share_mode(FILE_SHARE_READ).open(&status).unwrap();
    save("completed");
    drop(reader);
    assert_eq!(read_json(&status)["codex"]["phase"], json!("idle"));
    assert_eq!(super::read_agent_status_in(&dir).agents["codex"].phase, "completed");
    let left = fs::read_dir(&dir).unwrap().filter(|entry| entry.as_ref().unwrap().file_name().to_string_lossy().ends_with(".hook.tmp")).count();
    assert_eq!(left, 2, "only the two that were kept above");
    save("failed");
    assert_eq!(read_json(&status)["codex"]["phase"], json!("failed"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn newer_pending_statuses_and_third_party_details_survive_older_writes() {
    let dir = app_dir("late-order");
    let (script, name) = private_lock(&dir, "late-order");
    let status = dir.join(AGENT_STATUS_FILE_NAME);
    let pending_dir = dir.join("agent-status-pending");
    fs::create_dir_all(&pending_dir).unwrap();
    let other = json!({
        "phase": "running",
        "name": "我的代理",
        "title": "修复😀",
        "cwd": "D:\\项目",
        "sessionsDir": "D:\\会话",
        "transcriptDir": "D:\\记录",
        "updatedAt": 7
    });
    fs::write(&status, json!({ "codex": { "phase": "idle", "updatedAt": 5 }, "my-agent": other, "updatedAt": 7 }).to_string()).unwrap();

    let future = super::snapshot::current_unix_millis() + 3_600_000;
    let newer_codex = pending_dir.join(format!("codex-{future}-999.json"));
    fs::write(&newer_codex, json!({ "phase": "completed", "updatedAt": future }).to_string()).unwrap();
    fs::write(pending_dir.join("my-agent-30-888.json"), json!({ "phase": "completed", "updatedAt": 30 }).to_string()).unwrap();

    let save = |provider: &str, phase: &str| {
        let out = powershell(&script, &[provider, phase], CREATE_NO_WINDOW, "");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };

    let mut owner = hold_lock(&name, "$m.WaitOne() | Out-Null");
    save("codex", "failed");
    assert!(newer_codex.is_file(), "older timed-out hook must not delete a newer pending file");
    assert_eq!(super::read_agent_status_in(&dir).agents["codex"].phase, "completed");

    owner.kill().unwrap();
    owner.wait().unwrap();

    save("codex", "running");
    let saved = read_json(&status);
    assert_eq!(saved["codex"]["phase"], json!("completed"));
    assert_eq!(saved["codex"]["updatedAt"], json!(future));
    assert_eq!(saved["updatedAt"], json!(future));
    assert_eq!(saved["my-agent"]["phase"], json!("completed"));
    assert_eq!(saved["my-agent"]["updatedAt"], json!(30));
    assert_eq!(saved["my-agent"]["name"], json!("我的代理"));
    assert_eq!(saved["my-agent"]["title"], json!("修复😀"));
    assert_eq!(saved["my-agent"]["cwd"], json!("D:\\项目"));
    assert_eq!(saved["my-agent"]["sessionsDir"], json!("D:\\会话"));
    assert_eq!(saved["my-agent"]["transcriptDir"], json!("D:\\记录"));
    assert_eq!(fs::read_dir(&pending_dir).unwrap().count(), 0);

    save("my-agent", "failed");
    save("codex", "failed");
    let saved = read_json(&status);
    assert_eq!(saved["codex"]["phase"], json!("failed"), "a status saved now replaces one stamped in the future");
    assert_eq!(saved["my-agent"]["phase"], json!("failed"));
    assert_eq!(saved["my-agent"]["name"], json!("我的代理"));
    assert_eq!(saved["my-agent"]["title"], json!("修复😀"));
    assert_eq!(saved["my-agent"]["cwd"], json!("D:\\项目"));
    assert_eq!(saved["my-agent"]["sessionsDir"], json!("D:\\会话"));
    assert_eq!(saved["my-agent"]["transcriptDir"], json!("D:\\记录"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn scripts_that_read_input_leave_the_terminals_code_page_alone() {
    let dir = app_dir("console");
    let input = dir.join("input.json");
    let code_pages_after = |script: &str, args: &str, text: &str| {
        fs::write(&input, text).unwrap();
        let line = format!(
            "chcp 437 >nul & powershell.exe -NoProfile -ExecutionPolicy Bypass -File \"{}\" {args} < \"{}\" & \
             powershell.exe -NoProfile -Command \"[Console]::InputEncoding.CodePage; [Console]::OutputEncoding.CodePage\"",
            dir.join(script).display(),
            input.display()
        );
        let mut command = Command::new("cmd.exe");
        command.raw_arg(format!("/d /s /c \"{line}\""));
        let out = quiet(&mut command, CREATE_NO_WINDOW).spawn().unwrap().wait_with_output().unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };

    let session = json!({ "session_id": "s-1", "cwd": "D:\\项目😀", "source": "startup" }).to_string();
    let after = code_pages_after(AGENT_SESSION_SCRIPT_FILE_NAME, "codex start", &session);
    assert_eq!(after.split_whitespace().collect::<Vec<_>>(), ["437", "437"]);
    assert_eq!(read_json(&dir.join("agent-sessions").join("s-1.json"))["cwd"], json!("D:\\项目😀"));

    let gemini = dir.join("gemini");
    fs::create_dir_all(gemini.join("antigravity-cli")).unwrap();
    super::antigravity_statusline::install(&gemini, &dir).unwrap();
    fs::write(dir.join(NEXT_FILE_NAME), "echo 状态行").unwrap();
    let line = json!({ "conversation_id": "对话", "context_window": { "context_window_size": 5 } }).to_string();
    let after = code_pages_after(SCRIPT_FILE_NAME, "", &line);
    let words: Vec<&str> = after.split_whitespace().collect();
    assert_eq!(words[words.len() - 2..], ["437", "437"]);
    assert!(words.len() > 2, "the wrapped status line is still shown");
    assert_eq!(fs::read_to_string(dir.join(SNAPSHOT_FILE_NAME)).unwrap(), line);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn hooks_that_fire_together_each_save_their_input() {
    let dir = app_dir("together");
    for (provider, event, folder) in [("codex", "notification", "agent-notifications"), ("trae", "running", "agent-trae")] {
        let children: Vec<Child> = (0..8)
            .map(|index| {
                let mut command = Command::new(dir.join(AGENT_RUNNING_SCRIPT_FILE_NAME));
                command.args([provider, event]);
                feed(quiet(&mut command, CREATE_NO_WINDOW).spawn().unwrap(), &json!({ "session_id": index }).to_string())
            })
            .collect();
        for child in children {
            assert!(child.wait_with_output().unwrap().status.success());
        }
        let names: Vec<PathBuf> = fs::read_dir(dir.join(folder)).unwrap().map(|entry| entry.unwrap().path()).collect();
        assert!(names.iter().all(|path| path.is_file() && path.extension().is_some_and(|extension| extension == "json")), "{names:?}");
        let saved: HashSet<i64> = names.iter().filter_map(|path| read_json(path)["session_id"].as_i64()).collect();
        assert_eq!(saved.len(), 8, "{provider}: {names:?}");
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn hooks_run_from_a_folder_named_like_an_environment_variable() {
    use super::codex_hooks::{agent_running_command, agent_running_command_with, agent_status_command};
    use super::harness::HookEnv;

    for name in ["a%TEMP%b", "100% %TEMP% c"] {
        let dir = std::env::temp_dir().join(format!("fuyu-percent-{}", std::process::id())).join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        install_agent_hook_scripts(&dir).unwrap();
        let running = dir.join(AGENT_RUNNING_SCRIPT_FILE_NAME);
        let status = dir.join(AGENT_STATUS_SCRIPT_FILE_NAME);
        let through_cmd = |command: &str| {
            let mut shell = Command::new("cmd.exe");
            shell.raw_arg(format!("/C {command}"));
            let out = feed(quiet(&mut shell, CREATE_NO_WINDOW).spawn().unwrap(), "{\"session_id\":\"s\"}\r\n").wait_with_output().unwrap();
            assert!(out.status.success() && out.stderr.is_empty(), "{command}: {out:?}");
        };
        through_cmd(&agent_running_command(&running, "codex"));
        assert!(dir.join("agent-codex-running.flag").is_file(), "{name}");
        through_cmd(&agent_status_command(&status, "codex", "completed"));
        assert_eq!(read_json(&dir.join(AGENT_STATUS_FILE_NAME))["codex"]["phase"], json!("completed"), "{name}");
        through_cmd(&agent_running_command_with(&running, "codex", "notification"));
        assert_eq!(fs::read_dir(dir.join("agent-notifications")).unwrap().count(), 1, "{name}");

        let config = super::copilot_hooks::hooks_config(&HookEnv { home_dir: &dir, running_script: &running, status_script: &status });
        let mut shell = Command::new("powershell.exe");
        shell.args(["-NoProfile", "-Command", config["hooks"]["UserPromptSubmit"][0]["powershell"].as_str().unwrap()]);
        let out = feed(quiet(&mut shell, CREATE_NO_WINDOW).spawn().unwrap(), "{}\r\n").wait_with_output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert!(dir.join("agent-copilot-running.flag").is_file(), "{name}");
        fs::remove_dir_all(&dir).unwrap();
    }
}

fn as_codex_runs_it(shell: &str, command: &str) -> Command {
    let mut started = Command::new(shell);
    if shell == "cmd.exe" {
        started.raw_arg(format!("/C \"{command}\""));
    } else {
        started.args(["-NoProfile", "-Command", &format!("{command}\nif ($?) {{ exit 0 }}\nif ($LASTEXITCODE) {{ exit $LASTEXITCODE }}\nexit 1")]);
    }
    started
}

fn echo_scripts(dir: &Path) -> (PathBuf, PathBuf) {
    fs::create_dir_all(dir).unwrap();
    let running = dir.join(AGENT_RUNNING_SCRIPT_FILE_NAME);
    let status = dir.join(AGENT_STATUS_SCRIPT_FILE_NAME);
    let echo = "[IO.File]::WriteAllText($env:FUYU_TEST_ARGS, $args -join ' ')\n$out = [Console]::OpenStandardOutput()\n[Console]::OpenStandardInput().CopyTo($out)\n$out.Flush()\n";
    for script in [&status, &dir.join(super::AGENT_APPROVAL_SCRIPT_FILE_NAME)] {
        fs::write(script, echo).unwrap();
    }
    fs::write(&running, "@echo off\r\n>\"%FUYU_TEST_ARGS%\" echo %*\r\nfindstr \"^\"\r\n").unwrap();
    (running, status)
}

fn assert_each_runs(root: &Path, shell: &str, commands: &[(String, String)], start: impl Fn(&str) -> Command) {
    let input = json!({ "session_id": "s-1", "cwd": "D:\\项目😀", "note": "a & b | \"c\" 'd' %TEMP%" }).to_string();
    let started: Vec<_> = commands
        .iter()
        .enumerate()
        .map(|(at, (command, args))| {
            let saved = root.join(format!("ran-{at}.txt"));
            let _ = fs::remove_file(&saved);
            let mut run = start(command);
            run.env("FUYU_TEST_ARGS", &saved);
            (feed(quiet(&mut run, CREATE_NO_WINDOW).spawn().unwrap(), &input), saved, command, args)
        })
        .collect();
    for (child, saved, command, args) in started {
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{shell}: {command}: {out:?}");
        assert_eq!(fs::read_to_string(&saved).unwrap_or_default().trim(), *args, "{shell}: {command}: {out:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), input, "{shell}: {command}");
    }
}

fn assert_silent(shell: &str, mut run: Command) {
    let out = quiet(&mut run, CREATE_NO_WINDOW).output().unwrap();
    assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty(), "{shell}: a missing script stays silent: {out:?}");
}

fn installed_shells() -> Vec<String> {
    let found = |name: &str| {
        let out = Command::new("where.exe").arg(name).output().unwrap();
        String::from_utf8_lossy(&out.stdout).lines().next().map(|line| line.trim().to_string()).filter(|_| out.status.success())
    };
    let git_bash = found("git.exe").and_then(|git| {
        Path::new(&git).ancestors().map(|dir| dir.join("bin").join("bash.exe")).find(|bash| bash.is_file())
    });
    ["cmd.exe", "powershell.exe"]
        .map(String::from)
        .into_iter()
        .chain(found("pwsh.exe").map(|_| "pwsh.exe".to_string()))
        .chain(git_bash.map(|bash| bash.to_string_lossy().into_owned()))
        .collect()
}

fn as_agents_run_it(shell: &str, command: &str) -> Command {
    if !shell.ends_with("bash.exe") {
        return as_codex_runs_it(shell, command);
    }
    let mut run = Command::new(shell);
    run.args(["-c", command]);
    run
}

const AWKWARD_FOLDERS: [&str; 4] = ["plain", "R&D$HOME", "a(1)b^c!d!", "R & D it's 中文 %TEMP% (1)"];

#[test]
fn codex_and_cursor_hooks_run_in_every_shell_that_may_start_them() {
    use super::codex_hooks::{any_shell_script_command, build_codex_hook_block};

    let root = std::env::temp_dir().join(format!("fuyu-any-shell-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let shells = installed_shells();
    for name in AWKWARD_FOLDERS {
        let (running, status) = echo_scripts(&root.join(name));
        let block: toml::Table = build_codex_hook_block(&running, &status, false).parse().unwrap();
        let hook = |event: &str, at: usize| block["hooks"][event][0]["hooks"][at]["command_windows"].as_str().unwrap().to_string();
        let commands = [
            (hook("UserPromptSubmit", 0), "codex"),
            (hook("Stop", 0), "codex completed"),
            (hook("PermissionRequest", 0), "codex notification"),
            (hook("PermissionRequest", 1), "codex permission"),
            (any_shell_script_command(&status, &["cursor", "running"]), "cursor running"),
        ]
        .map(|(command, args)| (command, args.to_string()));
        for shell in &shells {
            assert_each_runs(&root, shell, &commands, |command| as_agents_run_it(shell, command));
        }
        fs::remove_file(&running).unwrap();
        for shell in &shells {
            assert_silent(shell, as_agents_run_it(shell, &commands[0].0));
        }
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn hooks_of_agents_that_do_not_use_cmd_run_in_the_shells_they_use() {
    use super::harness::HookEnv;
    use super::{claude_compat, codebuddy, droid, grok, qoder, qwen, trae, workbuddy, zcode};

    let root = std::env::temp_dir().join(format!("fuyu-agent-shells-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let shells = installed_shells();
    for name in AWKWARD_FOLDERS {
        let dir = root.join(name);
        let (running, status) = echo_scripts(&dir);
        let env = HookEnv { home_dir: &dir, running_script: &running, status_script: &status };
        let compat = |spec| claude_compat::hook_entries(spec, &env);
        let hooks = |entries: Vec<(&'static str, Value)>| entries.into_iter().map(|(_, entry)| entry["hooks"][0].clone()).collect::<Vec<_>>();
        let text = |hook: &Value| hook["command"].as_str().unwrap().to_string();
        let expected = |provider: &str, hooks: &[Value]| -> Vec<(String, String)> {
            let mut seen = HashSet::new();
            hooks
                .iter()
                .map(text)
                .filter(|command| seen.insert(command.clone()))
                .map(|command| {
                    let rest = command.rsplit_once(provider).unwrap().1;
                    let args = format!("{provider}{}", rest.split(['"', '\'', ')', '}']).next().unwrap().trim_end());
                    (command, args)
                })
                .collect()
        };

        let any = [
            ("codebuddy", hooks(compat(&codebuddy::SPEC))),
            ("workbuddy", hooks(workbuddy::hook_entries(&env))),
            ("qoder", hooks(compat(&qoder::SPEC))),
            ("trae", hooks(trae::hook_entries(&trae::TRAE, &env))),
            ("traeCn", hooks(trae::hook_entries(&trae::TRAE_CN, &env))),
            ("grok", hooks(grok::hook_entries(&env))),
        ];
        let mut commands = Vec::new();
        for (provider, hooks) in &any {
            assert!(hooks.iter().all(|hook| hook.get("shell").is_none()), "{provider}");
            let found = expected(provider, hooks);
            assert!(found.iter().any(|(_, args)| args == provider || args.ends_with(" running")), "{provider}: {found:?}");
            assert!(found.iter().any(|(_, args)| *args == format!("{provider} completed")), "{provider}: {found:?}");
            commands.extend(found);
        }
        for shell in shells.iter().filter(|_| name == "plain") {
            for some in commands.chunks(8) {
                assert_each_runs(&root, shell, some, |command| as_agents_run_it(shell, command));
            }
        }

        let qwen = hooks(compat(&qwen::SPEC));
        assert!(qwen.iter().all(|hook| hook.get("shell").is_none()));
        assert!(name != "plain" || qwen.iter().all(|hook| !text(hook).contains(['"', '\''])), "{qwen:?}");
        for shell in &shells {
            assert_each_runs(&root, shell, &expected("qwen", &qwen), |command| as_agents_run_it(shell, command));
        }

        for hook in hooks(zcode::hook_entries(&env)).into_iter().chain(hooks(compat(&droid::SPEC))) {
            assert!(text(&hook).contains(r"\cmd.exe /d ") && hook.get("shell").is_none(), "{hook}");
        }
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn hook_commands_name_windows_programs_by_their_full_path() {
    use super::harness::HookEnv;
    use super::{antigravity_plugin, claude_compat, codebuddy, codex_hooks, cursor, droid_hooks, grok, kimi_hooks, qoder, qwen, trae, workbuddy, zcode};

    for dir in [r"C:\data", r"C:\a%TEMP%b"].map(Path::new) {
        let running = dir.join(AGENT_RUNNING_SCRIPT_FILE_NAME);
        let status = dir.join(AGENT_STATUS_SCRIPT_FILE_NAME);
        let env = HookEnv { home_dir: dir, running_script: &running, status_script: &status };
        let written = [
            ("codex", codex_hooks::build_codex_hook_block(&running, &status, false)),
            ("kimi", kimi_hooks::hook_block(&running, &status)),
            ("antigravity", antigravity_plugin::hook_group(&env).to_string()),
            ("cursor", json!(cursor::entries(&env)).to_string()),
            ("zcode", json!(zcode::hook_entries(&env)).to_string()),
            ("droid", json!(droid_hooks::hook_entries(&env)).to_string()),
            ("workbuddy", json!(workbuddy::hook_entries(&env)).to_string()),
            ("trae", json!(trae::hook_entries(&trae::TRAE, &env)).to_string()),
            ("trae cn", json!(trae::hook_entries(&trae::TRAE_CN, &env)).to_string()),
            ("grok", json!(grok::hook_entries(&env)).to_string()),
            ("codebuddy", json!(claude_compat::hook_entries(&codebuddy::SPEC, &env)).to_string()),
            ("qoder", json!(claude_compat::hook_entries(&qoder::SPEC, &env)).to_string()),
            ("qwen", json!(claude_compat::hook_entries(&qwen::SPEC, &env)).to_string()),
        ];
        for (agent, text) in written {
            for program in ["cmd.exe", "powershell.exe"] {
                for (at, _) in text.match_indices(program) {
                    assert!(text[..at].ends_with(['\\', '/']), "{agent}: {}", &text[at.saturating_sub(40)..at + 40]);
                }
            }
            assert!(text.contains("powershell.exe"), "{agent}: {text}");
        }
    }
}
