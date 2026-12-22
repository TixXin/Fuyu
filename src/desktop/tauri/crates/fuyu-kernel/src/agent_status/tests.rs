use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use serde_json::json;

use super::notifications::WaitingNotifications;
use super::title::*;

#[test]
fn codex_runs_async_hooks_from_0_148() {
    use super::codex_version::{rollout_cli_version, runs_async_hooks};

    let meta = json!({"type": "session_meta", "payload": {"id": "01a1", "cli_version": "0.148.0"}}).to_string();
    assert_eq!(rollout_cli_version(&meta).as_deref(), Some("0.148.0"));
    assert_eq!(rollout_cli_version(r#"{"type":"turn_context","payload":{"cli_version":"1.0.0"}}"#), None);
    assert_eq!(rollout_cli_version(r#"{"type":"session_meta","payload":{"id":"x"}}"#), None);

    assert_eq!(runs_async_hooks("0.147.0"), Some(false));
    assert_eq!(runs_async_hooks("0.148.0"), Some(true));
    assert_eq!(runs_async_hooks("0.149.0-alpha.2"), Some(true));
    assert_eq!(runs_async_hooks("1.0.0"), Some(true));
    assert_eq!(runs_async_hooks("dev"), None);
}

fn first_prompt(transcript: &str) -> Option<String> {
    transcript.lines().find_map(user_prompt_in_record)
}

fn line(value: serde_json::Value) -> String {
    format!("{value}\n")
}

fn user_line(content: serde_json::Value) -> String {
    line(json!({"type": "user", "message": {"role": "user", "content": content}}))
}

#[test]
fn first_prompt_skips_system_records_and_command_output() {
    let transcript = [
        line(json!({"type": "user", "isMeta": true, "message": {"content": "<local-command-caveat>x"}})),
        user_line(json!("<command-name>/model</command-name>")),
        user_line(json!("<local-command-stdout>Set model</local-command-stdout>")),
        user_line(json!([{"type": "tool_result", "content": "ok"}])),
        user_line(json!([{"type": "text", "text": "[Image #2] 展开后的最小化"}, {"type": "image"}])),
        user_line(json!("later prompt")),
    ]
    .concat();
    assert_eq!(first_prompt(&transcript).as_deref(), Some("展开后的最小化"));
}

#[test]
fn prompt_titles_drop_wrappers_but_keep_text() {
    assert_eq!(
        prompt_title("  <pasted_content id=\"2373\">\n继续重构 Phase 4\n</pasted_content>")
            .as_deref(),
        Some("继续重构 Phase 4")
    );
    assert_eq!(
        prompt_title("if a < b > c [Image #x]").as_deref(),
        Some("if a < b > c [Image #x]")
    );
    assert_eq!(prompt_title("<tag></tag> [Image #1]"), None);
}

#[test]
fn titles_are_cut_by_characters() {
    let title = display_title(&"标".repeat(TITLE_MAX_CHARS + 5)).unwrap();
    assert_eq!(title.chars().count(), TITLE_MAX_CHARS);
    assert!(title.ends_with('…'));
    assert_eq!(
        display_title(&"😀".repeat(TITLE_MAX_CHARS))
            .unwrap()
            .chars()
            .count(),
        TITLE_MAX_CHARS
    );
    assert_eq!(display_title(" \n\t "), None);
}

#[cfg(windows)]
#[test]
fn codex_index_and_folder_titles() {
    let index = [
        line(json!({"id": "a", "thread_name": "旧名字"})),
        line(json!({"id": "b", "thread_name": "别的会话"})),
        line(json!({"id": "a", "thread_name": "恢复 Windows 发布机环境"})),
    ]
    .concat();
    assert_eq!(
        codex_thread_name(&index, "a").as_deref(),
        Some("恢复 Windows 发布机环境")
    );
    assert_eq!(codex_thread_name(&index, "missing"), None);

    assert_eq!(
        folder_title(r"E:\Projects\fuyu\").as_deref(),
        Some("fuyu")
    );
    assert_eq!(folder_title("/home/me/repo").as_deref(), Some("repo"));
    assert_eq!(folder_title(r"C:\"), None);
}

fn temp_dirs() -> (PathBuf, PathBuf) {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let base = std::env::temp_dir().join(format!(
        "fuyu-title-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&base);
    let (home, app) = (base.join("home"), base.join("app"));
    fs::create_dir_all(home.join(".claude").join("projects").join("E--p")).unwrap();
    fs::create_dir_all(home.join(".codex")).unwrap();
    fs::create_dir_all(&app).unwrap();
    (home, app)
}

#[test]
fn first_prompt_uses_slash_command_arguments_and_drops_headings() {
    let transcript = [
        user_line(json!("<command-name>/model</command-name>\n<command-message>model</command-message>\n<command-args></command-args>")),
        user_line(json!("<command-name>/goal</command-name>\n<command-message>goal</command-message>\n<command-args># 目标：按重构计划完成结构重构</command-args>")),
        user_line(json!("later prompt")),
    ]
    .concat();
    assert_eq!(
        first_prompt(&transcript).as_deref(),
        Some("目标：按重构计划完成结构重构")
    );
    assert_eq!(
        prompt_title("## 任务：继续适配").as_deref(),
        Some("任务：继续适配")
    );
    let image_only = [
        user_line(json!([{"type": "text", "text": "[Image #1]"}])),
        user_line(json!("下一句")),
    ]
    .concat();
    assert_eq!(first_prompt(&image_only).as_deref(), Some("下一句"));
}

#[cfg(windows)]
#[test]
fn session_windows_are_matched_by_folder_and_title() {
    use super::window_focus::{app_name, best_window, SessionHints, WindowCandidate};

    let window = |title: &str, app: &str| WindowCandidate {
        title: title.to_string(),
        app: app.to_string(),
    };
    let windows = vec![
        window("fuyu settings regression - Google Chrome", "chrome"),
        window("README.md - code - Visual Studio Code", "code"),
        window(
            "message_window.rs - fuyu - Visual Studio Code",
            "code",
        ),
        window("✳ 插件市场功能", "windowsterminal"),
        window("PS E:\\Projects\\MioPicFlow>", "windowsterminal"),
        window("Codex", "codex"),
    ];
    let find = |folder: Option<&str>, title: Option<&str>, is_codex: bool| {
        best_window(
            &windows,
            &SessionHints {
                folder,
                ancestors: &[],
                title,
                is_codex,
            },
        )
    };

    assert_eq!(
        find(Some("fuyu"), Some("插件市场功能"), false),
        Some(3)
    );
    assert_eq!(find(None, Some("插件市场…"), false), Some(3));
    assert_eq!(find(Some("fuyu"), Some("别的标题"), false), Some(2));
    assert_eq!(find(Some("code"), None, false), Some(1));
    assert_eq!(find(Some("MioPicFlow"), None, false), Some(4));
    assert_eq!(find(Some("elsewhere"), None, true), Some(5));
    assert_eq!(find(Some("elsewhere"), None, false), None);
    assert_eq!(find(None, Some("x"), false), None);

    assert_eq!(
        app_name(r"C:\Program Files\Microsoft VS Code\Code.exe"),
        "code"
    );
    assert_eq!(app_name(r"C:\x\WindowsTerminal.exe"), "windowsterminal");
}

#[test]
fn claude_session_tail_gives_state_model_and_latest_reply() {
    use super::sessions::{claude_model_label, parse_claude_tail, TurnState};

    let assistant = |stop: Option<&str>, content: serde_json::Value| {
        line(
            json!({"type": "assistant", "sessionId": "s1", "cwd": "E:\\p", "effort": "medium",
            "message": {"model": "group/auto-claude-opus-5-5", "stop_reason": stop, "content": content}}),
        )
    };
    let text = |text: &str| json!([{"type": "text", "text": text}]);
    let tool = json!([{"type": "tool_use", "name": "Bash"}]);

    let working = [
        line(json!({"type": "ai-title", "aiTitle": "设置界面完善思路"})),
        assistant(Some("tool_use"), text("先看一下  现有代码。")),
        assistant(Some("tool_use"), tool.clone()),
    ]
    .concat();
    let parsed = parse_claude_tail(&working);
    assert_eq!(parsed.state, TurnState::Working);
    assert_eq!(parsed.session_id.as_deref(), Some("s1"));
    assert_eq!(parsed.cwd.as_deref(), Some(r"E:\p"));
    assert_eq!(parsed.title.as_deref(), Some("设置界面完善思路"));
    assert_eq!(parsed.model.as_deref(), Some("Opus 5.5"));
    assert_eq!(parsed.effort.as_deref(), Some("medium"));
    assert_eq!(parsed.last_message.as_deref(), Some("先看一下 现有代码。"));

    let done = [working.clone(), assistant(Some("end_turn"), text("做完了"))].concat();
    assert_eq!(parse_claude_tail(&done).state, TurnState::Done);
    assert_eq!(
        parse_claude_tail(&done).last_message.as_deref(),
        Some("做完了")
    );
    assert_eq!(parse_claude_tail(&done).reply_marker, None);
    let asked = [working.clone(), assistant(Some("end_turn"), text("要用哪个方案？\n\n↩"))].concat();
    let parsed = parse_claude_tail(&asked);
    assert_eq!((parsed.reply_marker, parsed.last_message.as_deref()), (Some("yourTurn"), Some("要用哪个方案？")));

    let interrupted = [
        working.clone(),
        user_line(json!([{"type": "text", "text": "[Request interrupted by user]"}])),
    ]
    .concat();
    assert_eq!(parse_claude_tail(&interrupted).state, TurnState::Done);
    let new_prompt = [done.clone(), user_line(json!("再改一下"))].concat();
    assert_eq!(parse_claude_tail(&new_prompt).state, TurnState::Working);

    let failed = [
        working,
        line(json!({"type": "assistant", "isApiErrorMessage": true,
            "message": {"model": "<synthetic>", "content": [{"type": "text", "text": "API Error"}]}})),
    ]
    .concat();
    let parsed = parse_claude_tail(&failed);
    assert_eq!(parsed.state, TurnState::Failed);
    assert_eq!(parsed.model.as_deref(), Some("Opus 5.5"));

    assert_eq!(
        claude_model_label("claude-sonnet-5-5-20261001"),
        "Sonnet 5.5"
    );
    assert_eq!(claude_model_label("claude-haiku-5-5"), "Haiku 5.5");
    assert_eq!(claude_model_label("gpt-6-astra"), "gpt-6-astra");
}

#[test]
fn session_tails_give_the_permission_mode_and_running_subagents() {
    use super::sessions::{parse_claude_tail, parse_codex_tail};

    let line = |value: serde_json::Value| value.to_string();
    let prompt = line(json!({ "type": "user", "permissionMode": "bypassPermissions", "message": { "role": "user", "content": "重构设置页" } }));
    let calls = line(json!({ "type": "assistant", "message": { "model": "claude-opus-5-5", "content": [
        { "type": "tool_use", "id": "a1", "name": "Agent", "input": { "description": "查样式" } },
        { "type": "tool_use", "id": "a2", "name": "Task", "input": { "description": "查文案" } },
        { "type": "tool_use", "id": "b1", "name": "Bash", "input": { "command": "ls" } },
    ] } }));
    let one_answered = line(json!({ "type": "user", "message": { "role": "user", "content": [
        { "type": "tool_result", "tool_use_id": "a1", "content": "done" },
        { "type": "tool_result", "tool_use_id": "b1", "content": "ok" },
    ] } }));
    let parsed = parse_claude_tail(&[prompt.clone(), calls.clone(), one_answered.clone()].join("\n"));
    assert_eq!(parsed.permission_mode, Some("bypass"));
    assert_eq!(parsed.subagents, 1);
    let next = line(json!({ "type": "user", "permissionMode": "default", "message": { "role": "user", "content": "继续" } }));
    let parsed = parse_claude_tail(&[prompt, calls, one_answered, next].join("\n"));
    assert_eq!((parsed.permission_mode, parsed.subagents), (Some("default"), 0));
    let done = line(json!({ "type": "assistant", "message": { "model": "claude-opus-5-5", "stop_reason": "end_turn", "content": [
        { "type": "tool_use", "id": "a3", "name": "Agent", "input": {} },
    ] } }));
    assert_eq!(parse_claude_tail(&done).subagents, 0);
    assert_eq!(parse_claude_tail(&done).permission_mode, None);

    let context = |approval: &str, sandbox: &str| {
        line(json!({ "type": "turn_context", "payload": { "model": "gpt-5", "approval_policy": approval, "sandbox_policy": { "type": sandbox } } }))
    };
    assert_eq!(parse_codex_tail(&context("never", "danger-full-access")).permission_mode, Some("bypass"));
    assert_eq!(parse_codex_tail(&context("never", "workspace-write")).permission_mode, Some("auto"));
    assert_eq!(parse_codex_tail(&context("on-request", "workspace-write")).permission_mode, Some("default"));
    let reviewed = |reviewer: &str, sandbox: &str| {
        line(json!({ "type": "turn_context", "payload": { "approval_policy": "on-request", "approvals_reviewer": reviewer, "sandbox_policy": { "type": sandbox } } }))
    };
    assert_eq!(parse_codex_tail(&reviewed("auto_review", "workspace-write")).permission_mode, Some("auto"));
    assert_eq!(parse_codex_tail(&reviewed("auto_review", "danger-full-access")).permission_mode, Some("bypass"));
    assert_eq!(parse_codex_tail(&reviewed("user", "workspace-write")).permission_mode, Some("default"));
}

#[test]
fn codex_session_tail_and_meta() {
    use super::sessions::{codex_user_prompt, parse_codex_meta, parse_codex_tail, TurnState};

    let event = |payload: serde_json::Value| line(json!({"type": "event_msg", "payload": payload}));
    let tail = [
        line(json!({"type": "turn_context", "payload": {"model": "gpt-6-astra", "effort": "high", "cwd": "E:\\Projects\\MioPicFlow"}})),
        event(json!({"type": "user_message", "message": "排查网络"})),
        event(json!({"type": "task_started"})),
        event(json!({"type": "agent_message", "message": "关闭系统代理后恢复了。"})),
    ]
    .concat();
    let parsed = parse_codex_tail(&tail);
    assert_eq!(parsed.state, TurnState::Working);
    assert_eq!(parsed.model.as_deref(), Some("gpt-6-astra"));
    assert_eq!(parsed.effort.as_deref(), Some("high"));
    assert_eq!(parsed.cwd.as_deref(), Some(r"E:\Projects\MioPicFlow"));
    assert_eq!(
        parsed.last_message.as_deref(),
        Some("关闭系统代理后恢复了。")
    );

    let done = [
        tail.clone(),
        event(json!({"type": "task_complete", "last_agent_message": "完成", "error": null})),
    ]
    .concat();
    assert_eq!(parse_codex_tail(&done).state, TurnState::Done);
    assert_eq!(
        parse_codex_tail(&done).last_message.as_deref(),
        Some("完成")
    );
    let marked = [tail.clone(), event(json!({"type": "task_complete", "last_agent_message": "后台在跑测试。\n⋯", "error": null}))].concat();
    let parsed = parse_codex_tail(&marked);
    assert_eq!((parsed.reply_marker, parsed.last_message.as_deref()), (Some("background"), Some("后台在跑测试。")));
    let failed = [
        tail,
        event(
            json!({"type": "task_complete", "last_agent_message": null, "error": {"message": "x"}}),
        ),
    ]
    .concat();
    assert_eq!(parse_codex_tail(&failed).state, TurnState::Failed);

    let meta =
        json!({"type": "session_meta", "payload": {"id": "01a1", "cwd": "E:\\p"}}).to_string();
    assert_eq!(
        parse_codex_meta(&meta),
        Some(("01a1".to_string(), Some(r"E:\p".to_string())))
    );
    assert_eq!(parse_codex_meta("{\"type\":\"turn_context\"}"), None);
    let thread = |source: serde_json::Value| {
        json!({"type": "session_meta", "payload": {"id": "02b2", "session_id": "01a1", "cwd": "E:\\p", "source": source}})
            .to_string()
    };
    let spawned = json!({"subagent": {"thread_spawn": {"parent_thread_id": "01a1", "depth": 1}}});
    assert_eq!(parse_codex_meta(&thread(spawned)), None);
    assert_eq!(parse_codex_meta(&thread(json!({"subagent": "review"}))), None);
    assert_eq!(parse_codex_meta(&thread(json!({"internal": "guardian"}))), None);
    assert_eq!(parse_codex_meta(&thread(json!("cli"))).map(|meta| meta.0).as_deref(), Some("02b2"));
    assert_eq!(
        codex_user_prompt(&event(
            json!({"type": "user_message", "message": "# 恢复发布机环境"})
        ))
        .as_deref(),
        Some("恢复发布机环境")
    );
}

#[test]
fn codex_0173_session_tail_and_prompt_title() {
    use super::sessions::{codex_user_prompt, parse_codex_tail, TurnState};

    let injected_user = line(json!({
        "type": "response_item",
        "timestamp": "2026-12-15T08:00:00Z",
        "payload": {
            "type": "message",
            "role": "user",
            "content": [
                {"type": "input_text", "text": "# AGENTS.md instructions for /work/demo\n\n<INSTRUCTIONS>\nrules\n</INSTRUCTIONS>"},
                {"type": "input_text", "text": "<environment_context>\n<cwd>/work/demo</cwd>\n</environment_context>"}
            ]
        }
    }));
    let developer_msg = line(json!({
        "type": "response_item",
        "timestamp": "2026-12-15T08:00:00Z",
        "payload": {
            "type": "message",
            "role": "developer",
            "content": [{"type": "input_text", "text": "internal developer prompt"}]
        }
    }));
    let real_user = line(json!({
        "type": "response_item",
        "timestamp": "2026-12-15T08:00:01Z",
        "payload": {
            "type": "message",
            "role": "user",
            "content": [{"type": "input_text", "text": "# 检查新版日志格式"}]
        }
    }));
    let user_item_completed = line(json!({
        "type": "event_msg",
        "timestamp": "2026-12-15T08:00:01Z",
        "payload": {
            "type": "item_completed",
            "item": {
                "type": "UserMessage",
                "content": [{"type": "text", "text": "# 检查新版日志格式"}]
            }
        }
    }));
    assert_eq!(codex_user_prompt(&injected_user), None);
    assert_eq!(codex_user_prompt(&developer_msg), None);
    assert_eq!(codex_user_prompt(&real_user).as_deref(), Some("检查新版日志格式"));
    assert_eq!(codex_user_prompt(&user_item_completed).as_deref(), Some("检查新版日志格式"));

    let active_tail = [
        line(json!({"type": "event_msg", "timestamp": "2026-12-15T08:00:00Z", "payload": {"type": "task_started"}})),
        developer_msg,
        injected_user,
        line(json!({"type": "turn_context", "timestamp": "2026-12-15T08:00:00Z", "payload": {"model": "gpt-5.4-codex", "effort": "high", "cwd": "/work/demo"}})),
        real_user,
        user_item_completed,
        line(json!({
            "type": "response_item",
            "timestamp": "2026-12-15T08:00:02Z",
            "payload": {
                "type": "message",
                "role": "assistant",
                "phase": "commentary",
                "content": [{"type": "output_text", "text": "正在查看记录结构。"}]
            }
        })),
    ]
    .concat();
    let active = parse_codex_tail(&active_tail);
    assert_eq!(active.state, TurnState::Working);
    assert_eq!(active.last_prompt.as_deref(), Some("检查新版日志格式"));
    assert_eq!(active.last_message.as_deref(), Some("正在查看记录结构。"));
    assert_eq!(active.model.as_deref(), Some("gpt-5.4-codex"));
    assert_eq!(active.effort.as_deref(), Some("high"));

    let done_tail = [
        active_tail,
        line(json!({
            "type": "response_item",
            "timestamp": "2026-12-15T08:00:05Z",
            "payload": {
                "type": "message",
                "role": "assistant",
                "phase": "final_answer",
                "content": [{"type": "output_text", "text": "已经完成核对。\n\n✓"}]
            }
        })),
        line(json!({"type": "event_msg", "timestamp": "2026-12-15T08:00:06Z", "payload": {"type": "task_complete", "error": null}})),
    ]
    .concat();
    let done = parse_codex_tail(&done_tail);
    assert_eq!(done.state, TurnState::Done);
    assert_eq!(done.last_prompt.as_deref(), Some("检查新版日志格式"));
    assert_eq!(done.last_message.as_deref(), Some("已经完成核对。"));
    assert_eq!(done.reply_marker, Some("done"));
}

#[test]
fn session_phase_turns_stale_after_the_limit() {
    use super::sessions::{session_phase, TurnState};
    assert_eq!(session_phase(TurnState::Working, 1_000, 600_000), "running");
    assert_eq!(session_phase(TurnState::Working, 600_000, 600_000), "stale");
    assert_eq!(session_phase(TurnState::Done, 1, 600_000), "completed");
    assert_eq!(session_phase(TurnState::Unknown, 1, 600_000), "completed");
    assert_eq!(session_phase(TurnState::Failed, 1, 600_000), "failed");
    assert_eq!(session_phase(TurnState::AwaitingUser, 600_000, 600_000), "waiting");
}

#[test]
fn a_session_compacts_from_pre_compact_until_post_compact() {
    use super::markers::CLAUDE_CODE_NOTIFICATION_FILE_NAME;
    use super::notifications::{compacting_sessions, compaction_event, waiting_notifications};
    use super::snapshot::current_unix_millis;

    assert_eq!(compaction_event(r#"{"hook_event_name":"PreCompact","session_id":"s1","trigger":"auto"}"#), Some(("s1".to_string(), true)));
    assert_eq!(compaction_event(r#"{"hook_event_name":"PostCompact","session_id":"s1"}"#), Some(("s1".to_string(), false)));
    assert_eq!(compaction_event(r#"{"hook_event_name":"Notification","session_id":"s1"}"#), None);

    let (_home, app) = temp_dirs();
    let file = app.join(CLAUDE_CODE_NOTIFICATION_FILE_NAME);
    let save = |text: &str| {
        fs::write(&file, text).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let now = current_unix_millis();
    save(r#"{"hook_event_name":"PreCompact","session_id":"compact-a","trigger":"manual"}"#);
    assert!(compacting_sessions(&app, now).contains_key("compact-a"));
    assert!(!waiting_notifications(&app).contains_key("compact-a"));
    assert!(!compacting_sessions(&app, now + 11 * 60 * 1000).contains_key("compact-a"));
    save(r#"{"hook_event_name":"PostCompact","session_id":"compact-a","trigger":"manual" }"#);
    assert!(!compacting_sessions(&app, now).contains_key("compact-a"));
}

#[test]
fn background_tasks_of_the_newest_turn_count_until_they_end() {
    use super::sessions::{parse_claude_tail, TurnState};
    let started = |id: &str| {
        line(json!({"type": "user", "sessionId": "s", "message": {"content": [{"type": "tool_result", "tool_use_id": id,
            "content": format!("Command running in background with ID: {id}. Output is being written to: x")}]}}))
    };
    let done = line(json!({"type": "assistant", "sessionId": "s", "message": {"model": "claude-opus-5-5", "stop_reason": "end_turn",
        "content": [{"type": "text", "text": "测试在后台跑，跑完我再看。"}]}}));
    let notified = |id: &str| line(json!({"type": "queue-operation", "operation": "enqueue",
        "content": format!("<task-notification>\n<task-id>{id}</task-id>\n<status>completed</status>\n</task-notification>")}));
    let prompt = |text: &str| user_line(json!(text));
    let tail = |parts: &[String]| parts.concat();

    let running = parse_claude_tail(&tail(&[prompt("跑测试"), started("b1"), done.clone()]));
    assert_eq!((running.state, running.background_tasks), (TurnState::Done, 1));
    assert_eq!(parse_claude_tail(&tail(&[prompt("跑测试"), started("b1"), done.clone(), notified("b1")])).background_tasks, 0);
    assert_eq!(parse_claude_tail(&tail(&[prompt("开服务"), started("b1"), done.clone(), prompt("改个字"), done])).background_tasks, 0);
}

#[test]
fn an_open_question_or_plan_waits_on_the_user_and_a_finished_reply_may_ask() {
    use super::sessions::{parse_claude_tail, TurnState};
    let call = |tool: &str| {
        line(json!({"type": "assistant", "sessionId": "s", "message": {"model": "claude-opus-5-5", "stop_reason": "tool_use",
            "content": [{"type": "tool_use", "id": "t1", "name": tool, "input": {}}]}}))
    };
    let answered = line(json!({"type": "user", "sessionId": "s", "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]}}));
    let tail = |records: &[String]| [vec![user_line(json!("做点什么"))], records.to_vec()].concat().concat();
    assert_eq!(parse_claude_tail(&tail(&[call("AskUserQuestion")])).state, TurnState::AwaitingUser);
    assert_eq!(parse_claude_tail(&tail(&[call("ExitPlanMode")])).state, TurnState::AwaitingUser);
    assert_eq!(parse_claude_tail(&tail(&[call("Bash")])).state, TurnState::Working);
    assert_eq!(parse_claude_tail(&tail(&[call("AskUserQuestion"), answered])).state, TurnState::Working);

    let reply = |text: &str| {
        line(json!({"type": "assistant", "sessionId": "s", "message": {"model": "claude-opus-5-5", "stop_reason": "end_turn",
            "content": [{"type": "text", "text": text}]}}))
    };
    let long = format!("{}\n\n要按这个方案做吗？", "改动说明。".repeat(60));
    let asks = parse_claude_tail(&tail(&[reply(&long)]));
    assert!(asks.reply_asks && !asks.last_message.unwrap_or_default().contains("要按这个方案做吗"));
    assert!(!parse_claude_tail(&tail(&[reply("已合入 main。")])).reply_asks);
}

#[test]
fn recent_sessions_are_listed_running_first() {
    use super::session_scan::{list_sessions, ACTIVE_WINDOW_MS};

    let (home, _app) = temp_dirs();
    let project = home.join(".claude").join("projects").join("E--p");
    let assistant = |stop: &str, text: &str| {
        line(
            json!({"type": "assistant", "sessionId": "x", "cwd": "E:\\Projects\\fuyu",
            "message": {"model": "claude-opus-5-5", "stop_reason": stop, "content": [{"type": "text", "text": text}]}}),
        )
    };
    fs::write(
        project.join("done.jsonl"),
        [
            user_line(json!("第一句提问")),
            assistant("end_turn", "好了"),
        ]
        .concat()
        .replace("\"x\"", "\"done\""),
    )
    .unwrap();
    fs::write(
        project.join("busy.jsonl"),
        [
            line(json!({"type": "ai-title", "aiTitle": "正在跑的任务"})),
            assistant("tool_use", "跑测试"),
        ]
        .concat()
        .replace("\"x\"", "\"busy\""),
    )
    .unwrap();
    let old = project.join("old.jsonl");
    fs::write(&old, assistant("end_turn", "很久以前")).unwrap();
    let long_ago = std::time::SystemTime::now()
        - std::time::Duration::from_millis(ACTIVE_WINDOW_MS as u64 + 60_000);
    fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(long_ago)
        .unwrap();
    fs::create_dir_all(project.join("done").join("subagents")).unwrap();
    fs::write(
        project.join("done").join("subagents").join("a.jsonl"),
        assistant("tool_use", "x"),
    )
    .unwrap();

    let day = home
        .join(".codex")
        .join("sessions")
        .join("2026")
        .join("11")
        .join("04");
    fs::create_dir_all(&day).unwrap();
    fs::write(
        day.join("rollout-1.jsonl"),
        [
            line(json!({"type": "session_meta", "payload": {"id": "c1", "cwd": "E:\\Projects\\MioPicFlow"}})),
            line(json!({"type": "event_msg", "payload": {"type": "user_message", "message": "排查网络"}})),
            line(json!({"type": "event_msg", "payload": {"type": "task_complete", "last_agent_message": "完成", "error": null}})),
        ]
        .concat(),
    )
    .unwrap();
    fs::write(
        home.join(".codex").join("session_index.jsonl"),
        line(json!({"id": "c1", "thread_name": "恢复网络"})),
    )
    .unwrap();

    let sessions = list_sessions(&home, None, &WaitingNotifications::new(), super::session_scan::ACTIVE_WINDOW_MS);
    let ids = sessions
        .iter()
        .map(|s| s.session_id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(ids.first(), Some(&"busy"));
    assert_eq!(ids.len(), 3, "{ids:?}");
    let by_id = |id: &str| sessions.iter().find(|s| s.session_id == id).unwrap();
    assert_eq!(by_id("busy").phase, "running");
    assert_eq!(by_id("busy").title.as_deref(), Some("正在跑的任务"));
    assert_eq!(by_id("done").phase, "completed");
    assert_eq!(by_id("done").title.as_deref(), Some("第一句提问"));
    assert_eq!(by_id("c1").provider, "codex");
    assert_eq!(by_id("c1").title.as_deref(), Some("恢复网络"));
    assert_eq!(by_id("c1").cwd.as_deref(), Some(r"E:\Projects\MioPicFlow"));

    assert_eq!(list_sessions(&home, None, &WaitingNotifications::new(), super::session_scan::ACTIVE_WINDOW_MS), sessions);
}

#[test]
fn a_session_keeps_the_folder_it_started_in() {
    use super::session_scan::list_sessions;

    let (home, _app) = temp_dirs();
    let project = home
        .join(".claude")
        .join("projects")
        .join("E--Projects-fuyu");
    fs::create_dir_all(&project).unwrap();
    let record = |cwd: &str, value: serde_json::Value| {
        let mut value = value;
        value["sessionId"] = json!("moved");
        value["cwd"] = json!(cwd);
        line(value)
    };
    fs::write(
        project.join("moved.jsonl"),
        [
            record(r"E:\Projects\fuyu", json!({"type": "user", "message": {"content": "开始"}})),
            record(
                r"E:\Projects\fuyu\src-tauri",
                json!({"type": "assistant", "message": {"model": "claude-opus-5-5", "stop_reason": "tool_use", "content": []}}),
            ),
        ]
        .concat(),
    )
    .unwrap();

    let sessions = list_sessions(&home, None, &WaitingNotifications::new(), super::session_scan::ACTIVE_WINDOW_MS);
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].cwd.as_deref(), Some(r"E:\Projects\fuyu"));
}

#[cfg(windows)]
#[test]
fn hooks_state_matches_what_the_installers_write() {
    use super::claude_hooks::{claude_code_hook_entries, install_claude_code_hook_events};
    use super::codex_hooks::build_codex_hook_block;
    use super::hooks_state::{
        claude_code_hooks_state, codex_hooks_state, script_outdated, HookInstallState,
    };

    let running = Path::new(r"C:\a b\fuyu-agent-running.cmd");
    let status = Path::new(r"C:\a b\fuyu-agent-status.ps1");

    let current = format!(
        "model = \"x\"\r\n\r\n{}",
        build_codex_hook_block(running, status, false)
    );
    assert_eq!(
        codex_hooks_state(Some(&current), running, status, None),
        HookInstallState::Current
    );
    let old = current.replace(" codex)", " codex capture)");
    assert_ne!(old, current);
    assert_eq!(
        codex_hooks_state(Some(&old), running, status, None),
        HookInstallState::Outdated
    );
    let elsewhere = Path::new(r"D:\Fuyu\scripts\fuyu-agent-running.cmd");
    assert_eq!(
        codex_hooks_state(Some(&current), elsewhere, status, None),
        HookInstallState::Outdated
    );
    assert_eq!(
        codex_hooks_state(Some("model = \"x\""), running, status, None),
        HookInstallState::NotInstalled
    );
    assert_eq!(
        codex_hooks_state(None, running, status, None),
        HookInstallState::NotInstalled
    );
    let background = format!("model = \"x\"\n\n{}", build_codex_hook_block(running, status, true));
    let state = |config: &str, runs_async| codex_hooks_state(Some(config), running, status, runs_async);
    assert_eq!(state(&current, Some(false)), HookInstallState::Current);
    assert_eq!(state(&current, Some(true)), HookInstallState::Outdated);
    assert_eq!(state(&background, Some(true)), HookInstallState::Current);
    assert_eq!(state(&background, Some(false)), HookInstallState::Outdated);
    assert_eq!(state(&background, None), HookInstallState::Current);

    let settings = |skip: Option<&str>| {
        let mut hooks = serde_json::Map::new();
        let entries = claude_code_hook_entries(running, status).into_iter().filter(|(event_name, _)| Some(*event_name) != skip).collect();
        install_claude_code_hook_events(&mut hooks, entries);
        json!({ "model": "opus", "hooks": hooks }).to_string()
    };
    assert_eq!(
        claude_code_hooks_state(Some(&settings(None)), running, status, None),
        HookInstallState::Current
    );
    assert_eq!(
        claude_code_hooks_state(Some(&settings(Some("Notification"))), running, status, None),
        HookInstallState::Outdated
    );
    assert_eq!(
        claude_code_hooks_state(Some(r#"{"hooks":{"Stop":[]}}"#), running, status, None),
        HookInstallState::NotInstalled
    );
    assert_eq!(
        claude_code_hooks_state(Some("not json"), running, status, None),
        HookInstallState::NotInstalled
    );

    assert!(!script_outdated(Some("a\r\nb\r\n"), "a\nb\n", true));
    assert!(script_outdated(Some("a\nold\n"), "a\nb\n", true));
    assert!(script_outdated(None, "a", true));
    assert!(!script_outdated(None, "a", false));
}

#[test]
fn only_permission_and_input_notifications_mean_waiting() {
    use super::notifications::{is_waiting, waiting_session_id};

    let notification = |kind: &str| {
        json!({"session_id": "s1", "hook_event_name": "Notification", "notification_type": kind,
            "message": "Claude needs your permission to use Bash"})
        .to_string()
    };
    assert_eq!(
        waiting_session_id(&notification("permission_prompt")).as_deref(),
        Some("s1")
    );
    assert_eq!(
        waiting_session_id(&format!(
            "\u{feff}{}\r\n",
            notification("elicitation_dialog")
        ))
        .as_deref(),
        Some("s1")
    );
    assert_eq!(waiting_session_id(&notification("idle_prompt")), None);
    assert_eq!(
        waiting_session_id("{\"notification_type\":\"permission_prompt\"}"),
        None
    );
    assert_eq!(waiting_session_id("not json"), None);

    let waiting = WaitingNotifications::from([("s1".to_string(), 10_000)]);
    assert!(is_waiting(&waiting, "s1", 9_000));
    assert!(is_waiting(&waiting, "s1", 11_500));
    assert!(!is_waiting(&waiting, "s1", 13_000));
    assert!(!is_waiting(&waiting, "other", 9_000));
}

#[test]
fn a_session_asking_for_permission_is_listed_as_waiting() {
    use super::session_scan::list_sessions;

    let (home, _app) = temp_dirs();
    let project = home.join(".claude").join("projects").join("E--p");
    let transcript = project.join("ask.jsonl");
    fs::write(
        &transcript,
        [
            user_line(json!("跑一下测试")),
            line(json!({"type": "assistant", "sessionId": "ask", "cwd": "E:\\p",
                "message": {"model": "claude-opus-5-5", "stop_reason": "tool_use", "content": [{"type": "tool_use", "name": "Bash"}]}})),
        ]
        .concat(),
    )
    .unwrap();
    let changed_at = fs::metadata(&transcript)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;

    let listed = |waiting: &WaitingNotifications| list_sessions(&home, None, waiting, super::session_scan::ACTIVE_WINDOW_MS)[0].phase;
    assert_eq!(listed(&WaitingNotifications::new()), "running");
    assert_eq!(
        listed(&WaitingNotifications::from([(
            "ask".to_string(),
            changed_at + 500
        )])),
        "waiting"
    );
    assert_eq!(
        listed(&WaitingNotifications::from([(
            "ask".to_string(),
            changed_at - 10_000
        )])),
        "running"
    );
}

#[test]
fn a_session_quit_mid_turn_is_no_longer_waiting() {
    use super::session_records::DIR_NAME;
    use super::session_scan::{list_sessions, ACTIVE_WINDOW_MS};
    use super::snapshot::current_unix_millis;

    let (home, app) = temp_dirs();
    let transcript = home.join(".claude").join("projects").join("E--p").join("quit.jsonl");
    fs::write(
        &transcript,
        [
            user_line(json!("接下来要做什么")),
            line(json!({"type": "assistant", "sessionId": "quit", "cwd": "E:\\p",
                "message": {"model": "claude-opus-5-5", "stop_reason": "tool_use", "content": [{"type": "tool_use", "name": "AskUserQuestion"}]}})),
        ]
        .concat(),
    )
    .unwrap();
    let asked = WaitingNotifications::from([("quit".to_string(), current_unix_millis() + 60_000)]);
    let records = app.join(DIR_NAME);
    fs::create_dir_all(&records).unwrap();
    let phase = |record: &str| {
        fs::write(records.join("quit.json"), record).unwrap();
        list_sessions(&home, Some(&app), &asked, ACTIVE_WINDOW_MS)[0].phase
    };

    assert_eq!(phase(r#"{"provider":"claudeCode","startedAt":1}"#), "waiting");
    assert_eq!(
        phase(r#"{"provider":"claudeCode","startedAt":1,"endedAt":2,"endReason":"prompt_input_exit"}"#),
        "completed"
    );
    assert_eq!(phase(r#"{"provider":"claudeCode","startedAt":1,"pid":4294967292}"#), "completed");
    assert_eq!(list_sessions(&home, None, &asked, ACTIVE_WINDOW_MS)[0].phase, "waiting");
}

fn live_record(provider: &str) -> String {
    let pid = std::process::id();
    let started = fuyu_platform::platform::process_times::start_time(pid).unwrap();
    json!({"provider": provider, "startedAt": 1, "pid": pid, "pidStarted": started}).to_string()
}

fn quiet_for(path: &Path, minutes: u64) {
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(minutes * 60)).unwrap();
}

#[test]
fn a_codex_turn_thinking_past_ten_minutes_keeps_running_while_its_process_lives() {
    use super::session_records::DIR_NAME;
    use super::session_scan::{list_sessions, ACTIVE_WINDOW_MS};

    let (home, app) = temp_dirs();
    let day = home.join(".codex").join("sessions").join("2026").join("11").join("18");
    fs::create_dir_all(&day).unwrap();
    let rollout = day.join("rollout-think.jsonl");
    let started = [
        line(json!({"type": "session_meta", "payload": {"id": "c-think", "cwd": "E:\\p"}})),
        line(json!({"type": "event_msg", "payload": {"type": "task_started"}})),
        line(json!({"type": "event_msg", "payload": {"type": "user_message", "message": "想清楚再改"}})),
        line(json!({"type": "response_item", "payload": {"type": "reasoning", "summary": []}})),
    ]
    .concat();
    fs::write(&rollout, &started).unwrap();
    quiet_for(&rollout, 11);
    let transcript = home.join(".claude").join("projects").join("E--p").join("claude-busy.jsonl");
    fs::write(
        &transcript,
        line(json!({"type": "assistant", "sessionId": "claude-busy", "cwd": "E:\\p",
            "message": {"model": "claude-opus-5-5", "stop_reason": "tool_use", "content": [{"type": "tool_use", "name": "Bash"}]}})),
    )
    .unwrap();
    quiet_for(&transcript, 11);

    let records = app.join(DIR_NAME);
    fs::create_dir_all(&records).unwrap();
    let phase = |id: &str| {
        list_sessions(&home, Some(&app), &WaitingNotifications::new(), ACTIVE_WINDOW_MS)
            .into_iter()
            .find(|session| session.session_id == id)
            .unwrap()
            .phase
    };

    assert_eq!(phase("c-think"), "stale", "without a session record the process is unknown");
    fs::write(records.join("c-think.json"), live_record("codex")).unwrap();
    fs::write(records.join("claude-busy.json"), live_record("claudeCode")).unwrap();
    assert_eq!(phase("c-think"), "running");
    assert_eq!(phase("claude-busy"), "stale", "other agents keep the ten-minute rule");

    let done = line(json!({"type": "event_msg", "payload": {"type": "task_complete", "last_agent_message": "改好了", "error": null}}));
    fs::write(&rollout, format!("{started}{done}")).unwrap();
    quiet_for(&rollout, 11);
    super::session_files::clear_cache();
    assert_eq!(phase("c-think"), "completed");

    fs::write(&rollout, &started).unwrap();
    quiet_for(&rollout, 12);
    super::session_files::clear_cache();
    assert_eq!(phase("c-think"), "running");
    fs::write(records.join("c-think.json"), r#"{"provider":"codex","startedAt":1,"pid":4294967292}"#).unwrap();
    assert_eq!(phase("c-think"), "completed", "a process that exited ends the turn");
}

#[test]
fn the_codex_status_light_stays_on_past_ten_minutes_while_a_codex_process_lives() {
    use super::markers::{apply_agent_running_markers, CLAUDE_CODE_RUNNING_MARKER_FILE_NAME, CODEX_RUNNING_MARKER_FILE_NAME};
    use super::session_records::DIR_NAME;
    use super::snapshot::{AgentStatusSnapshot, AgentTaskStatus};

    let (_home, app) = temp_dirs();
    for marker in [CODEX_RUNNING_MARKER_FILE_NAME, CLAUDE_CODE_RUNNING_MARKER_FILE_NAME] {
        fs::write(app.join(marker), "").unwrap();
        quiet_for(&app.join(marker), 11);
    }
    let phases = || {
        let mut snapshot = AgentStatusSnapshot {
            agents: ["codex", "claudeCode"].into_iter().map(|id| (id, AgentTaskStatus::default())).collect(),
            updated_at: 0,
            status_path: String::new(),
            others: Vec::new(),
        };
        apply_agent_running_markers(&app, &mut snapshot);
        (snapshot.agents["codex"].phase.clone(), snapshot.agents["claudeCode"].phase.clone())
    };

    assert_eq!(phases(), ("stale".to_string(), "stale".to_string()));
    let records = app.join(DIR_NAME);
    fs::create_dir_all(&records).unwrap();
    fs::write(records.join("c-live.json"), live_record("codex")).unwrap();
    fs::write(records.join("claude-live.json"), live_record("claudeCode")).unwrap();
    assert_eq!(phases(), ("running".to_string(), "stale".to_string()));
    fs::write(records.join("c-live.json"), r#"{"provider":"codex","startedAt":1,"pid":4294967292}"#).unwrap();
    assert_eq!(phases(), ("stale".to_string(), "stale".to_string()));
}

#[cfg(windows)]
#[test]
fn a_claude_session_gone_from_its_registry_is_no_longer_running() {
    use super::session_scan::{list_sessions, ACTIVE_WINDOW_MS};
    use std::time::{Duration, SystemTime};

    let (home, _app) = temp_dirs();
    let project = home.join(".claude").join("projects").join("E--p");
    let write = |id: &str, quiet: Duration| {
        let path = project.join(format!("{id}.jsonl"));
        fs::write(
            &path,
            [
                user_line(json!("改一下设置页")),
                line(json!({"type": "assistant", "sessionId": id, "cwd": "E:\\p",
                    "message": {"model": "claude-opus-5-5", "stop_reason": "tool_use", "content": [{"type": "tool_use", "name": "Bash"}]}})),
            ]
            .concat(),
        )
        .unwrap();
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(SystemTime::now() - quiet).unwrap();
    };
    write("closed", Duration::from_secs(60));
    write("live", Duration::from_secs(60));
    write("fresh", Duration::from_secs(1));
    let phases = || {
        let mut phases: Vec<(String, &str)> = list_sessions(&home, None, &WaitingNotifications::new(), ACTIVE_WINDOW_MS)
            .into_iter()
            .map(|session| (session.session_id, session.phase))
            .collect();
        phases.sort();
        phases
    };
    assert!(phases().iter().all(|(_, phase)| *phase == "running"));

    let registry = home.join(".claude").join("sessions");
    fs::create_dir_all(&registry).unwrap();
    let pid = std::process::id();
    let started = fuyu_platform::win32::process_times::start_time(pid).unwrap();
    fs::write(registry.join(format!("{pid}.json")), json!({"pid": pid, "sessionId": "live", "procStart": started.to_string()}).to_string()).unwrap();
    assert_eq!(
        phases(),
        [("closed".to_string(), "completed"), ("fresh".to_string(), "running"), ("live".to_string(), "running")]
    );
    let closed = |sessions: Vec<super::sessions::AgentSessionSummary>| {
        let mut closed: Vec<String> = sessions.into_iter().filter(|session| session.closed).map(|session| session.session_id).collect();
        closed.sort();
        closed
    };
    assert_eq!(closed(list_sessions(&home, None, &WaitingNotifications::new(), ACTIVE_WINDOW_MS)), ["closed"]);

    fs::remove_file(registry.join(format!("{pid}.json"))).unwrap();
    fs::remove_dir(&registry).unwrap();
    let mirrored = |registry| super::session_scan::list_mirrored_sessions(&home, &Default::default(), ACTIVE_WINDOW_MS, registry);
    assert_eq!(closed(mirrored(Some(["closed".to_string()].into()))), ["live"]);
    assert!(closed(mirrored(None)).is_empty());
}

#[test]
fn a_first_prompt_behind_a_huge_screenshot_names_the_session() {
    use super::session_scan::list_sessions;

    let (home, _app) = temp_dirs();
    let project = home.join(".claude").join("projects").join("E--p");
    let screenshot = "A".repeat(700 * 1024);
    fs::write(
        project.join("shot.jsonl"),
        [
            line(json!({"type": "permission-mode", "mode": "default"})),
            line(json!({"type": "user", "sessionId": "shot", "cwd": "E:\\p", "message": {"content": [
                {"type": "text", "text": "[Image #1] 终端上的乱码是什么情况"},
                {"type": "image", "source": {"type": "base64", "data": screenshot}}
            ]}})),
            line(json!({"type": "assistant", "sessionId": "shot", "message": {"model": "claude-opus-5-5", "stop_reason": "end_turn", "content": [{"type": "text", "text": "看看"}]}})),
        ]
        .concat(),
    )
    .unwrap();
    let sessions = list_sessions(&home, None, &WaitingNotifications::new(), super::session_scan::ACTIVE_WINDOW_MS);
    assert_eq!(sessions[0].title.as_deref(), Some("终端上的乱码是什么情况"));
}

#[test]
fn install_deletes_the_prompt_copies_older_versions_saved() {
    use super::markers::remove_legacy_hook_inputs;

    let (_home, app) = temp_dirs();
    for name in [
        "agent-codex-hook-input.json",
        "agent-claudeCode-hook-input.json",
        "agent-claudeCode-notification.json",
    ] {
        fs::write(app.join(name), "{}").unwrap();
    }
    remove_legacy_hook_inputs(&app);
    assert!(!app.join("agent-codex-hook-input.json").exists());
    assert!(!app.join("agent-claudeCode-hook-input.json").exists());
    assert!(app.join("agent-claudeCode-notification.json").exists());
}

#[test]
fn the_session_process_chain_picks_its_nearest_window() {
    use super::window_focus::{window_of_process_chain, SessionHints, WindowCandidate};

    let window = |title: &str, app: &str| WindowCandidate { title: title.to_string(), app: app.to_string() };
    let candidates = [
        window("Orca", "orca"),
        window("main.rs - other - Visual Studio Code", "code"),
        window("lib.rs - fuyu - Visual Studio Code", "code"),
        window("Program Manager", "explorer"),
    ];
    let owners = [10, 20, 20, 1];
    let hints = SessionHints { folder: Some("fuyu"), ancestors: &[], title: Some("Commit 频率约束"), is_codex: false };

    assert_eq!(window_of_process_chain(&candidates, &owners, &[100, 90, 11, 10, 1], &hints), Some(0));
    assert_eq!(window_of_process_chain(&candidates, &owners, &[100, 90, 20], &hints), Some(2));
    assert_eq!(window_of_process_chain(&candidates, &owners, &[100, 1], &hints), None);
    assert_eq!(window_of_process_chain(&candidates, &owners, &[], &hints), None);
}

#[test]
fn an_unmatched_windows_terminal_window_is_ambiguous_only_beside_its_siblings() {
    use super::window_focus::{is_ambiguous_terminal, SessionHints, WindowCandidate};

    let window = |title: &str, app: &str| WindowCandidate { title: title.to_string(), app: app.to_string() };
    let candidates = [
        window("管理员: powershell", "windowsterminal"),
        window("✳ Claude Code", "windowsterminal"),
        window("✳ Fix the login flow", "windowsterminal"),
        window("fuyu - Visual Studio Code", "code"),
        window("lib.rs - Visual Studio Code", "code"),
    ];
    let owners = [50, 50, 50, 20, 20];
    let titled = SessionHints { folder: None, ancestors: &[], title: Some("Fix the login flow"), is_codex: false };
    let untitled = SessionHints { folder: Some("a21"), ancestors: &[], title: Some("hi"), is_codex: false };

    assert!(!is_ambiguous_terminal(&candidates, &owners, 2, &titled));
    assert!(is_ambiguous_terminal(&candidates, &owners, 0, &untitled));
    assert!(is_ambiguous_terminal(&candidates, &owners, 1, &titled));
    assert!(!is_ambiguous_terminal(&candidates[..1], &owners[..1], 0, &untitled));
    assert!(!is_ambiguous_terminal(&candidates, &[50, 51, 52, 20, 20], 0, &untitled));
    assert!(!is_ambiguous_terminal(&candidates, &owners, 4, &untitled));
}

#[test]
fn a_session_registry_entry_names_its_process() {
    use super::session_process::{session_entry, SessionProcess};

    let entry = r#"{"pid":32816,"sessionId":"23e370fd","procStart":"134383392529449190","name":"fuyu-7e"}"#;
    assert_eq!(
        session_entry(entry),
        Some(("23e370fd".to_string(), SessionProcess { pid: 32816, started: Some(134383392529449190) }))
    );
    assert_eq!(
        session_entry(r#"{"pid":5,"sessionId":"s"}"#),
        Some(("s".to_string(), SessionProcess { pid: 5, started: None }))
    );
    assert_eq!(session_entry(r#"{"pid":-1,"sessionId":"s"}"#), None);
    assert_eq!(session_entry(r#"{"pid":5,"sessionId":""}"#), None);
    assert_eq!(session_entry("not json"), None);
}

#[test]
fn the_ancestor_chain_stops_at_reused_ids_and_cycles() {
    use super::session_process::ancestor_chain;
    use std::collections::HashMap;

    let parents = HashMap::from([(100, 90), (90, 11), (11, 10), (10, 1), (1, 0)]);
    let started = |pid: u32| Some(u64::from(pid));
    assert_eq!(ancestor_chain(100, &parents, started), vec![100, 90, 11, 10, 1]);

    let reused = |pid: u32| Some(if pid == 11 { 5_000 } else { u64::from(pid) });
    assert_eq!(ancestor_chain(100, &parents, reused), vec![100, 90]);

    let cycle = HashMap::from([(1, 2), (2, 1)]);
    assert_eq!(ancestor_chain(1, &cycle, |_| None), vec![1, 2]);
}

#[test]
fn an_agent_terminal_is_only_picked_when_it_is_the_only_one_in_its_folder() {
    use super::orca::only_agent_terminal;

    let list = |terminals: serde_json::Value| json!({ "ok": true, "result": { "terminals": terminals } }).to_string();
    let terminal = |handle: &str, agent: &str, path: &str| json!({ "handle": handle, "agentIdentity": agent, "worktreePath": path, "orphaned": false });
    let one = list(json!([
        terminal("term_aa", "claude", "E:/Projects/fuyu"),
        terminal("term_bb", "codex", "E:/Projects/fuyu"),
        terminal("term_cc", "codex", "E:/Projects/Other"),
    ]));
    assert_eq!(only_agent_terminal(&one, "codex", r"E:\Projects\fuyu\").as_deref(), Some("term_bb"));
    assert_eq!(only_agent_terminal(&one, "codex", r"E:\Projects\Missing"), None);
    let two = list(json!([
        terminal("term_bb", "codex", "E:/Projects/fuyu"),
        terminal("term_dd", "codex", "e:/projects/FUYU"),
    ]));
    assert_eq!(only_agent_terminal(&two, "codex", r"E:\Projects\fuyu"), None);
    assert_eq!(only_agent_terminal("not json", "codex", "E:"), None);
}

#[cfg(windows)]
#[test]
fn orca_terminal_records_name_their_session() {
    use super::orca::{cli_path, is_terminal_handle, record_session_id, terminal_handle_for, AGENT_TERMINALS_DIR_NAME};

    assert!(is_terminal_handle("term_9654c145-f81e-4afa-a41a-0d939d819d24"));
    assert!(!is_terminal_handle("term_"));
    assert!(!is_terminal_handle("term_x & calc"));
    assert!(!is_terminal_handle("9654c145"));
    assert_eq!(record_session_id("\u{feff}{\"session_id\":\"s1\",\"source\":\"resume\"}"), Some("s1".to_string()));
    assert_eq!(record_session_id("{\"session_id\":\"\"}"), None);
    assert_eq!(
        cli_path(Path::new(r"C:\Apps\orca\Orca.exe")),
        PathBuf::from(r"C:\Apps\orca\resources\bin\orca.exe")
    );

    let app_dir = std::env::temp_dir().join(format!("fuyu-orca-records-{}", std::process::id()));
    let records = app_dir.join(AGENT_TERMINALS_DIR_NAME);
    fs::create_dir_all(&records).unwrap();
    fs::write(records.join("term_aaaa.json"), r#"{"session_id":"s1"}"#).unwrap();
    fs::write(records.join("term_bbbb.json"), r#"{"session_id":"s2"}"#).unwrap();
    fs::write(records.join("bad name.json"), r#"{"session_id":"s3"}"#).unwrap();
    assert_eq!(terminal_handle_for(&app_dir, "s2"), Some("term_bbbb".to_string()));
    assert_eq!(terminal_handle_for(&app_dir, "s3"), None);
    assert_eq!(terminal_handle_for(&app_dir, "missing"), None);
    let _ = fs::remove_dir_all(&app_dir);
}

#[cfg(windows)]
#[test]
fn session_hosts_are_named_from_their_executable_or_codex_origin() {
    use super::session_host::{codex_host, host_for_exe, host_of_chain};
    use std::collections::HashMap;

    let orca = host_for_exe(r"C:\Users\a\AppData\Local\Programs\orca\Orca.exe");
    assert_eq!((orca.name.as_str(), orca.kind), ("Orca", "terminal"));
    assert_eq!(orca.exe.as_deref(), Some(r"C:\Users\a\AppData\Local\Programs\orca\Orca.exe"));
    let code = host_for_exe(r"C:\Apps\Microsoft VS Code\Code.exe");
    assert_eq!((code.name.as_str(), code.kind), ("VS Code", "editor"));
    let unknown = host_for_exe(r"C:\Tools\MyTerm.exe");
    assert_eq!((unknown.name.as_str(), unknown.kind), ("MyTerm", "app"));

    assert_eq!(codex_host("Codex Desktop").name, "Codex");
    assert_eq!(codex_host("codex_cli_rs").kind, "terminal");
    assert_eq!(codex_host("codex_vscode").name, "VS Code");
    assert!(codex_host("Codex Desktop").exe.is_none());

    let windows = HashMap::from([
        (10, r"C:\orca\Orca.exe".to_string()),
        (1, r"C:\Windows\explorer.exe".to_string()),
    ]);
    assert_eq!(host_of_chain(&[100, 90, 10, 1], &windows).as_deref(), Some(r"C:\orca\Orca.exe"));
    assert_eq!(host_of_chain(&[100, 90, 1], &windows), None);
}

#[test]
fn codex_rollouts_name_where_they_started() {
    use super::sessions::codex_originator;

    let meta = r#"{"type":"session_meta","payload":{"id":"x","originator":"Codex Desktop"}}"#;
    assert_eq!(codex_originator(meta).as_deref(), Some("Codex Desktop"));
    assert_eq!(codex_originator(r#"{"type":"turn_context","payload":{"originator":"x"}}"#), None);
}

#[test]
fn a_session_with_a_broken_parent_chain_finds_its_host_in_its_environment() {
    use super::session_host::{app_display_name, host_from_env};
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |name: &str| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| value.to_string())
    };
    let open = |app: &str| Some(format!("C:/apps/{app}.exe"));
    let wezterm = env(&[("TERM_PROGRAM", "WezTerm"), ("WEZTERM_EXECUTABLE", "D:/WezTerm/wezterm-gui.exe")]);
    assert_eq!(host_from_env(wezterm, open).as_deref(), Some("D:/WezTerm/wezterm-gui.exe"));
    let vscode = env(&[("TERM_PROGRAM", "vscode"), ("WEZTERM_EXECUTABLE", "D:/WezTerm/wezterm-gui.exe"), ("VSCODE_GIT_ASKPASS_NODE", "D:/VS Code/Code.exe")]);
    assert_eq!(host_from_env(vscode, open).as_deref(), Some("D:/VS Code/Code.exe"));
    assert_eq!(host_from_env(env(&[("TERM_PROGRAM", "vscode")]), open).as_deref(), Some("C:/apps/code.exe"));
    assert_eq!(host_from_env(env(&[("TERM_PROGRAM", "ghostty")]), open).as_deref(), Some("C:/apps/ghostty.exe"));
    assert_eq!(host_from_env(env(&[("TERM_PROGRAM", "Apple_Terminal")]), open).as_deref(), Some("C:/apps/terminal.exe"));
    assert_eq!(host_from_env(env(&[("TERM_PROGRAM", "iTerm.app")]), open).as_deref(), Some("C:/apps/iterm.exe"));
    assert_eq!(host_from_env(env(&[("TERM_PROGRAM", "mintty")]), open).as_deref(), Some("C:/apps/mintty.exe"));
    assert_eq!(host_from_env(env(&[("WT_SESSION", "1b2c")]), open).as_deref(), Some("C:/apps/windowsterminal.exe"));
    assert_eq!(host_from_env(env(&[("ORCA_AGENT_SESSION_ID", "e11360bf")]), open).as_deref(), Some("C:/apps/orca.exe"));
    assert_eq!(host_from_env(env(&[("ORCA_TERMINAL_HANDLE", "term_ab-12"), ("TERM_PROGRAM", "vscode")]), open).as_deref(), Some("C:/apps/orca.exe"));
    assert_eq!(host_from_env(env(&[("TERM_PROGRAM", "")]), open), None);
    assert_eq!(host_from_env(env(&[]), |_| None), None);
    assert_eq!(app_display_name("antigravity ide", None), "Antigravity IDE");
    assert_eq!(app_display_name("claude", None), "Claude");
    assert_eq!(app_display_name("ghostty", None), "Ghostty");
    assert_eq!(app_display_name("zcode", None), "ZCode");
}

#[test]
fn picks_the_project_window_across_macos_titles_and_added_editors() {
    use super::window_focus::{
        best_window, preferred_window, should_query_ax_windows, window_of_process_chain, SessionHints, WindowCandidate,
    };

    let candidate = |title: &str, app: &str| WindowCandidate {
        title: title.to_string(),
        app: app.to_string(),
    };
    let windows = [
        candidate("README.md — blog", "cursor"),
        candidate("focus.rs — Fuyu", "cursor"),
        candidate("Fuyu — main.rs", "zed"),
        candidate("shop – lib.rs", "rustrover"),
        candidate("Fuyu", "trae cn"),
        candidate("ZCode", "zcode"),
        candidate("Fuyu - ZCode", "zcode"),
    ];
    let owners = [42, 42, 70, 80, 90, 95, 96];
    let hints = |folder| SessionHints {
        folder: Some(folder),
        ..SessionHints::default()
    };
    assert_eq!(window_of_process_chain(&windows, &owners, &[100, 42], &hints("fuyu")), Some(1));
    assert_eq!(window_of_process_chain(&windows, &owners, &[100, 42], &hints("blog")), Some(0));
    assert_eq!(best_window(&windows[2..], &hints("fuyu")), Some(0));
    assert_eq!(best_window(&windows[4..], &hints("fuyu")), Some(0));
    assert_eq!(best_window(&windows[5..], &hints("fuyu")), Some(1));
    assert_eq!(
        preferred_window(&windows[..6], &SessionHints::default(), &["zcode".to_string()]),
        Some(5)
    );
    assert_eq!(
        preferred_window(&windows, &hints("fuyu"), &["zcode".to_string()]),
        Some(6)
    );

    let prefer = vec!["antigravity ide".to_string()];
    assert!(should_query_ax_windows("cursor", 42, true, false, &[100, 42], &prefer));
    assert!(!should_query_ax_windows("visual studio code", 55, true, false, &[100, 42], &prefer));
    assert!(should_query_ax_windows("antigravity ide", 66, false, true, &[], &prefer));
    assert!(!should_query_ax_windows("cursor", 42, false, true, &[], &prefer));
    assert!(should_query_ax_windows("zed", 70, false, false, &[], &[]));
    assert!(should_query_ax_windows("zcode", 95, false, false, &[], &[]));
    assert!(!should_query_ax_windows("safari", 88, false, false, &[], &[]));
    assert!(!should_query_ax_windows("finder", 42, true, false, &[42], &[]));
}

#[cfg(windows)]
#[test]
fn host_icons_are_only_read_from_existing_executables() {
    use super::host_icon::{icon_data_url, is_icon_source};

    let explorer = std::env::var("WINDIR").map(|dir| format!(r"{dir}\explorer.exe")).unwrap_or_default();
    assert!(is_icon_source(&explorer));
    assert!(!is_icon_source(r"relative\app.exe"));
    assert!(!is_icon_source(concat!(env!("CARGO_MANIFEST_DIR"), r"\Cargo.toml")));
    assert!(icon_data_url(&explorer).is_some_and(|url| url.starts_with("data:image/png;base64,")));
}

#[test]
fn timestamps_parse_to_unix_milliseconds() {
    use super::sessions::parse_timestamp_ms;

    assert_eq!(parse_timestamp_ms("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(parse_timestamp_ms("2026-11-06T07:24:44.123Z"), Some(1_793_949_884_123));
    assert_eq!(parse_timestamp_ms("2026-11-06T15:24:44.123456+08:00"), Some(1_793_949_884_123));
    assert_eq!(parse_timestamp_ms("2000-02-29T00:00:00.5Z"), Some(951_782_400_500));
    assert_eq!(parse_timestamp_ms("2026-13-01T00:00:00Z"), None);
    assert_eq!(parse_timestamp_ms("yesterday"), None);
}

#[test]
fn the_turn_starts_at_the_newest_typed_prompt() {
    use super::sessions::{parse_claude_tail, parse_codex_tail};

    let claude = [
        line(json!({"type": "user", "timestamp": "2026-11-06T07:00:00Z", "message": {"role": "user", "content": "first"}})),
        line(json!({"type": "user", "timestamp": "2026-11-06T07:10:00Z", "message": {"role": "user", "content": "second"}})),
        line(json!({"type": "assistant", "timestamp": "2026-11-06T07:10:05Z", "message": {"role": "assistant", "content": [{"type": "tool_use", "id": "t", "name": "Bash", "input": {}}]}})),
        line(json!({"type": "user", "timestamp": "2026-11-06T07:11:00Z", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t", "content": "ok"}]}})),
    ]
    .concat();
    assert_eq!(parse_claude_tail(&claude).turn_started_at, Some(1_793_948_400_000 + 600_000));

    let codex = [
        line(json!({"type": "event_msg", "timestamp": "2026-11-06T07:00:00Z", "payload": {"type": "user_message", "message": "go"}})),
        line(json!({"type": "event_msg", "timestamp": "2026-11-06T07:05:00Z", "payload": {"type": "agent_message", "message": "done"}})),
    ]
    .concat();
    assert_eq!(parse_codex_tail(&codex).turn_started_at, Some(1_793_948_400_000));
}

#[test]
fn a_working_turn_shows_its_prompt_and_latest_tool() {
    use super::sessions::{parse_claude_tail, parse_codex_tail};

    let tool = |name: &str, input: serde_json::Value| {
        line(json!({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": "Next:"}, {"type": "tool_use", "id": "t", "name": name, "input": input}]}}))
    };
    let result = line(json!({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t", "content": "ok"}]}}));
    let claude = [
        line(json!({"type": "user", "message": {"role": "user", "content": "first prompt"}})),
        tool("Grep", json!({"pattern": "old turn"})),
        line(json!({"type": "assistant", "message": {"role": "assistant", "stop_reason": "end_turn", "content": [{"type": "text", "text": "done"}]}})),
        line(json!({"type": "user", "message": {"role": "user", "content": "<pasted_content id=\"1\">  release  0.5.3 </pasted_content>"}})),
        tool("Bash", json!({"command": "git status\n  && git log -1"})),
        result.clone(),
        tool("mcp__magpie__Edit", json!({"file_path": "E:\\Projects\\fuyu\\src\\App.tsx"})),
        result,
    ]
    .concat();
    let parsed = parse_claude_tail(&claude);
    assert_eq!(parsed.last_prompt.as_deref(), Some("release 0.5.3"));
    let current = parsed.current_tool.expect("a tool in the working turn");
    assert_eq!((current.name.as_str(), current.detail.as_deref()), ("Edit", Some("App.tsx")));

    let bash = parse_claude_tail(&[line(json!({"type": "user", "message": {"role": "user", "content": "go"}})), tool("Bash", json!({"command": "git status\n  && git log -1"}))].concat());
    assert_eq!(bash.current_tool.and_then(|tool| tool.detail).as_deref(), Some("git status && git log -1"));
    let other = parse_claude_tail(&[line(json!({"type": "user", "message": {"role": "user", "content": "go"}})), tool("TodoWrite", json!({"todos": []}))].concat());
    assert_eq!(other.current_tool.map(|tool| (tool.name, tool.detail)), Some(("TodoWrite".to_string(), None)));
    let ask = parse_claude_tail(&[line(json!({"type": "user", "message": {"role": "user", "content": "go"}})), tool("AskUserQuestion", json!({"questions": [{"question": "Which one?", "options": []}]}))].concat());
    assert_eq!(ask.current_tool.and_then(|tool| tool.detail).as_deref(), Some("Which one?"));
    let asks = parse_claude_tail(&[line(json!({"type": "user", "message": {"role": "user", "content": "go"}})), tool("AskUserQuestion", json!({"questions": [{"question": "Which one?"}, {"question": "And?"}, {"question": "Also?"}]}))].concat());
    assert_eq!(asks.current_tool.and_then(|tool| tool.detail).as_deref(), Some("Which one? (+2)"));
    let plan = parse_claude_tail(&[line(json!({"type": "user", "message": {"role": "user", "content": "go"}})), tool("ExitPlanMode", json!({"plan": "\n## Move the keychain toggle\n\n1. Read the row"}))].concat());
    assert_eq!(plan.current_tool.and_then(|tool| tool.detail).as_deref(), Some("Move the keychain toggle"));

    let finished = [claude.clone(), line(json!({"type": "assistant", "message": {"role": "assistant", "stop_reason": "end_turn", "content": [{"type": "text", "text": "all done"}]}}))].concat();
    let parsed = parse_claude_tail(&finished);
    assert_eq!((parsed.last_prompt.as_deref(), parsed.current_tool), (Some("release 0.5.3"), None));
    let fresh = [claude, line(json!({"type": "user", "message": {"role": "user", "content": "next one"}}))].concat();
    let parsed = parse_claude_tail(&fresh);
    assert_eq!((parsed.last_prompt.as_deref(), parsed.current_tool), (Some("next one"), None));

    let codex = [
        line(json!({"type": "event_msg", "payload": {"type": "user_message", "message": "fix the build"}})),
        line(json!({"type": "event_msg", "payload": {"type": "task_started"}})),
        line(json!({"type": "response_item", "payload": {"type": "function_call", "name": "shell", "arguments": "{\"command\":[\"bash\",\"-lc\",\"cargo test\"]}"}})),
    ]
    .concat();
    let parsed = parse_codex_tail(&codex);
    assert_eq!(parsed.last_prompt.as_deref(), Some("fix the build"));
    let current = parsed.current_tool.expect("a Codex tool call");
    assert_eq!((current.name.as_str(), current.detail.as_deref()), ("shell", Some("cargo test")));
    let exec = [codex, line(json!({"type": "response_item", "payload": {"type": "function_call", "name": "exec_command", "arguments": "{\"cmd\":\"pnpm build\"}"}}))].concat();
    assert_eq!(parse_codex_tail(&exec).current_tool.and_then(|tool| tool.detail).as_deref(), Some("pnpm build"));
}

#[test]
fn editor_titles_match_through_their_markers_and_parent_folders() {
    use super::window_focus::{bare_segment, best_window, SessionHints, WindowCandidate};

    assert_eq!(bare_segment(" ● main.rs "), "main.rs");
    assert_eq!(bare_segment("fuyu (workspace)"), "fuyu");
    assert_eq!(bare_segment("visual studio code [管理员]"), "visual studio code");

    let window = |title: &str| WindowCandidate { title: title.to_string(), app: "code".to_string() };
    let windows = [
        window("● lib.rs - other - Visual Studio Code"),
        window("● main.rs - fuyu (Workspace) - Visual Studio Code [Administrator]"),
    ];
    let hints = |folder, ancestors| SessionHints { folder: Some(folder), ancestors, title: None, is_codex: false };
    assert_eq!(best_window(&windows, &hints("fuyu", &[])), Some(1));
    let above = ["fuyu-lanes".to_string(), "Projects".to_string()];
    let repo = [window("README.md - fuyu-lanes - Visual Studio Code")];
    assert_eq!(best_window(&repo, &hints("3", &above)), Some(0));
    assert_eq!(best_window(&repo, &hints("3", &[])), None);
    assert_eq!(bare_segment("app (workspace) [ssh: dev-box]"), "app");
    assert_eq!(bare_segment("notes [draft]"), "notes [draft]");
    let home = ["mywork".to_string(), "louis".to_string(), "home".to_string()];
    let remote = [window("mep.pdf - louis [SSH: dev-box] - Visual Studio Code")];
    assert_eq!(best_window(&remote, &hints("au_n2p2", &home)), Some(0));
}

#[test]
fn session_folders_and_remembered_processes() {
    use super::focus::{folder_names, still_running};
    use super::session_memory::SeenSession;

    assert_eq!(
        folder_names(r"E:\Projects\fuyu-lanes\3\"),
        (Some("3".to_string()), vec!["fuyu-lanes".to_string(), "Projects".to_string()])
    );
    assert_eq!(folder_names("E:/"), (None, vec![]));
    let seen = SeenSession { pid: 6528, started: Some(42), host_exe: None, orca_handle: None, orca_chat: None, seen_at: 0 };
    assert!(still_running(&seen, Some(42)));
    assert!(!still_running(&seen, Some(43)));
    assert!(!still_running(&seen, None));
}

#[test]
fn seen_sessions_are_kept_two_days_and_capped() {
    use super::session_memory::{prune, SeenSession};
    use std::collections::HashMap;

    let seen = |at| SeenSession { pid: 1, started: None, host_exe: None, orca_handle: None, orca_chat: None, seen_at: at };
    let day = 24 * 60 * 60 * 1000;
    let mut sessions = HashMap::from([("old".to_string(), seen(0)), ("new".to_string(), seen(3 * day))]);
    prune(&mut sessions, 3 * day);
    assert!(sessions.contains_key("new") && !sessions.contains_key("old"));
    let mut many: HashMap<String, SeenSession> = (0..300).map(|i| (i.to_string(), seen(i))).collect();
    prune(&mut many, 300);
    assert_eq!(many.len(), 256);
    assert!(many.contains_key("299") && !many.contains_key("0"));
}

#[test]
fn orca_tabs_are_found_by_the_session_title() {
    use super::orca::agent_terminal_titled;

    let list = json!({ "ok": true, "result": { "terminals": [
        { "handle": "term_aa", "agentIdentity": "claude", "title": "✳ 0.3.1 正式版发布", "orphaned": false },
        { "handle": "term_bb", "agentIdentity": "claude", "title": "插件市场功能改版与签名", "orphaned": false },
        { "handle": "term_cc", "agentIdentity": "claude", "title": "Terminal 1", "orphaned": false },
        { "handle": "term_dd", "agentIdentity": "claude", "title": "Terminal 1", "orphaned": false },
        { "handle": "term_ee", "agentIdentity": "codex", "title": "0.3.1 正式版发布", "orphaned": false },
    ] } })
    .to_string();
    assert_eq!(agent_terminal_titled(&list, "claude", "0.3.1 正式版发布").as_deref(), Some("term_aa"));
    assert_eq!(agent_terminal_titled(&list, "codex", "0.3.1 正式版发布").as_deref(), Some("term_ee"));
    assert_eq!(agent_terminal_titled(&list, "claude", "插件市场功能…").as_deref(), Some("term_bb"));
    assert_eq!(agent_terminal_titled(&list, "claude", "插件市场功能"), None);
    assert_eq!(agent_terminal_titled(&list, "claude", "Terminal 1"), None);
}

#[test]
fn windows_terminal_tabs_are_picked_by_the_session_title() {
    let tabs: Vec<String> = ["PowerShell", "✳ 设置界面完善思路", "⠐ 插件市场功能改版与签名", "Ubuntu", "Ubuntu"]
        .map(String::from)
        .to_vec();
    assert_eq!(only_tab_titled(&tabs, "设置界面完善思路"), Some(1));
    assert_eq!(only_tab_titled(&tabs, "插件市场功能…"), Some(2));
    assert_eq!(only_tab_titled(&tabs, "插件市场功能"), None);
    assert_eq!(only_tab_titled(&tabs, "Ubuntu"), None);
    assert_eq!(only_tab_titled(&tabs, "另一个会话"), None);
    assert_eq!(only_tab_titled(&tabs, "✳"), None);
    assert_eq!(only_tab_titled(&[], "设置界面完善思路"), None);
}

#[cfg(windows)]
#[test]
fn tab_selection_gives_up_on_a_window_that_does_not_exist() {
    use windows::Win32::Foundation::HWND;

    let mut asked = false;
    let selected = fuyu_platform::win32::uia_tabs::select_tab(HWND(0x7fff_fff0 as *mut _), |_| {
        asked = true;
        Some(0)
    });
    assert!(!selected && !asked);
    assert!(!fuyu_platform::win32::uia_tabs::select_tab(HWND::default(), |_| Some(0)));
}

#[test]
fn editor_terminals_are_asked_for_through_the_extension_link() {
    use super::editor_terminal::{editor_of_app, focus_link, installed_extension, show_session_terminal, EditorTerminal};

    assert_eq!(editor_of_app("code"), Some(("vscode", ".vscode")));
    assert_eq!(editor_of_app("cursor"), Some(("cursor", ".cursor")));
    assert_eq!(editor_of_app("windowsterminal"), None);
    assert_eq!(
        focus_link("vscode", "tixxin.focusd-island", &[120, 88], Some("✳ 修复 a&b")),
        "vscode://tixxin.focusd-island/focus?pids=120,88&title=%E2%9C%B3%20%E4%BF%AE%E5%A4%8D%20a%26b"
    );
    assert_eq!(focus_link("cursor", "tixxin.fuyu", &[], None), "cursor://tixxin.fuyu/focus?pids=");

    let home = std::env::temp_dir().join(format!("fuyu-editor-ext-{}", std::process::id()));
    let extensions = home.join(".vscode").join("extensions");
    fs::create_dir_all(extensions.join("tixxin.focusd-island-tools-1.0.0")).unwrap();
    assert_eq!(installed_extension(&extensions), None);
    assert_eq!(show_session_terminal(&home, "code", &[1], None), Some(EditorTerminal::NoExtension));
    assert_eq!(show_session_terminal(&home, "windowsterminal", &[1], None), None);
    fs::create_dir_all(extensions.join("tixxin.focusd-island-0.1.0")).unwrap();
    assert_eq!(installed_extension(&extensions), Some("tixxin.focusd-island"));
    assert_eq!(show_session_terminal(&home, "code", &[], Some("")), Some(EditorTerminal::Failed));
    fs::write(extensions.join(".obsolete"), r#"{"tixxin.focusd-island-0.1.0":true}"#).unwrap();
    assert_eq!(installed_extension(&extensions), None);
    assert_eq!(installed_extension(&home.join("missing")), None);
    fs::create_dir_all(extensions.join("tixxin.fuyu-0.2.0")).unwrap();
    fs::write(extensions.join(".obsolete"), "{}").unwrap();
    assert_eq!(installed_extension(&extensions), Some("tixxin.fuyu"));
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn the_extension_is_packaged_as_a_vsix_with_its_manifest() {
    use super::editor_extension::{build_vsix, Package};

    assert_eq!(Package::read().id(), "tixxin.fuyu");

    let vsix = build_vsix().unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(vsix)).unwrap();
    let names = archive.file_names().map(|name| name.unwrap().to_string()).collect::<Vec<_>>();
    for name in ["[Content_Types].xml", "extension.vsixmanifest", "extension/package.json", "extension/extension.js", "extension/match.js"] {
        assert!(names.iter().any(|entry| entry == name), "{name} missing from {names:?}");
    }
    let mut package = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("extension/package.json").unwrap(), &mut package).unwrap();
    let package: serde_json::Value = serde_json::from_str(&package).unwrap();
    let contributes = &package["contributes"];
    let referenced = std::iter::once(&package["main"])
        .chain(contributes["jsonValidation"].as_array().unwrap().iter().map(|entry| &entry["url"]))
        .chain(contributes["snippets"].as_array().unwrap().iter().map(|entry| &entry["path"]))
        .map(|path| format!("extension/{}", path.as_str().unwrap().trim_start_matches("./")))
        .collect::<Vec<_>>();
    for name in &referenced {
        assert!(names.iter().any(|entry| entry == name), "{name} is referenced by package.json but missing from {names:?}");
    }
    let mut manifest = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("extension.vsixmanifest").unwrap(), &mut manifest).unwrap();
    assert!(manifest.contains(r#"Id="fuyu""#) && manifest.contains(r#"Publisher="TixXin""#));
    assert!(manifest.contains("<DisplayName>Fuyu</DisplayName>"));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn an_editors_command_line_is_found_next_to_it_on_path_or_in_its_install_folder() {
    use super::editor_extension::find_cli;

    let root = std::env::temp_dir().join(format!("fuyu-editor-cli-{}", std::process::id()));
    let running = root.join("running");
    fs::create_dir_all(running.join("bin")).unwrap();
    fs::write(running.join("bin").join("code.cmd"), "").unwrap();
    let exe = running.join("Code.exe");
    assert_eq!(find_cli("code", Some(&exe), &[], &[]), Some(running.join("bin").join("code.cmd")));

    let on_path = root.join("path");
    fs::create_dir_all(&on_path).unwrap();
    fs::write(on_path.join("cursor.cmd"), "").unwrap();
    assert_eq!(find_cli("cursor", None, std::slice::from_ref(&on_path), &[]), Some(on_path.join("cursor.cmd")));

    let programs = root.join("Programs");
    let bin = programs.join("Kiro").join("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("kiro-cli.cmd"), "").unwrap();
    assert_eq!(find_cli("kiro", None, &[], std::slice::from_ref(&programs)), Some(bin.join("kiro-cli.cmd")));

    assert_eq!(find_cli("windsurf", None, &[on_path], &[programs]), None);
    assert_eq!(find_cli("windowsterminal", Some(&exe), &[], &[]), None);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn focus_attempts_log_their_steps_without_titles() {
    use super::focus_log::Attempt;

    let mut attempt = Attempt::new("claudeCode", Some("c7cd0d64-4607-4487"));
    attempt.note("process=remembered(5)");
    attempt.note("tab=process");
    let line = attempt.line("focused");
    assert!(line.contains("claudeCode c7cd0d64 | process=remembered(5), tab=process | focused in"));
    assert!(line.ends_with(" ms\n"));
}

#[test]
fn focus_log_truncates_multibyte_utf8_without_panicking() {
    use super::focus_log::{Attempt, FILE_NAME};

    let app_dir = std::env::temp_dir().join(format!("fuyu-focus-log-utf8-{}", std::process::id()));
    let _ = fs::remove_dir_all(&app_dir);
    fs::create_dir_all(&app_dir).unwrap();
    let log_path = app_dir.join(FILE_NAME);
    let content = format!("aa\n{}", "中文\n".repeat(10_000));
    assert!(content.len() > 64 * 1024);
    assert!(!content.is_char_boundary(content.len() / 2));
    fs::write(&log_path, &content).unwrap();

    let mut attempt = Attempt::new("codex", Some("abcd1234-5678"));
    attempt.note("window=中文标题");
    attempt.finish(Some(&app_dir), "focused");

    let after = fs::read_to_string(&log_path).unwrap();
    assert!(after.len() < content.len());
    assert!(after.contains("codex abcd1234 | window=中文标题 | focused in"));
    let _ = fs::remove_dir_all(&app_dir);
}


#[cfg(windows)]
#[test]
fn session_records_name_a_live_process_and_its_tab() {
    use super::session_records::{is_session_id, parse, read, same_start, DIR_NAME};

    assert!(is_session_id("23e370fd-7e26-4a93-abff-e6aa3b791ac1"));
    assert!(!is_session_id("../x") && !is_session_id(""));
    assert!(same_start(Some(134383392529449190), Some(134383392529449197)));
    assert!(!same_start(Some(134383392529449190), Some(134383392529449290)));
    assert!(same_start(None, Some(1)) && !same_start(Some(1), None));

    let me = std::process::id();
    let started = fuyu_platform::win32::process_times::start_time(me).expect("own start time");
    let record = parse(&format!(
        "\u{feff}{{\"provider\":\"codex\",\"source\":\"clear\",\"pid\":{me},\"pidStarted\":{started},\"orcaHandle\":\"term_ab-12\",\"wtSession\":null,\"endedAt\":5,\"endReason\":\"clear\"}}"
    ))
    .expect("record");
    assert_eq!(record.live_pid(), Some(me));
    assert_eq!(record.orca_handle().as_deref(), Some("term_ab-12"));
    let reused = parse(&format!("{{\"pid\":{me},\"pidStarted\":{}}}", started + 1_000_000)).expect("record");
    assert_eq!(reused.live_pid(), None);
    assert_eq!(parse("{\"orcaHandle\":\"x & calc\"}").and_then(|record| record.orca_handle()), None);

    let app_dir = std::env::temp_dir().join(format!("fuyu-records-{}", std::process::id()));
    fs::create_dir_all(app_dir.join(DIR_NAME)).unwrap();
    fs::write(app_dir.join(DIR_NAME).join("s-1.json"), "{\"source\":\"startup\"}").unwrap();
    assert_eq!(read(&app_dir, "s-1").and_then(|record| record.source).as_deref(), Some("startup"));
    assert!(read(&app_dir, "..\\s-1").is_none());
    let _ = fs::remove_dir_all(&app_dir);
}

#[test]
fn permission_requests_mark_a_session_waiting() {
    use super::notifications::waiting_session_id;

    let request = json!({ "session_id": "s1", "hook_event_name": "PermissionRequest", "tool_name": "Bash" }).to_string();
    assert_eq!(waiting_session_id(&request).as_deref(), Some("s1"));
    let needs_input = json!({ "session_id": "s2", "hook_event_name": "Notification", "notification_type": "agent_needs_input" }).to_string();
    assert_eq!(waiting_session_id(&needs_input).as_deref(), Some("s2"));
    let idle = json!({ "session_id": "s3", "hook_event_name": "Notification", "notification_type": "idle_prompt" }).to_string();
    assert_eq!(waiting_session_id(&idle), None);
}

#[test]
fn usage_comes_from_the_claude_hud_snapshot() {
    use super::usage::{expand_path, parse_snapshot, snapshot_path};
    let parse_timestamp = super::sessions::parse_timestamp_ms;

    let snapshot = json!({
        "updated_at": "2026-11-06T12:31:21.390Z",
        "five_hour": { "used_percentage": 27, "resets_at": "2026-11-06T05:20:00-08:00" },
        "seven_day": { "used_percentage": 38.5, "resets_at": null },
        "model_scoped": [{ "display_name": "Fable", "utilization": 0, "resets_at": "2026-11-11T20:00:00-08:00" }, { "display_name": " " }],
        "balance_label": "Ultra 20x"
    })
    .to_string();
    let usage = parse_snapshot(&snapshot).unwrap();
    assert_eq!(usage.updated_at, parse_timestamp("2026-11-06T12:31:21.390Z"));
    let five = usage.five_hour.as_ref().unwrap();
    assert_eq!((five.used, five.resets_at), (27.0, parse_timestamp("2026-11-06T13:20:00Z")));
    assert_eq!(usage.seven_day.as_ref().map(|w| (w.used, w.resets_at)), Some((38.5, None)));
    assert_eq!(usage.models.iter().map(|w| w.name.as_str()).collect::<Vec<_>>(), ["Fable"]);
    assert_eq!(usage.plan.as_deref(), Some("Ultra 20x"));
    let over = parse_snapshot(&json!({ "five_hour": { "used_percentage": 140 } }).to_string()).unwrap();
    assert_eq!(over.five_hour.map(|w| w.used), Some(100.0));
    assert_eq!(parse_snapshot(&json!({ "five_hour": { "used_percentage": null } }).to_string()), None);
    assert_eq!(parse_snapshot("not json"), None);

    let (home, _) = temp_dirs();
    assert_eq!(expand_path("~/usage.json", &home), Some(home.join("usage.json")));
    assert_eq!(expand_path("relative/usage.json", &home), None);
    assert_eq!(expand_path("${FUYU_NO_SUCH_VAR}/usage.json", &home), None);
    let claude = home.join(".claude");
    assert_eq!(snapshot_path(&claude, &home), None);
    let hud = claude.join("plugins").join("claude-hud");
    fs::create_dir_all(&hud).unwrap();
    fs::write(hud.join("config.json"), json!({ "display": { "externalUsageWritePath": "~/hud-usage.json" } }).to_string()).unwrap();
    assert_eq!(snapshot_path(&claude, &home), Some(home.join("hud-usage.json")));
    let read_path = home.join("gateway-usage.json");
    fs::write(hud.join("config.json"), json!({ "display": { "externalUsagePath": read_path, "externalUsageWritePath": "~/hud-usage.json" } }).to_string()).unwrap();
    assert_eq!(snapshot_path(&claude, &home), Some(read_path));
}

#[test]
fn magpie_is_asked_only_on_this_computer_with_claude_codes_gateway_token() {
    use super::magpie::{gateway_from, Gateway};
    let none = |_: &str| None;
    let settings = json!({ "env": { "ANTHROPIC_BASE_URL": "http://127.0.0.1:3425/", "ANTHROPIC_AUTH_TOKEN": "t" } });
    assert_eq!(
        gateway_from(Some(&settings), &none),
        Some(Gateway { base_url: "http://127.0.0.1:3425".into(), token: Some("t".into()) })
    );
    for base in ["http://localhost:3425", "http://[::1]:3425"] {
        let settings = json!({ "env": { "ANTHROPIC_BASE_URL": base } });
        assert_eq!(gateway_from(Some(&settings), &none).map(|g| g.token), Some(None), "{base}");
    }
    for base in ["https://api.anthropic.com", "http://192.168.1.5:3425", "http://127.0.0.1.example.com", "ftp://127.0.0.1"] {
        let settings = json!({ "env": { "ANTHROPIC_BASE_URL": base, "ANTHROPIC_AUTH_TOKEN": "t" } });
        assert_eq!(gateway_from(Some(&settings), &none), None, "{base}");
    }
    let process = |key: &str| match key {
        "ANTHROPIC_BASE_URL" => Some("http://127.0.0.1:9".to_string()),
        "ANTHROPIC_API_KEY" => Some("k".to_string()),
        _ => None,
    };
    assert_eq!(gateway_from(None, &process).map(|g| (g.base_url, g.token)), Some(("http://127.0.0.1:9".into(), Some("k".into()))));
    let settings = json!({ "env": { "ANTHROPIC_BASE_URL": "http://localhost:1" } });
    assert_eq!(gateway_from(Some(&settings), &process).map(|g| g.base_url), Some("http://localhost:1".into()));
}

#[test]
fn magpie_quotas_become_usage_by_window_name() {
    use super::magpie::parse_quotas;
    use super::usage::UsageSource;
    let parse_timestamp = super::sessions::parse_timestamp_ms;
    let answer = json!({ "object": "list", "data": [
        { "provider": "remote-magpie/~keys", "plan": null, "windows": [{ "unlimited": true, "name": "Limit", "used": 0 }] },
        { "provider": "remote-magpie/claude", "plan": "max", "last": null, "windows": [
            { "name": "5 hours", "used": 17, "remaining": 83, "resetsAt": "2026-11-06T10:20:00-08:00" },
            { "name": "7 days", "used": 44, "resetsAt": "2026-11-11T20:00:00-08:00" },
            { "name": "7 days \u{b7} Fable", "used": 0, "resetsAt": "2026-11-11T20:00:00-08:00" },
            { "name": "Something new", "used": 5 }
        ] }
    ] })
    .to_string();
    let usage = parse_quotas(&answer, 7).unwrap();
    assert_eq!((usage.updated_at, usage.source, usage.plan.as_deref()), (Some(7), UsageSource::Magpie, Some("Max")));
    let five = usage.five_hour.as_ref().unwrap();
    assert_eq!((five.used, five.resets_at), (17.0, parse_timestamp("2026-11-06T18:20:00Z")));
    assert_eq!(usage.seven_day.as_ref().map(|w| w.used), Some(44.0));
    assert_eq!(usage.models.iter().map(|w| (w.name.as_str(), w.used)).collect::<Vec<_>>(), [("Fable", 0.0)]);

    let two = json!({ "data": [
        { "provider": "a/claude", "windows": [{ "name": "5 hours", "used": 1 }] },
        { "provider": "b/claude", "last": true, "windows": [{ "name": "5 hours", "used": 2 }] }
    ] })
    .to_string();
    assert_eq!(parse_quotas(&two, 0).and_then(|u| u.five_hour).map(|w| w.used), Some(2.0));
    assert_eq!(parse_quotas(r#"{"data":[],"object":"list"}"#, 0), None);
    assert_eq!(parse_quotas(&json!({ "data": [{ "provider": "x", "windows": [{ "name": "Limit", "used": 3 }] }] }).to_string(), 0), None);
    assert_eq!(parse_quotas("not json", 0), None);
}

#[test]
fn codex_usage_comes_from_the_newest_token_count_with_a_window() {
    use super::codex_usage::parse_rollout;
    use super::usage::UsageSource;
    let parse_timestamp = super::sessions::parse_timestamp_ms;
    let count = |at: &str, limits: serde_json::Value| {
        line(json!({ "timestamp": at, "type": "event_msg", "payload": { "type": "token_count", "info": null, "rate_limits": limits } }))
    };
    let at = "2026-11-07T03:00:00.000Z";
    let at_ms = parse_timestamp(at).unwrap();
    let full = count(at, json!({
        "primary": { "used_percent": 9.0, "window_minutes": 300, "resets_at": 1_793_000_000 },
        "secondary": { "used_percent": 19.0, "window_minutes": 10080, "resets_in_seconds": 3600 },
        "plan_type": "plus"
    }));
    let usage = parse_rollout(&full).unwrap();
    assert_eq!((usage.source, usage.updated_at, usage.plan.as_deref()), (UsageSource::Codex, Some(at_ms), Some("Plus")));
    let five = usage.five_hour.as_ref().unwrap();
    assert_eq!((five.used, five.resets_at), (9.0, Some(1_793_000_000_000)));
    let week = usage.seven_day.as_ref().unwrap();
    assert_eq!((week.used, week.resets_at), (19.0, Some(at_ms + 3_600_000)));

    let swapped = count(at, json!({
        "primary": { "used_percent": 40, "window_minutes": 10080 },
        "secondary": { "used_percent": 5, "window_minutes": 300 }
    }));
    let usage = parse_rollout(&swapped).unwrap();
    assert_eq!((usage.five_hour.unwrap().used, usage.seven_day.unwrap().used), (5.0, 40.0));

    let monthly = count(at, json!({
        "secondary": { "used_percent": 6.0, "window_minutes": 43200, "resets_in_seconds": 1_728_000 },
        "plan_type": "go"
    }));
    let monthly_usage = parse_rollout(&monthly).unwrap();
    assert_eq!(monthly_usage.seven_day, None);
    assert_eq!(monthly_usage.models.len(), 1);
    assert_eq!(monthly_usage.models[0].name, "month");
    assert_eq!(monthly_usage.models[0].used, 6.0);

    let empty = count("2026-11-07T04:00:00Z", json!({ "limit_id": "premium", "primary": null, "secondary": null, "plan_type": "pro" }));
    let mixed = [full.clone(), empty.clone(), line(json!({ "type": "event_msg", "payload": { "type": "agent_message" } }))].concat();
    assert_eq!(parse_rollout(&mixed).unwrap().updated_at, Some(at_ms));
    assert_eq!(parse_rollout(&empty), None);
    assert_eq!(parse_rollout("not json\n"), None);
}

#[test]
fn context_tokens_come_from_the_newest_model_call() {
    use super::sessions::{parse_claude_tail, parse_codex_tail};
    let claude = [
        line(json!({"type": "assistant", "message": {"model": "claude-opus-5-5", "content": [], "usage": {"input_tokens": 1, "output_tokens": 2}}})),
        line(json!({"type": "assistant", "message": {"model": "claude-opus-5-5", "content": [], "usage": {"input_tokens": 10, "cache_creation_input_tokens": 200, "cache_read_input_tokens": 8000, "output_tokens": 400}}})),
        line(json!({"type": "assistant", "message": {"model": "<synthetic>", "content": [], "usage": {"input_tokens": 0, "output_tokens": 0}}})),
    ]
    .concat();
    let parsed = parse_claude_tail(&claude);
    assert_eq!((parsed.context_tokens, parsed.context_percent), (Some(8210), Some(1)));
    assert_eq!(parse_claude_tail(&line(json!({"type": "user", "message": {"content": "hi"}}))).context_tokens, None);
    let third_party = line(json!({"type": "assistant", "message": {"model": "glm-4.6", "content": [], "usage": {"input_tokens": 5000}}}));
    let parsed = parse_claude_tail(&third_party);
    assert_eq!((parsed.context_tokens, parsed.context_percent), (Some(5000), None));

    let codex = [
        line(json!({"type": "event_msg", "payload": {"type": "token_count", "info": {"last_token_usage": {"total_tokens": 900}}}})),
        line(json!({"type": "event_msg", "payload": {"type": "token_count", "info": {"last_token_usage": {"total_tokens": 24_800}}}})),
        line(json!({"type": "event_msg", "payload": {"type": "token_count", "info": null}})),
    ]
    .concat();
    let parsed = parse_codex_tail(&codex);
    assert_eq!((parsed.context_tokens, parsed.context_percent), (Some(24_800), None));
    let with_window = line(json!({"type": "event_msg", "payload": {"type": "token_count", "info": {"last_token_usage": {"total_tokens": 140_000}, "model_context_window": 272_000}}}));
    let parsed = parse_codex_tail(&with_window);
    assert_eq!((parsed.context_tokens, parsed.context_percent), (Some(140_000), Some(49)));
}
#[cfg(windows)]
#[test]
fn a_symlinked_file_is_not_written() {
    let dir = std::env::temp_dir().join(format!("fuyu-symlink-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let target = dir.join("target.md");
    let link = dir.join("link.md");
    std::fs::write(&target, "old").unwrap();
    if std::os::windows::fs::symlink_file(&target, &link).is_err() {
        let _ = std::fs::remove_file(&target);
        let _ = std::fs::remove_dir(&dir);
        return;
    }
    assert!(super::write_text_file(&link, "new").unwrap_err().contains("is a symlink"));
    assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "old");
    let _ = std::fs::remove_file(&link);
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_dir(&dir);
}

#[test]
fn each_saved_notification_is_a_file_and_the_newest_of_a_session_decides() {
    use super::notifications::saved_notifications;
    use super::snapshot::current_unix_millis;

    let (_home, app) = temp_dirs();
    let dir = app.join(super::notifications::NOTIFICATIONS_DIR);
    fs::create_dir_all(&dir).unwrap();
    let save = |name: &str, text: &str| {
        fs::write(dir.join(name), text).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    save("claudeCode-1.json", r#"{"hook_event_name":"PermissionRequest","session_id":"s1"}"#);
    save("claudeCode-2.json", r#"{"hook_event_name":"PermissionRequest","session_id":"s2"}"#);
    save("claudeCode-3.json", r#"{"hook_event_name":"PreCompact","session_id":"s3"}"#);
    save("claudeCode-4.json", r#"{"hook_event_name":"PreCompact","session_id":"s4"}"#);
    save("claudeCode-5.json", r#"{"hook_event_name":"PostCompact","session_id":"s4"}"#);
    save("claudeCode-6.json", r#"{"hook_event_name":"Notification","notification_type":"idle_prompt","session_id":"s1"}"#);
    save("claudeCode-7.json", "not json");
    let now = current_unix_millis();

    let saved = saved_notifications(&dir, now, false);
    assert_eq!(saved.waiting.keys().collect::<Vec<_>>(), vec!["s2"]);
    assert_eq!(saved.compacting.keys().collect::<Vec<_>>(), vec!["s3"]);
    assert_eq!(saved.sessions.len(), 4);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 7);

    assert_eq!(saved_notifications(&dir, now, true), saved);
    let mut left: Vec<String> = fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, ["claudeCode-2.json", "claudeCode-3.json", "claudeCode-5.json", "claudeCode-6.json", "claudeCode-7.json"]);

    assert!(saved_notifications(&dir, now + 11 * 60 * 1000, false).compacting.is_empty());
    assert_eq!(saved_notifications(&dir, now + 25 * 60 * 60 * 1000, true), Default::default());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
}

#[test]
fn a_background_task_waking_the_session_is_not_a_prompt() {
    use super::sessions::parse_claude_tail;
    use super::title::user_prompt_in_record;

    let notification = "<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n</task-notification>";
    let wake = line(json!({"type": "user", "timestamp": "2026-11-06T07:20:00Z", "origin": {"kind": "task-notification", "producer": "session-task"},
        "message": {"role": "user", "content": notification}}));
    assert_eq!(user_prompt_in_record(&wake), None);
    assert_eq!(user_prompt_in_record(&user_line(json!(notification))), None);

    let transcript = [
        line(json!({"type": "user", "timestamp": "2026-11-06T07:10:00Z", "message": {"role": "user", "content": "跑一遍测试"}})),
        line(json!({"type": "user", "timestamp": "2026-11-06T07:10:05Z", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t",
            "content": "Command running in background with ID: b1. Output is being written to: x"}]}})),
        line(json!({"type": "assistant", "timestamp": "2026-11-06T07:10:06Z", "message": {"role": "assistant", "stop_reason": "end_turn",
            "content": [{"type": "text", "text": "测试在后台跑。\n\n⋯"}]}})),
        wake,
        line(json!({"type": "assistant", "timestamp": "2026-11-06T07:20:02Z", "message": {"role": "assistant",
            "content": [{"type": "tool_use", "id": "t2", "name": "Read", "input": {}}]}})),
    ]
    .concat();
    let parsed = parse_claude_tail(&transcript);
    assert_eq!(parsed.last_prompt.as_deref(), Some("跑一遍测试"));
    assert_eq!(parsed.turn_started_at, Some(1_793_948_400_000 + 600_000));
}

#[test]
fn hooks_from_before_the_rename_count_as_outdated_and_are_replaced() {
    use super::claude_hooks::{claude_code_hook_entries, install_claude_code_hook_events};
    use super::codex_hooks::{build_codex_hook_block, remove_managed_codex_hook_block};
    use super::hooks_state::{claude_code_hooks_state, codex_hooks_state, script_outdated, HookInstallState};

    let old_running = Path::new(r"C:\Users\me\AppData\Roaming\com.focusd.island\focusd-agent-running.cmd");
    let old_status = Path::new(r"C:\Users\me\AppData\Roaming\com.focusd.island\focusd-agent-status.ps1");
    let running = Path::new(r"C:\Users\me\AppData\Roaming\com.tixxin.fuyu\fuyu-agent-running.cmd");
    let status = Path::new(r"C:\Users\me\AppData\Roaming\com.tixxin.fuyu\fuyu-agent-status.ps1");

    let old_block = build_codex_hook_block(old_running, old_status, false)
        .replace("# BEGIN Fuyu Agent Status Hooks", "# BEGIN FocuSD Agent Status Hooks")
        .replace("# END Fuyu Agent Status Hooks", "# END FocuSD Agent Status Hooks");
    let config = format!("model = \"x\"\n\n{old_block}\n[profiles.mine]\nmodel = \"y\"\n");
    assert_eq!(codex_hooks_state(Some(&config), running, status, None), HookInstallState::Outdated);
    let cleaned = remove_managed_codex_hook_block(&config);
    assert!(!cleaned.contains("focusd-agent-") && !cleaned.contains("FocuSD Agent Status Hooks"), "{cleaned}");
    assert!(cleaned.contains("[profiles.mine]") && cleaned.starts_with("model = \"x\""));

    let legacy_message_block = build_codex_hook_block(running, status, false)
        .replace("Updating Fuyu agent status", "Updating FocuSD agent status");
    assert_eq!(codex_hooks_state(Some(&legacy_message_block), running, status, None), HookInstallState::Current);
    assert!(!script_outdated(
        Some("throw \"Timed out waiting for the FocuSD agent status file lock.\"\n"),
        "throw \"Timed out waiting for the Fuyu agent status file lock.\"\n",
        true,
    ));

    let mut hooks = serde_json::Map::new();
    let users = json!({ "hooks": [{ "type": "command", "command": "notify-send hi" }] });
    hooks.insert("Stop".into(), json!([users.clone()]));
    install_claude_code_hook_events(&mut hooks, claude_code_hook_entries(old_running, old_status));
    let settings = json!({ "hooks": hooks.clone() }).to_string();
    assert_eq!(claude_code_hooks_state(Some(&settings), running, status, None), HookInstallState::Outdated);
    install_claude_code_hook_events(&mut hooks, claude_code_hook_entries(running, status));
    let text = serde_json::Value::Object(hooks.clone()).to_string();
    assert!(!text.contains("focusd-agent-") && text.contains("fuyu-agent-"), "{text}");
    assert!(hooks["Stop"].as_array().unwrap().contains(&users));
}

#[test]
fn codex_trust_records_inside_the_block_survive_check_and_repair() {
    use super::codex_hooks::{build_codex_hook_block, install_codex_status_hooks, uninstall_codex_status_hooks};
    use super::hooks_state::{codex_hooks_state, HookInstallState};

    let dir = std::env::temp_dir().join(format!("fuyu-codex-trust-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let config_path = dir.join("config.toml");
    let running = dir.join("fuyu-agent-running.sh");
    let status = dir.join("fuyu-agent-status.sh");
    let end = "# END Fuyu Agent Status Hooks";
    let key = |event: &str| format!("[hooks.state.\"{}:{event}\"]", config_path.display());
    let trust = format!(
        "[hooks.state]\n\n{}\ntrusted_hash = \"sha256:5c1d62\"\n\n{}\ntrusted_hash = \"sha256:36bf66\"\n\n",
        key("permission_request:0:0"),
        key("stop:0:0"),
    );
    let block = build_codex_hook_block(&running, &status, false);
    let trusted = format!("model = \"gpt-5\"\n\n{}", block.replace(end, &format!("{trust}{end}")));
    assert!(trusted.find("trusted_hash") < trusted.find(end));
    assert_eq!(codex_hooks_state(Some(&trusted), &running, &status, Some(false)), HookInstallState::Current);
    assert_eq!(
        codex_hooks_state(Some(&trusted.replace('\n', "\r\n")), &running, &status, Some(false)),
        HookInstallState::Current
    );
    let edited = trusted.replace("timeout = 5\n", "timeout = 6\n");
    assert_eq!(codex_hooks_state(Some(&edited), &running, &status, Some(false)), HookInstallState::Outdated);

    fs::write(&config_path, &edited).unwrap();
    install_codex_status_hooks(&config_path, &running, &status, false).unwrap();
    let repaired = fs::read_to_string(&config_path).unwrap();
    assert_eq!(repaired, trusted);
    install_codex_status_hooks(&config_path, &running, &status, false).unwrap();
    assert_eq!(fs::read_to_string(&config_path).unwrap(), trusted);

    let outside = format!("{trust}model = \"gpt-5\"\n");
    fs::write(&config_path, format!("{outside}\n{block}")).unwrap();
    install_codex_status_hooks(&config_path, &running, &status, false).unwrap();
    let installed = fs::read_to_string(&config_path).unwrap();
    assert_eq!(installed.matches("trusted_hash").count(), 2, "{installed}");

    fs::write(&config_path, &trusted).unwrap();
    uninstall_codex_status_hooks(&config_path).unwrap();
    assert_eq!(fs::read_to_string(&config_path).unwrap(), "model = \"gpt-5\"\n");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_rename_wins_over_the_agent_title_and_the_newest_one_counts() {
    use super::session_scan::pick_title;
    use super::sessions::parse_claude_tail;
    let line = |value: serde_json::Value| format!("{value}\n");
    let tail = [
        line(serde_json::json!({"type": "custom-title", "customTitle": "旧名字", "sessionId": "s1"})),
        line(serde_json::json!({"type": "ai-title", "aiTitle": "自动生成的标题", "sessionId": "s1"})),
        line(serde_json::json!({"type": "custom-title", "customTitle": "  发版\n准备  ", "sessionId": "s1"})),
    ]
    .concat();
    let parsed = parse_claude_tail(&tail);
    assert_eq!(parsed.custom_title.as_deref(), Some("发版 准备"));
    assert_eq!(parsed.title.as_deref(), Some("自动生成的标题"));
    let some = |text: &str| Some(text.to_string());
    assert_eq!(pick_title(some("发版 准备"), some("自动"), some("问"), some("fuyu")), (some("发版 准备"), Some("rename")));
    assert_eq!(pick_title(None, some("自动"), some("问"), some("fuyu")), (some("自动"), Some("agent")));
    assert_eq!(pick_title(None, None, some("问"), some("fuyu")), (some("问"), Some("prompt")));
    assert_eq!(pick_title(None, None, None, some("fuyu")), (some("fuyu"), Some("folder")));
    assert_eq!(pick_title(None, None, None, None), (None, None));
}

#[cfg(not(windows))]
#[test]
fn mac_hook_scripts_write_what_the_island_reads() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let dir = std::env::temp_dir().join(format!("fuyu-mac-hooks-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    super::install_agent_hook_scripts(&dir).unwrap();
    let run = |script: &str, args: &[&str], input: &str| {
        let mut child = Command::new("/bin/sh")
            .arg(dir.join(script))
            .args(args)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        assert!(child.wait().unwrap().success(), "{script} {args:?}");
    };

    run(super::AGENT_RUNNING_SCRIPT_FILE_NAME, &["claudeCode"], "");
    assert!(dir.join("agent-claudeCode-running.flag").exists());
    let other = serde_json::json!({
        "phase": "running",
        "name": "我的代理",
        "title": "修复😀",
        "cwd": "/Users/a/项目",
        "sessionsDir": "/Users/a/会话",
        "transcriptDir": "/Users/a/记录",
        "updatedAt": 7
    });
    fs::write(
        dir.join("agent-status.json"),
        serde_json::json!({ "my-agent": other, "updatedAt": 7 }).to_string(),
    )
    .unwrap();
    run(super::AGENT_STATUS_SCRIPT_FILE_NAME, &["codex", "running", "t-1"], "");
    run(super::AGENT_STATUS_SCRIPT_FILE_NAME, &["claudeCode", "completed"], "");
    let status: super::PersistedAgentStatus = serde_json::from_str(&fs::read_to_string(dir.join("agent-status.json")).unwrap()).unwrap();
    assert_eq!(status.agents["codex"].phase, "running");
    assert_eq!(status.agents["claudeCode"].phase, "completed");
    assert_eq!(status.third_party["my-agent"].name.as_deref(), Some("我的代理"));
    assert_eq!(status.third_party["my-agent"].title.as_deref(), Some("修复😀"));
    assert_eq!(status.third_party["my-agent"].cwd.as_deref(), Some("/Users/a/项目"));
    assert_eq!(status.third_party["my-agent"].sessions_dir.as_deref(), Some("/Users/a/会话"));
    assert_eq!(status.third_party["my-agent"].transcript_dir.as_deref(), Some("/Users/a/记录"));
    assert!(!dir.join("agent-claudeCode-running.flag").exists());

    let pending_dir = dir.join("agent-status-pending");
    fs::create_dir_all(&pending_dir).unwrap();
    let future = super::snapshot::current_unix_millis() + 60_000;
    let newer_codex = pending_dir.join(format!("codex-{future}-999.json"));
    fs::write(&newer_codex, serde_json::json!({ "phase": "completed", "updatedAt": future }).to_string()).unwrap();
    fs::write(pending_dir.join("my-agent-30-888.json"), serde_json::json!({ "phase": "completed", "updatedAt": 30 }).to_string()).unwrap();

    let lock_dir = dir.join("agent-status.json.lock");
    fs::create_dir_all(&lock_dir).unwrap();
    fs::write(lock_dir.join("pid"), format!("{}\n", std::process::id())).unwrap();
    run(super::AGENT_STATUS_SCRIPT_FILE_NAME, &["codex", "failed"], "");
    assert!(lock_dir.join("pid").is_file());
    assert!(newer_codex.is_file());
    assert_eq!(super::read_agent_status_in(&dir).agents["codex"].phase, "completed");

    fs::remove_dir_all(&lock_dir).unwrap();
    run(super::AGENT_STATUS_SCRIPT_FILE_NAME, &["codex", "running"], "");
    let merged: super::PersistedAgentStatus = serde_json::from_str(&fs::read_to_string(dir.join("agent-status.json")).unwrap()).unwrap();
    assert_eq!(merged.agents["codex"].phase, "completed");
    assert_eq!(merged.agents["codex"].updated_at, future);
    assert_eq!(merged.updated_at, future);
    assert_eq!(merged.third_party["my-agent"].phase, "completed");
    assert_eq!(merged.third_party["my-agent"].name.as_deref(), Some("我的代理"));
    assert_eq!(merged.third_party["my-agent"].title.as_deref(), Some("修复😀"));
    assert_eq!(merged.third_party["my-agent"].cwd.as_deref(), Some("/Users/a/项目"));
    assert_eq!(merged.third_party["my-agent"].sessions_dir.as_deref(), Some("/Users/a/会话"));
    assert_eq!(merged.third_party["my-agent"].transcript_dir.as_deref(), Some("/Users/a/记录"));
    assert_eq!(fs::read_dir(&pending_dir).unwrap().count(), 0);

    fs::create_dir_all(&lock_dir).unwrap();
    fs::write(lock_dir.join("pid"), format!("{}\n", std::process::id())).unwrap();
    assert!(std::process::Command::new("touch").args(["-t", "202001010000"]).arg(&lock_dir).status().unwrap().success());
    run(super::AGENT_STATUS_SCRIPT_FILE_NAME, &["codex", "failed"], "");
    assert!(!lock_dir.exists(), "a lock nobody has touched for minutes is taken over");
    let after_clock_went_back: super::PersistedAgentStatus = serde_json::from_str(&fs::read_to_string(dir.join("agent-status.json")).unwrap()).unwrap();
    assert_eq!(after_clock_went_back.agents["codex"].phase, "failed");
    assert!(after_clock_went_back.updated_at < future);

    let start = r#"{"session_id":"s-1","cwd":"/Users/a/中文 \"q\"","source":"startup"}"#;
    run(super::AGENT_SESSION_SCRIPT_FILE_NAME, &["claudeCode", "start"], start);
    run(super::AGENT_SESSION_SCRIPT_FILE_NAME, &["claudeCode", "end"], r#"{"session_id":"s-1","reason":"exit"}"#);
    let record = super::session_records::read(&dir, "s-1").unwrap();
    assert_eq!(record.provider.as_deref(), Some("claudeCode"));
    assert_eq!(record.source.as_deref(), Some("startup"));
    assert_eq!(record.end_reason.as_deref(), Some("exit"));
    assert!(record.ended_at.is_some());

    run(super::AGENT_RUNNING_SCRIPT_FILE_NAME, &["claudeCode", "notification"], r#"{"hook_event_name":"Notification"}"#);
    assert_eq!(fs::read_dir(dir.join("agent-notifications")).unwrap().count(), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(target_os = "macos")]
#[test]
fn a_mac_editors_command_line_is_found_inside_its_app_bundle() {
    use super::editor_extension::find_mac_cli;
    let root = std::env::temp_dir().join(format!("fuyu-mac-cli-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let bundle = root.join("Visual Studio Code.app");
    let bin = bundle.join("Contents").join("Resources").join("app").join("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("code"), "").unwrap();
    let exe = bundle.join("Contents").join("MacOS").join("Code");
    assert_eq!(find_mac_cli("visual studio code", Some(&exe), &[], &[]), Some(bin.join("code")));
    assert_eq!(find_mac_cli("visual studio code", None, &[], std::slice::from_ref(&root)), Some(bin.join("code")));
    assert_eq!(find_mac_cli("cursor", None, &[], std::slice::from_ref(&root)), None);
    let _ = fs::remove_dir_all(&root);
}

mod approval_hooks_without_the_installed_endpoint {
    use super::super::claude_hooks::{install_claude_code_status_hooks, ApprovalHook};
    use super::temp_dirs;
    use serde_json::Value;
    use std::{fs, path::Path};

    fn hook_count(settings: &Path, url: &str) -> usize {
        let text: Value = serde_json::from_str(&fs::read_to_string(settings).unwrap()).unwrap();
        text["hooks"].as_object().unwrap().values().flat_map(|entries| entries.as_array().unwrap()).filter(|entry| entry.to_string().replace(['\'', '"', '\\'], "").contains(url)).count()
    }

    #[test]
    fn a_development_build_that_cannot_read_the_installed_endpoint_keeps_the_approval_hooks() {
        let (home, _app) = temp_dirs();
        let settings = home.join(".claude").join("settings.json");
        let (running, status) = (Path::new("/fuyu/fuyu-agent-running.sh"), Path::new("/fuyu/fuyu-agent-status.sh"));
        install_claude_code_status_hooks(&settings, running, status, Some(&ApprovalHook), false).unwrap();
        let counts = || ["fuyu-agent-approval", "claudeCode question", "claudeCode activity", "fuyu-agent-status"].map(|text| hook_count(&settings, text));
        let before = counts();
        assert!(before[0] == 8 && before[1] == 1 && before[2] == 6 && before[3] > 0);

        install_claude_code_status_hooks(&settings, running, status, None, true).unwrap();
        assert_eq!(counts(), before);

        install_claude_code_status_hooks(&settings, running, status, None, false).unwrap();
        assert_eq!(hook_count(&settings, "fuyu-agent-approval"), 0, "with approvals off the installed app removes them");
    }
}

#[test]
fn workbuddy_session_registry_and_multi_window_fallback_matching() {
    use super::session_process::running_sessions_in_dirs;
    use super::window_focus::{best_window, candidate_summary, fallback_target_window, SessionHints, WindowCandidate};
    use super::workbuddy;

    let (home, _app) = temp_dirs();
    let pid = std::process::id();
    let started = fuyu_platform::platform::process_times::start_time(pid);
    let wb_sessions = home.join(".workbuddy").join("sessions");
    let wbai_sessions = home.join(".workbuddy-ai").join("sessions");
    fs::create_dir_all(&wb_sessions).unwrap();
    fs::create_dir_all(&wbai_sessions).unwrap();
    let write_entry = |dir: &Path, id: &str| {
        let mut entry = json!({ "sessionId": id, "pid": pid });
        if let Some(ticks) = started {
            entry["procStart"] = json!(ticks);
        }
        fs::write(dir.join(format!("{pid}.json")), entry.to_string()).unwrap();
    };
    write_entry(&wb_sessions, "wb-cn-1");
    write_entry(&wbai_sessions, "wb-ai-2");
    let dirs = workbuddy::session_dirs(&home);
    assert!(dirs.contains(&wb_sessions));
    assert!(dirs.contains(&wbai_sessions));
    let running = running_sessions_in_dirs(&dirs);
    assert_eq!(running.get("wb-cn-1"), Some(&pid));
    assert_eq!(running.get("wb-ai-2"), Some(&pid));

    let windows = [
        WindowCandidate { title: "WorkBuddy - other".into(), app: "workbuddy".into() },
        WindowCandidate { title: "main.rs - fuyu - WorkBuddy AI".into(), app: "workbuddy ai".into() },
    ];
    let hints = SessionHints { folder: Some("fuyu"), ancestors: &[], title: None, is_codex: false };
    assert_eq!(best_window(&windows, &hints), Some(1));

    let fallbacks = [
        WindowCandidate { title: String::new(), app: "workbuddy".into() },
        WindowCandidate { title: "WorkBuddy".into(), app: "workbuddy".into() },
        WindowCandidate { title: String::new(), app: "workbuddy".into() },
    ];
    let owners = [100u32, 100, 100];
    let visible = [false, false, true];
    let empty_hints = SessionHints::default();
    assert_eq!(
        fallback_target_window(&fallbacks, &owners, &visible, &[100], &["workbuddy".into()], &empty_hints),
        Some(2)
    );
    let hidden_only = [false, false, false];
    assert_eq!(
        fallback_target_window(&fallbacks, &owners, &hidden_only, &[100], &["workbuddy".into()], &empty_hints),
        Some(1)
    );
    assert_eq!(
        candidate_summary(&[
            WindowCandidate { title: "a".into(), app: "code".into() },
            WindowCandidate { title: "b".into(), app: "code".into() },
            WindowCandidate { title: "c".into(), app: "workbuddy".into() },
        ]),
        "code:2|workbuddy:1"
    );
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn reinstall_local_hooks_skips_when_auto_hooks_disallowed_for_env_home() {
    use super::hooks_state::HookInstallState;
    use super::{may_auto_change_hooks_for, read_agent_hooks_state_in, reinstall_local_hooks_in, AGENT_RUNNING_SCRIPT_FILE_NAME};
    use fuyu_base::home_dir::Source;

    assert!(may_auto_change_hooks_for(None, Source::Default));
    assert!(may_auto_change_hooks_for(None, Source::Pointer));
    assert!(may_auto_change_hooks_for(None, Source::Portable));
    assert!(!may_auto_change_hooks_for(None, Source::Env));
    assert!(!may_auto_change_hooks_for(Some(1), Source::Default));

    let (home, real_app) = temp_dirs();
    let env_app = home.join("env-fuyu");
    let moved_app = home.join("moved-fuyu");
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::create_dir_all(home.join(".codex")).unwrap();
    super::per_agent_hooks::install_in(
        &real_app,
        &home,
        &["claudeCode".to_string(), "codex".to_string()],
    )
    .unwrap();
    let before_claude = fs::read_to_string(home.join(".claude/settings.json")).unwrap();
    let before_codex = fs::read_to_string(home.join(".codex/config.toml")).unwrap();

    assert!(!reinstall_local_hooks_in(&env_app, &home, may_auto_change_hooks_for(None, Source::Env)).unwrap());
    assert!(!env_app.join(AGENT_RUNNING_SCRIPT_FILE_NAME).exists());
    assert_eq!(fs::read_to_string(home.join(".claude/settings.json")).unwrap(), before_claude);
    assert_eq!(fs::read_to_string(home.join(".codex/config.toml")).unwrap(), before_codex);

    assert!(reinstall_local_hooks_in(&moved_app, &home, may_auto_change_hooks_for(None, Source::Pointer)).unwrap());
    let moved_state = read_agent_hooks_state_in(&moved_app, &home);
    assert_eq!(moved_state.agents.get("claudeCode"), Some(&HookInstallState::Current));
    assert_eq!(moved_state.agents.get("codex"), Some(&HookInstallState::Current));

    let _ = fs::remove_dir_all(&home);
    let _ = fs::remove_dir_all(&real_app);
}

#[test]
fn stale_or_closed_background_sessions_settle_to_done_and_long_turns_keep_start_time() {
    use super::markers::AGENT_RUNNING_STALE_AFTER_MS;
    use super::sessions::{claude_turn_started_at, expire_stale_background, parse_claude_tail, AgentSessionSummary};
    use super::tool_call::claude_tool_call;

    let now = 2_000_000_000_i64;
    let mut stale_bg = AgentSessionSummary {
        provider: "claudeCode",
        session_id: "s1".into(),
        cwd: None,
        title: None,
        title_source: None,
        model: None,
        effort: None,
        phase: "completed",
        last_message: Some("done".into()),
        reply_marker: Some("background"),
        reply_asks: false,
        updated_at: now - AGENT_RUNNING_STALE_AFTER_MS - 1,
        host: None,
        turn_started_at: None,
        last_prompt: None,
        current_tool: None,
        permission_mode: None,
        subagents: 0,
        background_tasks: 0,
        compacting: false,
        todos: None,
        closed: false,
        remote_host: None,
        context_tokens: None,
        context_percent: None,
        parent_id: None,
        failure_reason: None,
    };
    expire_stale_background(&mut stale_bg, now, AGENT_RUNNING_STALE_AFTER_MS);
    assert_eq!(stale_bg.reply_marker, None);

    let mut fresh_bg = AgentSessionSummary { updated_at: now - 60_000, reply_marker: Some("background"), ..stale_bg.clone() };
    expire_stale_background(&mut fresh_bg, now, AGENT_RUNNING_STALE_AFTER_MS);
    assert_eq!(fresh_bg.reply_marker, Some("background"));

    let mut closed_bg = AgentSessionSummary { updated_at: now - 60_000, reply_marker: Some("background"), background_tasks: 2, closed: true, ..stale_bg };
    expire_stale_background(&mut closed_bg, now, AGENT_RUNNING_STALE_AFTER_MS);
    assert_eq!((closed_bg.reply_marker, closed_bg.background_tasks), (None, 0));

    let long_tail = [
        r#"{"type":"user","timestamp":"2026-12-13T05:10:00Z","turnOrigin":"peer","message":{"role":"user","content":"peer wake"}}"#,
        r#"{"type":"assistant","timestamp":"2026-12-13T05:10:02Z","message":{"stop_reason":"tool_use","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cd /work/Fuyu\ngrep -n foo bar.ts"}}]}}"#,
    ]
    .join("\n");
    let parsed = parse_claude_tail(&long_tail);
    assert_eq!(parsed.turn_started_at, None);
    assert_eq!(parsed.earliest_turn_at, super::sessions::parse_timestamp_ms("2026-12-13T05:10:00Z"));
    assert_eq!(claude_turn_started_at(&long_tail), super::sessions::parse_timestamp_ms("2026-12-13T05:10:00Z"));
    assert_eq!(
        parsed.current_tool.as_ref().and_then(|tool| tool.detail.as_deref()),
        Some("cd /work/Fuyu; grep -n foo bar.ts")
    );

    let multi = claude_tool_call(&serde_json::json!([
        {"type": "tool_use", "name": "Bash", "input": {"command": "pnpm check &&\npnpm build \\\n  --force"}}
    ]))
    .unwrap();
    assert_eq!(multi.detail.as_deref(), Some("pnpm check && pnpm build --force"));
}
