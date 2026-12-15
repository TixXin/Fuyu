use super::*;
use serde_json::json;
use std::time::{Duration, SystemTime};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-antigravity-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn save(app_dir: &Path, name: &str, input: &str, ago_ms: u64) {
    let dir = app_dir.join(SAVED_DIR);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, input).unwrap();
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_millis(ago_ms)).unwrap();
}

const CLI_STOP: &str = r#"{"conversationId":"a2706318","cwd":"C:\\work\\demo","workspacePaths":["C:/work/demo"],"hookEventName":"Stop","fullyIdle":true,"terminationReason":"NO_TOOL_CALL","lastUserInput":"Reply with the single word: pong","modelName":"gemini-3.8-flash-high"}"#;
const INPUT: &str = r#"{"conversationId":"c1","workspacePaths":["D:\\work\\demo"],"modelName":"Gemini 3.8 Flash","lastUserInput":"fix the login page"}"#;

#[test]
fn the_newest_hook_input_of_each_conversation_decides() {
    let app_dir = temp_dir("sessions");
    let now = system_time_to_unix_millis(SystemTime::now()).unwrap();
    save(&app_dir, "running-1.json", INPUT, 5_000);
    save(&app_dir, "stop-2.json", INPUT, 1_000);
    save(&app_dir, "running-3.json", &INPUT.replace("c1", "c2").replace(r"D:\\work", "file:///D:/work"), 1_000);
    save(&app_dir, "running-4.json", &INPUT.replace("c1", "c3"), 2 * 60 * 60 * 1000);
    save(&app_dir, "other-5.json", INPUT, 1_000);
    let mut listed = sessions(&app_dir, now, 60 * 60 * 1000);
    listed.sort_by(|a, b| a.session_id.cmp(&b.session_id));
    let phases: Vec<(&str, &str)> = listed.iter().map(|s| (s.session_id.as_str(), s.phase)).collect();
    assert_eq!(phases, [("c1", "completed"), ("c2", "running")]);
    let first = &listed[0];
    assert_eq!(first.provider, PROVIDER);
    assert_eq!(first.cwd.as_deref(), Some(r"D:\work\demo"));
    assert_eq!(first.title.as_deref(), Some("fix the login page"));
    assert_eq!(first.model.as_deref(), Some("Gemini 3.8 Flash"));
    assert_eq!(listed[1].cwd.as_deref(), Some(r"D:/work\demo"));
    assert!(!app_dir.join(SAVED_DIR).join("running-1.json").exists());
    save(&app_dir, "stop-6.json", CLI_STOP, 1_000);
    let cli = sessions(&app_dir, now, 60 * 60 * 1000).into_iter().find(|s| s.session_id == "a2706318").unwrap();
    assert_eq!((cli.phase, cli.cwd.as_deref()), ("completed", Some(r"C:\work\demo")));
    assert_eq!(cli.reply_marker, None);
    fs::remove_dir_all(&app_dir).unwrap();
}

#[test]
fn an_open_question_waits_for_the_user_until_it_is_answered() {
    let app_dir = temp_dir("question");
    let now = system_time_to_unix_millis(SystemTime::now()).unwrap();
    let asked = INPUT.replace(
        r#""lastUserInput""#,
        r#""hookEventName":"PreToolUse","toolCall":{"id":"t1","name":"ask_question","args":{"questions":[{"question":"Which port?","options":["3000","8080"],"is_multi_select":false}]}},"lastUserInput""#,
    );
    save(&app_dir, "running-1.json", INPUT, 3_000);
    save(&app_dir, "ask-2.json", &asked, 2 * 60 * 60 * 1000 - 1);
    let listed = sessions(&app_dir, now, 3 * 60 * 60 * 1000);
    assert_eq!((listed[0].phase, listed[0].current_tool.as_ref()), ("running", None));
    save(&app_dir, "ask-3.json", &asked, 1_000);
    let waiting = sessions(&app_dir, now, 60 * 60 * 1000).remove(0);
    assert_eq!(waiting.phase, "waiting");
    let tool = waiting.current_tool.unwrap();
    assert_eq!((tool.name.as_str(), tool.detail.as_deref()), (QUESTION_TOOL, Some("Which port?")));
    assert_eq!(waiting.title.as_deref(), Some("fix the login page"));
    save(&app_dir, "running-4.json", &asked.replace("PreToolUse", "PostToolUse"), 500);
    let answered = sessions(&app_dir, now, 60 * 60 * 1000).remove(0);
    assert_eq!(answered.phase, "running");
    fs::remove_dir_all(&app_dir).unwrap();
}

#[test]
fn the_last_reply_comes_from_the_transcript() {
    let app_dir = temp_dir("transcript");
    let now = system_time_to_unix_millis(SystemTime::now()).unwrap();
    let transcript = app_dir.join("transcript_full.jsonl");
    let line = |kind: &str, content: &str| json!({ "type": kind, "status": "DONE", "content": content }).to_string();
    let lines = [
        line("USER_INPUT", "<USER_REQUEST>\nfix it\n</USER_REQUEST>"),
        line("PLANNER_RESPONSE", "Looking."),
        line("GENERIC", ""),
        line("PLANNER_RESPONSE", "Fixed the **login** page.\n\n✓"),
        line("PLANNER_RESPONSE", ""),
    ];
    fs::write(&transcript, lines.join("\n")).unwrap();
    let mut input: Value = serde_json::from_str(CLI_STOP).unwrap();
    input["transcriptPath"] = json!(transcript.to_string_lossy());
    save(&app_dir, "stop-1.json", &input.to_string(), 1_000);
    let listed = sessions(&app_dir, now, 60 * 60 * 1000);
    assert_eq!((listed[0].reply_marker, listed[0].last_message.as_deref()), (Some("done"), Some("Fixed the login page.")));
    assert_eq!(last_reply(&[lines[0].clone(), lines[1].clone(), line("USER_INPUT", "again")].join("\n")), None);
    fs::remove_dir_all(&app_dir).unwrap();
}

#[test]
fn keeps_the_conversation_title_when_later_turns_only_say_continue() {
    let root = temp_dir("titles");
    let app_dir = root.join("app");
    let ag_dir = root.join(".gemini").join("antigravity");
    fs::create_dir_all(ag_dir.join("annotations")).unwrap();
    let now = system_time_to_unix_millis(SystemTime::now()).unwrap();

    let hook = |id: &str, last_input: &str, transcript: &Path| {
        json!({
            "conversationId": id,
            "artifactDirectoryPath": ag_dir.join("brain").join(id).to_string_lossy(),
            "transcriptPath": transcript.to_string_lossy(),
            "cwd": "/work/fuyu",
            "lastUserInput": last_input,
            "modelName": "claude-sonnet-4-6",
        })
        .to_string()
    };
    let write_transcript = |id: &str, lines: &[Value]| -> PathBuf {
        let path = ag_dir.join("brain").join(id).join(".system_generated").join("logs").join("transcript_full.jsonl");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let body: Vec<String> = lines.iter().map(Value::to_string).collect();
        fs::write(&path, body.join("\n")).unwrap();
        path
    };

    let t_named = write_transcript("named", &[json!({ "step_index": 0, "type": "USER_INPUT", "content": "<USER_REQUEST>\ninitial prompt\n</USER_REQUEST>" })]);
    fs::write(
        ag_dir.join("annotations").join("named.pbtxt"),
        "title:\"插件第三版设置页面重设计\"  last_user_view_time:{seconds:1794951360  nanos:398000000}",
    )
    .unwrap();
    save(&app_dir, "running-named.json", &hook("named", "继续", &t_named), 1_000);

    let t_octal = write_transcript("octal", &[json!({ "step_index": 0, "type": "USER_INPUT", "content": "hi" })]);
    fs::write(
        ag_dir.join("annotations").join("octal.pbtxt"),
        r#"title: "Fix \"login\" \345\217\221\347\211\210""#,
    )
    .unwrap();
    save(&app_dir, "running-octal.json", &hook("octal", "继续", &t_octal), 1_000);

    let t_fresh = write_transcript(
        "fresh",
        &[
            json!({ "step_index": 0, "type": "USER_INPUT", "content": "<USER_REQUEST>\n继续排查 issue #746\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\ntime\n</ADDITIONAL_METADATA>" }),
            json!({ "step_index": 1, "type": "PLANNER_RESPONSE", "content": "working" }),
            json!({ "step_index": 2, "type": "USER_INPUT", "content": "<USER_REQUEST>\n继续\n</USER_REQUEST>" }),
        ],
    );
    save(&app_dir, "running-fresh.json", &hook("fresh", "继续", &t_fresh), 1_000);

    let t_archived = write_transcript("archived", &[json!({ "step_index": 0, "type": "USER_INPUT", "content": "old" })]);
    fs::write(
        ag_dir.join("annotations").join("archived.pbtxt"),
        "title:\"旧任务\" archived:true archival_status_timestamp:{seconds:1794933647 nanos:0}",
    )
    .unwrap();
    save(&app_dir, "stop-archived.json", &hook("archived", "继续", &t_archived), 1_000);

    let t_subagent = write_transcript(
        "subagent",
        &[json!({ "step_index": 0, "source": "SYSTEM", "type": "SYSTEM_MESSAGE", "content": "<SYSTEM_MESSAGE>\ndo D84.2\n</SYSTEM_MESSAGE>" })],
    );
    fs::write(ag_dir.join("annotations").join("subagent.pbtxt"), "last_user_view_time:{seconds:1}").unwrap();
    save(&app_dir, "stop-subagent.json", &hook("subagent", "", &t_subagent), 1_000);

    let mut listed = sessions(&app_dir, now, 60 * 60 * 1000);
    listed.sort_by(|a, b| a.session_id.cmp(&b.session_id));
    let got: Vec<_> = listed
        .iter()
        .map(|s| (s.session_id.as_str(), s.title.as_deref(), s.title_source, s.last_prompt.as_deref()))
        .collect();
    assert_eq!(
        got,
        [
            ("fresh", Some("继续排查 issue #746"), Some("prompt"), Some("继续")),
            ("named", Some("插件第三版设置页面重设计"), Some("agent"), Some("继续")),
            ("octal", Some("Fix \"login\" 发版"), Some("agent"), Some("继续")),
        ]
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn splits_the_thinking_level_off_the_model_and_reads_the_running_tool() {
    let split = |name: &str| model_and_effort(name);
    assert_eq!(split("gemini-3.8-flash-high"), ("Gemini 3.8 Flash".into(), Some("high".into())));
    assert_eq!(split("gemini-4-neon-high"), ("Gemini 4 Neon".into(), Some("high".into())));
    assert_eq!(split("Gemini 3.8 Flash (Medium)"), ("Gemini 3.8 Flash".into(), Some("medium".into())));
    assert_eq!(split("Gemini 3.8 Flash"), ("Gemini 3.8 Flash".into(), None));
    assert_eq!(split("claude-opus-5-5"), ("Opus 5.5".into(), None));
    let call = |name: &str, args: Value| json!({ "type": "PLANNER_RESPONSE", "input_tokens": 3000, "cache_read_tokens": 15000,
        "output_tokens": 500, "tool_calls": [{ "name": name, "args": args }] }).to_string();
    let user = json!({ "type": "USER_INPUT", "content": "go" }).to_string();
    let generic = json!({ "type": "GENERIC", "status": "RUNNING" }).to_string();
    let tail = [user.clone(), call("view_file", json!({ "AbsolutePath": "/w/src/main.rs" })), call("run_command", json!({ "CommandLine": "cargo test" })), generic].join("\n");
    let tool = running_tool(&tail).unwrap();
    assert_eq!((tool.name.as_str(), tool.detail.as_deref()), ("run_command", Some("cargo test")));
    assert_eq!(context_usage(&tail), (Some(18_000), None));
    let with_model = json!({ "type": "PLANNER_RESPONSE", "model": "gemini-4-neon-high", "input_tokens": 5_471, "cache_read_tokens": 23_376, "output_tokens": 230 }).to_string();
    assert_eq!(context_usage(&with_model), (Some(28_847), Some("gemini-4-neon-high".into())));
    let compacted = [with_model, json!({ "type": "CHECKPOINT", "input_tokens": 3_652, "cache_read_tokens": 510_532, "output_tokens": 5_688 }).to_string()].join("\n");
    assert_eq!(context_usage(&compacted), (None, None));
    assert_eq!(running_tool(&[call("read_file", json!({ "Path": "a.rs" })), user].join("\n")), None);
    let read = running_tool(&call("read_file", json!({ "Path": "C:\\w\\a.rs" }))).unwrap();
    assert_eq!(read.detail.as_deref(), Some("a.rs"));
}

fn head_reads_for(target: &Path) -> usize {
    HEAD_READS.lock().unwrap_or_else(PoisonError::into_inner).iter().filter(|path| path.as_path() == target).count()
}

fn corrupt_keeping_stamp(path: &Path) {
    let meta = fs::metadata(path).unwrap();
    let (len, modified) = (usize::try_from(meta.len()).unwrap(), meta.modified().unwrap());
    fs::write(path, vec![b' '; len]).unwrap();
    fs::File::options().write(true).open(path).unwrap().set_modified(modified).unwrap();
}

#[test]
fn skips_reading_transcript_head_when_annotation_title_is_present() {
    let root = temp_dir("lazy-head");
    let app_dir = root.join("app");
    let ag_dir = root.join(".gemini").join("antigravity");
    fs::create_dir_all(ag_dir.join("annotations")).unwrap();
    let now = system_time_to_unix_millis(SystemTime::now()).unwrap();
    let write_log = |id: &str, file: &str, lines: &[Value]| -> PathBuf {
        let path = ag_dir.join("brain").join(id).join("logs").join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, lines.iter().map(Value::to_string).collect::<Vec<_>>().join("\n")).unwrap();
        path
    };
    let hook = |id: &str, transcript: &Path| {
        json!({ "conversationId": id, "artifactDirectoryPath": ag_dir.join("brain").join(id).to_string_lossy(),
            "transcriptPath": transcript.to_string_lossy(), "cwd": "/work/fuyu", "lastUserInput": "继续" }).to_string()
    };

    let t_named = write_log("named-lazy", "transcript_full.jsonl", &[json!({ "type": "USER_INPUT", "content": "init" })]);
    fs::write(ag_dir.join("annotations").join("named-lazy.pbtxt"), "title:\"已有注解标题\"").unwrap();
    save(&app_dir, "stop-named.json", &hook("named-lazy", &t_named), 1_000);

    let t_named_sub = write_log("named-sub", "transcript_full.jsonl", &[json!({ "type": "SYSTEM_MESSAGE", "content": "sub" })]);
    fs::write(ag_dir.join("annotations").join("named-sub.pbtxt"), "title:\"带标题子会话\"").unwrap();
    save(&app_dir, "stop-named-sub.json", &hook("named-sub", &t_named_sub), 1_000);

    let t_unnamed_sub = write_log("unnamed-sub", "transcript_full.jsonl", &[json!({ "type": "SYSTEM_MESSAGE", "content": "sub" })]);
    save(&app_dir, "stop-unnamed-sub.json", &hook("unnamed-sub", &t_unnamed_sub), 1_000);

    let t_fresh_fallback = write_log("fresh-lazy", "transcript.jsonl", &[json!({ "type": "USER_INPUT", "content": "<USER_REQUEST>\nfirst prompt title\n</USER_REQUEST>" })]);
    save(&app_dir, "running-fresh.json", &hook("fresh-lazy", &t_fresh_fallback.with_file_name("transcript_full.jsonl")), 1_000);

    let mut listed = sessions_at(&app_dir, Some(&root), true, now, 60 * 60 * 1000);
    listed.sort_by(|a, b| a.session_id.cmp(&b.session_id));
    let titles: Vec<_> = listed.iter().map(|s| (s.session_id.as_str(), s.title.as_deref(), s.title_source)).collect();
    assert_eq!(titles, [
        ("fresh-lazy", Some("first prompt title"), Some("prompt")),
        ("named-lazy", Some("已有注解标题"), Some("agent")),
        ("named-sub", Some("带标题子会话"), Some("agent")),
    ]);
    assert_eq!((head_reads_for(&t_named), head_reads_for(&t_named_sub), head_reads_for(&t_unnamed_sub), head_reads_for(&t_fresh_fallback)), (0, 0, 1, 1));

    let _ = sessions_at(&app_dir, Some(&root), true, now, 60 * 60 * 1000);
    assert_eq!((head_reads_for(&t_named), head_reads_for(&t_unnamed_sub), head_reads_for(&t_fresh_fallback)), (0, 1, 1));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn caches_local_and_mirrored_session_files_until_stamp_changes() {
    let root = temp_dir("cache");
    let (local_app, local_home, mirror_home) = (root.join("local-app"), root.join("local-home"), root.join("mirror-home"));
    let mirror_app = mirror_home.join(".fuyu");
    let now = system_time_to_unix_millis(SystemTime::now()).unwrap();

    let local_ag = local_home.join(".gemini").join("antigravity");
    fs::create_dir_all(local_ag.join("annotations")).unwrap();
    let pbtxt = local_ag.join("annotations").join("loc1.pbtxt");
    fs::write(&pbtxt, "title:\"本地缓存标题\"").unwrap();

    let transcript = local_ag.join("brain").join("loc1").join("logs").join("transcript_full.jsonl");
    fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    let user_line = json!({ "type": "USER_INPUT", "content": "start" }).to_string();
    let reply_line = json!({ "type": "PLANNER_RESPONSE", "content": "Initial reply.\n\n✓", "input_tokens": 1200,
        "cache_read_tokens": 300, "output_tokens": 100, "tool_calls": [{ "name": "run_command", "args": { "CommandLine": "cargo check" } }] }).to_string();
    fs::write(&transcript, format!("{user_line}\n{reply_line}")).unwrap();

    let local_hook_body = json!({ "conversationId": "loc1", "transcriptPath": transcript.to_string_lossy(),
        "cwd": "/work/local", "lastUserInput": "继续本地", "modelName": "gemini-3.8-flash-high" }).to_string();
    save(&local_app, "running-1.json", &local_hook_body, 1_000);

    let remote_pbtxt = mirror_home.join(".gemini").join("antigravity-cli").join("annotations").join("rem1.pbtxt");
    fs::create_dir_all(remote_pbtxt.parent().unwrap()).unwrap();
    fs::write(&remote_pbtxt, "title:\"远程镜像标题\"").unwrap();
    let remote_hook_body = json!({ "conversationId": "rem1", "transcriptPath": transcript.to_string_lossy(),
        "cwd": "/srv/remote", "lastUserInput": "继续远程", "modelName": "gemini-3.8-flash-low" }).to_string();
    save(&mirror_app, "running-rem1.json", &remote_hook_body, 1_000);

    let first_local = sessions_at(&local_app, Some(&local_home), true, now, 60_000);
    let first_remote = sessions_at(&mirror_app, Some(&mirror_home), false, now, 60_000);
    assert_eq!((first_local[0].title.as_deref(), first_local[0].last_message.as_deref(), first_local[0].context_tokens, first_local[0].context_percent), (Some("本地缓存标题"), Some("Initial reply."), Some(1500), Some(0)));
    assert_eq!(first_local[0].current_tool.as_ref().map(|t| t.name.as_str()), Some("run_command"));
    assert_eq!((first_remote[0].title.as_deref(), first_remote[0].last_message.as_deref()), (Some("远程镜像标题"), None));

    for path in [&local_app.join(SAVED_DIR).join("running-1.json"), &pbtxt, &transcript, &mirror_app.join(SAVED_DIR).join("running-rem1.json"), &remote_pbtxt] {
        corrupt_keeping_stamp(path);
    }
    assert_eq!(sessions_at(&local_app, Some(&local_home), true, now, 60_000), first_local);
    assert_eq!(sessions_at(&mirror_app, Some(&mirror_home), false, now, 60_000), first_remote);

    save(&local_app, "stop-2.json", &local_hook_body, 800);
    let stopped = sessions_at(&local_app, Some(&local_home), true, now, 60_000);
    assert_eq!((stopped[0].phase, stopped[0].title.as_deref(), stopped[0].last_message.as_deref(), &stopped[0].current_tool), ("completed", Some("本地缓存标题"), Some("Initial reply."), &None));

    fs::write(&pbtxt, "title:\"更新后的本地标题\"").unwrap();
    let updated_reply = json!({ "type": "PLANNER_RESPONSE", "content": "Updated reply.\n\n↩", "input_tokens": 2000 }).to_string();
    fs::write(&transcript, format!("{user_line}\n{updated_reply}")).unwrap();
    save(&local_app, "stop-3.json", &local_hook_body, 500);
    let refreshed = sessions_at(&local_app, Some(&local_home), true, now, 60_000);
    assert_eq!((refreshed[0].title.as_deref(), refreshed[0].last_message.as_deref(), refreshed[0].reply_marker, refreshed[0].context_tokens),
        (Some("更新后的本地标题"), Some("Updated reply."), Some("yourTurn"), Some(2000)));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn computes_context_percent_from_transcript_model_and_statusline_snapshot() {
    let root = temp_dir("context-percent");
    let app_dir = root.join("app");
    let ag_dir = root.join(".gemini").join("antigravity");
    fs::create_dir_all(ag_dir.join("annotations")).unwrap();
    let now = system_time_to_unix_millis(SystemTime::now()).unwrap();

    let write_transcript = |id: &str, lines: &[Value]| -> PathBuf {
        let path = ag_dir.join("brain").join(id).join(".system_generated").join("logs").join("transcript_full.jsonl");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, lines.iter().map(Value::to_string).collect::<Vec<_>>().join("\n")).unwrap();
        path
    };

    let t_orch = write_transcript("orch", &[
        json!({ "type": "USER_INPUT", "content": "plan" }),
        json!({ "type": "PLANNER_RESPONSE", "model": "gemini-4-neon-high", "input_tokens": 5_000, "cache_read_tokens": 507_000, "output_tokens": 400 }),
    ]);
    save(&app_dir, "running-orch.json", &json!({
        "conversationId": "orch",
        "transcriptPath": t_orch.to_string_lossy(),
        "cwd": "/work/fuyu",
        "modelName": "Orchestrator (Neon)"
    }).to_string(), 1_000);

    let t_custom = write_transcript("custom", &[
        json!({ "type": "USER_INPUT", "content": "hi" }),
        json!({ "type": "PLANNER_RESPONSE", "model": "MODEL_PLACEHOLDER_M427", "input_tokens": 20_000, "cache_read_tokens": 80_000, "output_tokens": 200 }),
    ]);
    save(&app_dir, "running-custom.json", &json!({
        "conversationId": "custom",
        "transcriptPath": t_custom.to_string_lossy(),
        "cwd": "/work/fuyu",
        "modelName": "MODEL_PLACEHOLDER_M427"
    }).to_string(), 1_000);

    let t_cli = write_transcript("cli-snap", &[json!({ "type": "USER_INPUT", "content": "cli" })]);
    save(&app_dir, "running-cli.json", &json!({
        "conversationId": "cli-snap",
        "transcriptPath": t_cli.to_string_lossy(),
        "cwd": "/work/fuyu",
        "modelName": "custom-byok-model"
    }).to_string(), 1_000);
    fs::write(
        app_dir.join(antigravity_statusline::SNAPSHOT_FILE_NAME),
        json!({
            "conversation_id": "cli-snap",
            "context_window": {
                "context_window_size": 200_000,
                "current_usage": { "input_tokens": 30_000, "cache_read_input_tokens": 110_000, "output_tokens": 500 }
            }
        }).to_string(),
    ).unwrap();

    let mut listed = sessions_at(&app_dir, Some(&root), true, now, 60_000);
    listed.sort_by(|a, b| a.session_id.cmp(&b.session_id));
    let summary: Vec<_> = listed.iter().map(|s| (s.session_id.as_str(), s.context_tokens, s.context_percent)).collect();
    assert_eq!(summary, [
        ("cli-snap", Some(140_000), Some(70)),
        ("custom", Some(100_000), None),
        ("orch", Some(512_000), Some(49)),
    ]);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn session_cache_prunes_discarded_stale_and_overflow_entries() {
    let root = temp_dir("prune");
    let (local_app, remote_app, home) = (root.join("local-app"), root.join("remote-app"), root.join("home"));
    let ag = home.join(".gemini").join("antigravity");
    fs::create_dir_all(ag.join("annotations")).unwrap();
    let now = system_time_to_unix_millis(SystemTime::now()).unwrap();

    let transcript = ag.join("brain").join("p1").join("logs").join("transcript.jsonl");
    fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    fs::write(&transcript, json!({ "type": "USER_INPUT", "content": "hello" }).to_string()).unwrap();
    fs::write(ag.join("annotations").join("p1.pbtxt"), "title:\"Prune Test\"").unwrap();

    let body = json!({ "conversationId": "p1", "transcriptPath": transcript.to_string_lossy(), "cwd": "/work/prune" }).to_string();
    save(&local_app, "running-1.json", &body, 2_000);
    save(&remote_app, "stop-rem.json", &body.replace("p1", "r1"), 2_000);

    let mut cache = SessionCache::new();
    assert_eq!(scan_sessions(&mut cache, &local_app, Some(&home), true, now, 60_000).len(), 1);
    assert_eq!(scan_sessions(&mut cache, &remote_app, None, false, now, 60_000).len(), 1);
    assert_eq!((cache.hooks.as_ref().unwrap().len(), cache.annotations.as_ref().unwrap().len(), cache.transcripts.as_ref().unwrap().len()), (2, 1, 1));

    save(&local_app, "stop-2.json", &body, 1_000);
    let _ = scan_sessions(&mut cache, &local_app, Some(&home), true, now + 1_000, 60_000);
    let hooks = cache.hooks.as_ref().unwrap();
    assert!(!hooks.contains_key(&local_app.join(SAVED_DIR).join("running-1.json")));
    assert!(hooks.contains_key(&local_app.join(SAVED_DIR).join("stop-2.json")));
    assert!(hooks.contains_key(&remote_app.join(SAVED_DIR).join("stop-rem.json")));

    let _ = scan_sessions(&mut cache, &local_app, Some(&home), true, now + SESSION_CACHE_TTL_MS + 2_000, 60_000);
    assert!(!cache.hooks.as_ref().unwrap().contains_key(&remote_app.join(SAVED_DIR).join("stop-rem.json")));

    fs::remove_file(local_app.join(SAVED_DIR).join("stop-2.json")).unwrap();
    let _ = scan_sessions(&mut cache, &local_app, Some(&home), true, now + 2 * SESSION_CACHE_TTL_MS + 5_000, 60_000);
    assert!(cache.hooks.as_ref().unwrap().is_empty() && cache.annotations.as_ref().unwrap().is_empty() && cache.transcripts.as_ref().unwrap().is_empty());

    let hooks_map = cache.hooks.get_or_insert_with(HashMap::new);
    for index in 0..(MAX_CACHED_FILES + 5) {
        hooks_map.insert(root.join(format!("other-{index:03}.json")), CachedEntry { stamp: (1, None), value: None, last_seen_ms: index as i64 + 1 });
    }
    cache.prune(&local_app.join(SAVED_DIR), &HashSet::new(), (MAX_CACHED_FILES + 10) as i64);
    let hooks_map = cache.hooks.as_ref().unwrap();
    assert_eq!(hooks_map.len(), MAX_CACHED_FILES);
    assert!(!hooks_map.contains_key(&root.join("other-004.json")) && hooks_map.contains_key(&root.join("other-005.json")));

    let saved_dir = local_app.join(SAVED_DIR);
    let seen: HashSet<PathBuf> = (0..MAX_CACHED_FILES * 3).map(|index| saved_dir.join(format!("running-{index}.json"))).collect();
    let hooks_map = cache.hooks.get_or_insert_with(HashMap::new);
    for path in &seen {
        hooks_map.insert(path.clone(), CachedEntry { stamp: (1, None), value: None, last_seen_ms: now });
    }
    cache.prune(&saved_dir, &seen, now);
    let hooks_map = cache.hooks.as_ref().unwrap();
    assert!(seen.iter().all(|path| hooks_map.contains_key(path)), "files seen in this scan are not read again in the next one");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn filters_headless_cli_runs_captures_turn_start_and_expires_stale_background() {
    let root = temp_dir("headless-and-bg");
    let app_dir = root.join("app");
    let cli_dir = root.join(".gemini").join("antigravity-cli");
    let desktop_dir = root.join(".gemini").join("antigravity");
    fs::create_dir_all(cli_dir.join("annotations")).unwrap();
    fs::create_dir_all(desktop_dir.join("annotations")).unwrap();
    let now = system_time_to_unix_millis(SystemTime::now()).unwrap();

    let headless_transcript = cli_dir.join("brain").join("headless").join("logs").join("transcript.jsonl");
    fs::create_dir_all(headless_transcript.parent().unwrap()).unwrap();
    fs::write(&headless_transcript, json!({ "type": "USER_INPUT", "content": "你是博客编辑助手" }).to_string()).unwrap();
    save(
        &app_dir,
        "stop-headless.json",
        &json!({
            "conversationId": "headless",
            "transcriptPath": headless_transcript.to_string_lossy(),
            "lastUserInput": "你是博客编辑助手"
        })
        .to_string(),
        5_000,
    );

    let annotated_cli_transcript = cli_dir.join("brain").join("cli-chat").join("logs").join("transcript.jsonl");
    fs::create_dir_all(annotated_cli_transcript.parent().unwrap()).unwrap();
    fs::write(
        &annotated_cli_transcript,
        [
            json!({ "type": "USER_INPUT", "created_at": "2026-12-13T05:58:03Z", "content": "check logs" }).to_string(),
            json!({ "type": "PLANNER_RESPONSE", "content": "waiting on job\n\n⋯", "input_tokens": 500_000 }).to_string(),
        ]
        .join("\n"),
    )
    .unwrap();
    fs::write(cli_dir.join("annotations").join("cli-chat.pbtxt"), "title:\"交互式 CLI 会话\"").unwrap();
    save(
        &app_dir,
        "stop-cli-chat.json",
        &json!({
            "conversationId": "cli-chat",
            "transcriptPath": annotated_cli_transcript.to_string_lossy(),
            "modelName": "claude-opus-5-5",
            "lastUserInput": "check logs"
        })
        .to_string(),
        (AGENT_RUNNING_STALE_AFTER_MS as u64) + 60_000,
    );

    let desktop_transcript = desktop_dir.join("brain").join("desk").join("logs").join("transcript.jsonl");
    fs::create_dir_all(desktop_transcript.parent().unwrap()).unwrap();
    fs::write(&desktop_transcript, json!({ "type": "USER_INPUT", "created_at": "2026-12-13T05:59:00Z", "content": "hello" }).to_string()).unwrap();
    save(
        &app_dir,
        "running-desk.json",
        &json!({
            "conversationId": "desk",
            "transcriptPath": desktop_transcript.to_string_lossy(),
            "modelName": "gemini-4-neon-high",
            "lastUserInput": "hello"
        })
        .to_string(),
        1_000,
    );

    let mut listed = sessions_at(&app_dir, Some(&root), true, now, 60 * 60 * 1000);
    listed.sort_by(|a, b| a.session_id.cmp(&b.session_id));
    let ids: Vec<&str> = listed.iter().map(|s| s.session_id.as_str()).collect();
    assert_eq!(ids, ["cli-chat", "desk"]);
    assert_eq!(listed[0].model.as_deref(), Some("Opus 5.5"));
    assert_eq!(listed[0].context_percent, Some(50));
    assert_eq!(listed[0].reply_marker, None);
    assert_eq!(listed[0].turn_started_at, parse_timestamp_ms("2026-12-13T05:58:03Z"));
    assert_eq!(listed[1].model.as_deref(), Some("Gemini 4 Neon"));
    assert_eq!(listed[1].effort.as_deref(), Some("high"));
    assert_eq!(listed[1].turn_started_at, parse_timestamp_ms("2026-12-13T05:59:00Z"));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn reuses_unchanged_directory_scan_and_updates_on_active_transcript_or_new_hook() {
    let root = temp_dir("dir-reuse");
    let app_dir = root.join("app");
    let ag_dir = root.join(".gemini").join("antigravity");
    fs::create_dir_all(ag_dir.join("annotations")).unwrap();
    let now = system_time_to_unix_millis(SystemTime::now()).unwrap();
    let t0 = Instant::now();

    let transcript = ag_dir.join("brain").join("live-1").join("logs").join("transcript_full.jsonl");
    fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    let user_line = json!({ "type": "USER_INPUT", "content": "<USER_REQUEST>\nkeep head cached\n</USER_REQUEST>" }).to_string();
    let first_reply = json!({ "type": "PLANNER_RESPONSE", "content": "First reply." }).to_string();
    fs::write(&transcript, format!("{user_line}\n{first_reply}")).unwrap();
    let transcript_mtime = SystemTime::now() - Duration::from_secs(5);
    fs::File::options().write(true).open(&transcript).unwrap().set_modified(transcript_mtime).unwrap();

    let live_body = json!({
        "conversationId": "live-1",
        "artifactDirectoryPath": ag_dir.join("brain").join("live-1").to_string_lossy(),
        "transcriptPath": transcript.to_string_lossy(),
        "cwd": "/work/fuyu",
        "lastUserInput": "continue"
    })
    .to_string();
    save(&app_dir, "running-live.json", &live_body, 1_000);
    save(&app_dir, "stop-done.json", &INPUT.replace("c1", "done-1"), 2_000);

    let mut cache = SessionCache::new();
    let first = scan_sessions_at(&mut cache, &app_dir, Some(&root), true, now, 60 * 60 * 1000, t0);
    assert_eq!(first.len(), 2);
    assert_eq!(cache.dir_reads, 1);
    let heads_after_first = head_reads_for(&transcript);
    assert_eq!(heads_after_first, 1);

    let second = scan_sessions_at(&mut cache, &app_dir, Some(&root), true, now + 500, 60 * 60 * 1000, t0 + Duration::from_millis(500));
    assert_eq!(second.len(), 2);
    assert_eq!(cache.dir_reads, 1, "unchanged directory must not call read_dir again");
    assert_eq!(head_reads_for(&transcript), heads_after_first);

    let second_reply = json!({ "type": "PLANNER_RESPONSE", "content": "Appended second reply with more bytes.\n\n✓" }).to_string();
    fs::write(&transcript, format!("{user_line}\n{first_reply}\n{second_reply}")).unwrap();
    fs::File::options().write(true).open(&transcript).unwrap().set_modified(transcript_mtime).unwrap();

    let updated = scan_sessions_at(&mut cache, &app_dir, Some(&root), true, now + 1_000, 60 * 60 * 1000, t0 + Duration::from_secs(1));
    let live = updated.iter().find(|s| s.session_id == "live-1").unwrap();
    assert_eq!(live.title.as_deref(), Some("keep head cached"));
    assert_eq!(live.last_message.as_deref(), Some("Appended second reply with more bytes."));
    assert_eq!(head_reads_for(&transcript), heads_after_first, "appending to transcript must not re-read transcript head");

    save(&app_dir, "stop-added.json", &INPUT.replace("c1", "added-1"), 500);
    let with_new = scan_sessions_at(&mut cache, &app_dir, Some(&root), true, now + 1_500, 60 * 60 * 1000, t0 + Duration::from_millis(1_500));
    assert_eq!(with_new.len(), 3);
    assert!(with_new.iter().any(|s| s.session_id == "added-1"));

    let stale = scan_sessions_at(
        &mut cache,
        &app_dir,
        Some(&root),
        true,
        now + AGENT_RUNNING_STALE_AFTER_MS + 5_000,
        60 * 60 * 1000,
        t0 + Duration::from_secs(2),
    );
    let stale_live = stale.iter().find(|s| s.session_id == "live-1").unwrap();
    assert_eq!(stale_live.phase, "stale");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn widens_window_rescans_and_caps_cached_directories() {
    let root = temp_dir("dir-cap");
    let app_dir = root.join("app");
    let now = system_time_to_unix_millis(SystemTime::now()).unwrap();
    let t0 = Instant::now();
    save(&app_dir, "stop-recent.json", &INPUT.replace("c1", "recent"), 10_000);
    save(&app_dir, "stop-older.json", &INPUT.replace("c1", "older"), 3 * 60 * 60 * 1000);

    let mut cache = SessionCache::new();
    let narrow = scan_sessions_at(&mut cache, &app_dir, None, true, now, 60 * 60 * 1000, t0);
    assert_eq!(narrow.len(), 1);
    assert_eq!(narrow[0].session_id, "recent");

    let wide = scan_sessions_at(&mut cache, &app_dir, None, true, now + 500, 24 * 60 * 60 * 1000, t0 + Duration::from_millis(500));
    assert_eq!(wide.len(), 2);

    for index in 0..(MAX_CACHED_DIRS + 3) {
        let extra = root.join(format!("app-{index}"));
        save(&extra, "stop-1.json", &INPUT.replace("c1", &format!("s-{index}")), 1_000);
        let _ = scan_sessions_at(&mut cache, &extra, None, true, now + index as i64 * 100, 60_000, t0 + Duration::from_secs(1));
    }
    assert!(cache.dir_cache_len() <= MAX_CACHED_DIRS);
    fs::remove_dir_all(&root).unwrap();
}
