use std::{
    fs,
    path::{Path, PathBuf},
};

use super::*;

#[test]
fn the_cli_sits_inside_the_outer_app_bundle_on_a_mac() {
    assert_eq!(
        mac_cli_path(Path::new("/Applications/Orca.app/Contents/MacOS/Orca")),
        PathBuf::from("/Applications/Orca.app/Contents/Resources/bin/orca")
    );
    assert_eq!(
        mac_cli_path(Path::new("/Applications/Orca.app/Contents/Frameworks/Orca Helper.app/Contents/MacOS/Orca Helper")),
        PathBuf::from("/Applications/Orca.app/Contents/Resources/bin/orca")
    );
    assert_eq!(mac_cli_path(Path::new("/usr/local/bin/orca")), PathBuf::new());
    assert_eq!(
        windows_cli_path(Path::new("C:/Apps/orca/Orca.exe")),
        PathBuf::from("C:/Apps/orca/resources/bin/orca.exe")
    );
}

#[test]
fn bot_chats_are_named_after_the_bot_folder() {
    assert_eq!(bot_of_folder("/Users/a/.orca/bots/tixxinblog").as_deref(), Some("tixxinblog"));
    assert_eq!(bot_of_folder("/Users/a/.orca/bots/tixxinblog/").as_deref(), Some("tixxinblog"));
    assert_eq!(bot_of_folder(r"C:\Users\a\.orca\bots\ranger").as_deref(), Some("ranger"));
    assert_eq!(bot_of_folder("/Users/a/.orca/bots/tixxinblog/memory"), None);
    assert_eq!(bot_of_folder("/Users/a/projects/bots/tixxinblog"), None);
    assert_eq!(bot_of_folder("/Users/a/.orca/bots/x & calc"), None);
}

#[test]
fn hook_inputs_name_their_session_under_each_agents_field() {
    assert_eq!(record_session_id(r#"{"conversationId":"3030c112","cwd":"/a"}"#).as_deref(), Some("3030c112"));
    assert_eq!(record_session_id(r#"{"sessionId":"s9"}"#).as_deref(), Some("s9"));
    assert_eq!(record_session_id(r#"{"session_id":"","conversationId":"c1"}"#).as_deref(), Some("c1"));
    assert_eq!(record_session_id(r#"{"cwd":"/a"}"#), None);
    assert!(is_chat_id("c541942d-929b-4520-9955-81d35d592483"));
    assert!(!is_chat_id(""));
    assert!(!is_chat_id("a b"));
    assert!(!is_chat_id("../x"));
}

#[test]
fn a_session_finds_the_orca_chat_its_hook_ran_in() {
    let app_dir = std::env::temp_dir().join(format!("fuyu-orca-chats-{}", std::process::id()));
    let chats = app_dir.join(CHATS_DIR_NAME);
    fs::create_dir_all(&chats).unwrap();
    fs::write(chats.join("c541942d-929b.json"), r#"{"conversationId":"3030c112","hookEventName":"Stop"}"#).unwrap();
    fs::write(chats.join("a93c5ccb.json"), r#"{"session_id":"s1"}"#).unwrap();
    fs::write(chats.join("bad name.json"), r#"{"session_id":"s2"}"#).unwrap();
    assert_eq!(chat_for(&app_dir, "3030c112").as_deref(), Some("c541942d-929b"));
    assert_eq!(chat_for(&app_dir, "s1").as_deref(), Some("a93c5ccb"));
    assert_eq!(chat_for(&app_dir, "s2"), None);
    assert_eq!(chat_for(&app_dir, "missing"), None);
    assert_eq!(terminal_handle_for(&app_dir, "s1"), None);
    let map = chat_records_map(&app_dir);
    assert_eq!(map.get("3030c112").map(String::as_str), Some("c541942d-929b"));
    assert_eq!(map.get("s1").map(String::as_str), Some("a93c5ccb"));
    assert!(!map.contains_key("s2"));
    let _ = fs::remove_dir_all(&app_dir);
}

#[test]
fn agent_show_parses_open_local_chat_and_ignores_closed_or_remote() {
    let open = r#"{
        "ok": true,
        "result": {
            "orcaSessionId": "e11360bf-cf4d-4308-8f7c-f0d004bb2d92",
            "kind": "chat",
            "places": [
                {
                    "orcaSessionId": "e11360bf-cf4d-4308-8f7c-f0d004bb2d92",
                    "kind": "chat",
                    "agent": "claude",
                    "worktreeId": "ed34cf05::/Users/a/projects/Fuxi",
                    "repo": "Fuxi",
                    "hostId": "local",
                    "title": "反馈自动触发agy审查并提PR发beta"
                }
            ]
        }
    }"#;
    assert_eq!(
        parse_chat_place(open),
        Some(ChatPlace {
            session_id: "e11360bf-cf4d-4308-8f7c-f0d004bb2d92".to_string(),
            worktree_id: "ed34cf05::/Users/a/projects/Fuxi".to_string(),
            title: "反馈自动触发agy审查并提PR发beta".to_string(),
            repo: Some("Fuxi".to_string()),
        })
    );

    let closed = r#"{"ok":true,"result":{"orcaSessionId":"e11360bf","kind":"chat","places":[]}}"#;
    assert_eq!(parse_chat_place(closed), None);

    let remote_only = r#"{
        "ok": true,
        "result": {
            "orcaSessionId": "e11360bf",
            "kind": "chat",
            "places": [
                {
                    "orcaSessionId": "e11360bf",
                    "kind": "chat",
                    "worktreeId": "r1::/srv/app",
                    "hostId": "ssh:box",
                    "title": "remote"
                }
            ]
        }
    }"#;
    assert_eq!(parse_chat_place(remote_only), None);
}

#[test]
fn agent_list_finds_a_unique_local_chat_by_folder_or_title() {
    let list = r#"{
        "ok": true,
        "result": {
            "agents": [
                {
                    "orcaSessionId": "e11360bf-cf4d-4308-8f7c-f0d004bb2d92",
                    "kind": "chat",
                    "agent": "claude",
                    "worktreeId": "ed34cf05::/Users/a/projects/Fuxi",
                    "repo": "Fuxi",
                    "hostId": "local",
                    "title": "反馈自动触发agy审查并提PR发beta"
                },
                {
                    "orcaSessionId": "b6147fa1-a352-4f25-9eed-8e309afc87e9",
                    "kind": "chat",
                    "agent": "antigravity",
                    "worktreeId": "ed34cf05::/Users/a/projects/Fuxi",
                    "repo": "Fuxi",
                    "hostId": "local",
                    "title": "这里回复错误信息是什么原因"
                },
                {
                    "orcaSessionId": "4b04cd84-15fd-4ea6-90d3-d73a49741837",
                    "kind": "chat",
                    "agent": "antigravity",
                    "worktreeId": "84d4bfc6::/Users/a/projects/Fuyu",
                    "repo": "Fuyu",
                    "hostId": "local",
                    "title": "看下 #1423",
                    "lastAssistantMessage": "规则已更新并提交（`e0f615383`，`docs(workflow): auto-open a PR once a standalone session finishes its work`）： - 更新了 [AGENTS.md](file:///Users/a/Fuyu/AGENTS.md)"
                },
                {
                    "orcaSessionId": "cddc30a2-305d-4729-8daf-b462047177bc",
                    "kind": "chat",
                    "agent": "antigravity",
                    "worktreeId": "84d4bfc6::/Users/a/projects/Fuyu",
                    "repo": "Fuyu",
                    "hostId": "local",
                    "title": "问题 无法跳转到 orca 到指定会话",
                    "lastAssistantMessage": "问题已定位并修复合入 main。"
                },
                {
                    "orcaSessionId": "9a010203-1111-2222-3333-444455556666",
                    "kind": "chat",
                    "agent": "claude-agent-teams",
                    "worktreeId": "84d4bfc6::/Users/a/projects/Fuyu",
                    "repo": "Fuyu",
                    "hostId": "local",
                    "title": "并行重构插件宿主"
                },
                {
                    "orcaSessionId": "16f74d9d-8bb0-46ed-b771-3328b57e0fb9",
                    "kind": "chat",
                    "agent": "antigravity",
                    "worktreeId": "folder:61af1dcd",
                    "hostId": "local",
                    "title": "tixxinblog"
                }
            ]
        }
    }"#;

    assert_eq!(
        find_chat_in_list(list, &["antigravity"], Some("/Users/a/projects/Fuxi"), Some("其他标题"), None)
            .map(|place| place.session_id),
        Some("b6147fa1-a352-4f25-9eed-8e309afc87e9".to_string())
    );
    assert_eq!(
        find_chat_in_list(list, &["antigravity"], Some("/Users/a/projects/Fuyu"), Some("看下 #1423"), None)
            .map(|place| place.session_id),
        Some("4b04cd84-15fd-4ea6-90d3-d73a49741837".to_string())
    );
    assert_eq!(
        find_chat_in_list(list, &["antigravity"], Some("/Users/a/projects/Fuyu"), Some("Review Issue 1423"), None),
        None
    );
    assert_eq!(
        find_chat_in_list(
            list,
            &["antigravity"],
            Some("/Users/a/projects/Fuyu"),
            Some("Review Issue 1423"),
            Some("规则已更新并提交（e0f615383，docs(workflow): auto-open a PR once a standalone session finishes its work）：更新了 AGENTS.md"),
        )
        .map(|place| place.session_id),
        Some("4b04cd84-15fd-4ea6-90d3-d73a49741837".to_string())
    );
    assert_eq!(
        find_chat_in_list(list, agent_names_for_provider("claudeCode"), Some("/Users/a/projects/Fuyu"), Some("并行重构插件宿主"), None)
            .map(|place| place.session_id),
        Some("9a010203-1111-2222-3333-444455556666".to_string())
    );
    assert_eq!(
        find_chat_in_list(list, &["antigravity"], None, Some("tixxinblog"), None)
            .map(|place| place.session_id),
        Some("16f74d9d-8bb0-46ed-b771-3328b57e0fb9".to_string())
    );
    assert_eq!(
        find_chat_in_list(list, &["codex"], Some("/Users/a/projects/Fuxi"), None, None),
        None
    );
}

#[test]
fn worktree_and_project_dom_ids_match_encoded_orca_sidebar_options() {
    let fuxi_dom = "worktree-list-option-project%3Agithub%3Atixxin%2Ffuxi%3Alocal%7Ced34cf05-bfa8-43da-9ecd-e9611a1d2b0d%3A%3A%2FUsers%2Fa%2Fprojects%2FFuxi";
    assert!(worktree_dom_id_matches(fuxi_dom, "ed34cf05-bfa8-43da-9ecd-e9611a1d2b0d::/Users/a/projects/Fuxi"));
    assert!(worktree_dom_id_matches(fuxi_dom, "ed34cf05-bfa8-43da-9ecd-e9611a1d2b0d::\\Users\\a\\projects\\fuxi\\"));
    assert!(!worktree_dom_id_matches(fuxi_dom, "other::/Users/a/projects/Fuxi"));
    assert!(!worktree_dom_id_matches("worktree-list-option-project%3Agithub%3Atixxin%2Ffuxi", "ed34cf05::/Users/a/projects/Fuxi"));

    let folder_dom = "worktree-list-option-folder%3Alocal%7Cfolder%3A61af1dcd";
    assert!(worktree_dom_id_matches(folder_dom, "folder:61af1dcd"));
    assert!(!is_activatable_worktree_id("folder:61af1dcd"));
    assert!(is_activatable_worktree_id("ed34cf05::/Users/a/projects/Fuxi"));

    let project_dom = "worktree-list-option-project%3Agithub%3Atixxin%2Ftixxinblog";
    assert!(project_dom_id_matches(project_dom, "TixXinBlog TixXinBlog 的项目操作", "TixXinBlog"));
    assert!(!project_dom_id_matches(fuxi_dom, "Fuxi", "Fuxi"));
    assert!(!project_dom_id_matches(project_dom, "TixXinBlog", "Fuxi"));
}

#[test]
fn tab_titles_prefer_exact_match_and_accept_truncated_fallback() {
    let texts = vec!["反馈自动触发agy审查并提PR发beta".to_string()];
    assert!(tab_title_matches_exact(&texts, "反馈自动触发agy审查并提PR发beta"));
    assert!(!tab_title_matches_exact(&texts, "反馈自动触发agy审查…"));
    assert!(tab_title_matches_fuzzy(&texts, "反馈自动触发agy审查…"));
    assert!(!tab_title_matches_fuzzy(&texts, "完全不相关的标题"));
}

#[test]
fn chat_place_cache_and_provider_mappings_cover_all_orca_agents() {
    let place = ChatPlace {
        session_id: "cache-test-id".to_string(),
        worktree_id: "r1::/Users/a/Fuyu".to_string(),
        title: "标签标题".to_string(),
        repo: Some("Fuyu".to_string()),
    };
    remember_chat_place("cache-test-id", &place);
    assert_eq!(cached_chat_place("cache-test-id"), Some(place));
    forget_chat_place("cache-test-id");
    assert_eq!(cached_chat_place("cache-test-id"), None);

    assert!(agent_names_for_provider("claudeCode").contains(&"claude-agent-teams"));
    assert!(agent_names_for_provider("dsh").contains(&"dsh"));
    assert!(agent_names_for_provider("grok").contains(&"grok"));
    assert!(is_sidebar_toggle_label("Toggle Sidebar"));
    assert!(is_sidebar_toggle_label("切换侧边栏"));
    assert!(!is_sidebar_toggle_label("新标签页"));
    assert!(!reply_snippet_matches("太短", "太短"));
}

#[test]
fn a_terminal_is_found_by_the_pane_orca_names() {
    let list = r#"{"ok":true,"result":{"terminals":[
        {"handle":"term_aaaa-1","tabId":"tab-1","leafId":"leaf-1","orphaned":false},
        {"handle":"term_aaaa-2","tabId":"tab-1","leafId":"leaf-2","orphaned":false},
        {"handle":"term_aaaa-3","tabId":"tab-2","leafId":"leaf-3","orphaned":true},
        {"handle":"--focus","tabId":"tab-4","leafId":"leaf-4","orphaned":false}]}}"#;
    assert_eq!(terminal_in_pane(list, "tab-1:leaf-2").as_deref(), Some("term_aaaa-2"));
    assert_eq!(terminal_in_pane(list, "tab-1:leaf-9"), None);
    assert_eq!(terminal_in_pane(list, "tab-2:leaf-3"), None);
    assert_eq!(terminal_in_pane(list, "tab-4:leaf-4"), None);
    assert_eq!(terminal_in_pane(list, "tab-1"), None);
}

#[test]
fn orca_agent_names_map_to_the_agents_fuyu_knows() {
    for (agent, provider) in [
        ("claude", "claudeCode"),
        ("claude-agent-teams", "claudeCode"),
        ("opencode2", "opencode"),
        ("kimi", "kimiCode"),
        ("hermes", "hermes"),
        ("gemini", "gemini"),
        ("mimo-code", "mimo"),
        ("qoder-cn", "qoder"),
    ] {
        assert_eq!(provider_for_agent(agent), Some(provider));
    }
    assert_eq!(provider_for_agent("a b"), None);
    assert_eq!(provider_for_agent(""), None);
}

#[test]
fn another_program_called_orca_is_passed_over() {
    let root = std::env::temp_dir().join(format!("fuyu-orca-exe-{}", std::process::id()));
    let exe = |folder: &str| root.join(folder).join("Contents").join("MacOS").join("orca.exe");
    let (other, real) = (exe("Other.app"), exe("Orca.app"));
    let cli = cli_path(&real);
    std::fs::create_dir_all(cli.parent().unwrap()).unwrap();
    std::fs::write(&cli, "").unwrap();
    let text = |path: &Path| path.to_string_lossy().into_owned();
    assert_eq!(first_with_cli([text(&other), text(&real)]), Some(text(&real)));
    assert_eq!(first_with_cli([text(&other)]), None);
    if cfg!(windows) {
        assert_eq!(first_with_cli([text(&cli)]), None, "the command line itself is not the app");
    }
    std::fs::remove_dir_all(root).unwrap();
}

struct FakeCli {
    root: PathBuf,
    cli: PathBuf,
}

impl FakeCli {
    fn new(name: &str, answer: &str, slow: bool) -> Self {
        let root = std::env::temp_dir().join(format!("fuyu-orca-cli-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("answer.json"), answer).unwrap();
        let cli = root.join(if cfg!(windows) { "orca.cmd" } else { "orca" });
        let script = if cfg!(windows) {
            let wait = if slow { "ping -n 3 127.0.0.1 >nul\r\n" } else { "" };
            format!("@echo off\r\necho %*>\"%~dp0args.txt\"\r\n{wait}type \"%~dp0answer.json\"\r\n")
        } else {
            let wait = if slow { "sleep 2\n" } else { "" };
            format!("#!/bin/sh\necho \"$*\" > \"$(dirname \"$0\")/args.txt\"\n{wait}cat \"$(dirname \"$0\")/answer.json\"\n")
        };
        std::fs::write(&cli, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        Self { root, cli }
    }

    fn args(&self) -> String {
        std::fs::read_to_string(self.root.join("args.txt")).unwrap().trim().to_string()
    }
}

impl Drop for FakeCli {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

const PLENTY: Duration = Duration::from_secs(60);

fn open_chat(name: &str, answer: &str) -> Result<(), String> {
    open_bot_chat_with(&FakeCli::new(name, answer, false).cli, "helper", "chat-1", PLENTY)
}

fn switch(name: &str, answer: &str) -> Result<(), String> {
    switch_terminal_with(&FakeCli::new(name, answer, false).cli, "term_0a1b", PLENTY)
}

fn failed(code: &str) -> Result<(), String> {
    Err(code.to_string())
}

#[test]
fn a_bot_chat_and_a_terminal_count_as_open_only_when_orca_says_so() {
    let chat = FakeCli::new("chat-ok", r#"{"id":"1","ok":true,"result":{"bot":"helper","focused":true}}"#, false);
    assert_eq!(open_bot_chat_with(&chat.cli, "helper", "chat-1", PLENTY), Ok(()));
    assert_eq!(chat.args(), "bot chats open chat-1 --bot helper --focus --json");
    let terminal = FakeCli::new("term-ok", r#"{"id":"1","ok":true,"result":{"focus":{"navigated":true}}}"#, false);
    assert_eq!(switch_terminal_with(&terminal.cli, "term_0a1b", PLENTY), Ok(()));
    assert_eq!(terminal.args(), "terminal switch --terminal term_0a1b --json");
    assert_eq!(switch("term-old", r#"{"ok":true,"result":{}}"#), Ok(()), "an Orca that does not say whether it moved");
}

#[test]
fn orcas_refusal_comes_back_with_its_error_code() {
    let refused = r#"{"id":"local","ok":false,"error":{"code":"runtime_unavailable","message":"Orca is not running"}}"#;
    assert_eq!(open_chat("chat-refused", refused), failed("runtime_unavailable"));
    assert_eq!(switch("term-refused", refused), failed("runtime_unavailable"));
    assert_eq!(open_chat("chat-odd-code", r#"{"ok":false,"error":{"code":"a, b\nc"}}"#), failed("abc"));
    assert_eq!(open_chat("chat-no-code", r#"{"ok":false}"#), failed("refused"));
    assert_eq!(open_chat("chat-text", "Opened the chat."), failed("no-answer"));
    assert_eq!(open_chat("chat-silent", ""), failed("no-answer"));
}

#[test]
fn a_chat_orca_opened_without_showing_it_is_not_a_jump() {
    assert_eq!(open_chat("chat-behind", r#"{"ok":true,"result":{"focused":false}}"#), failed("not-focused"));
    assert_eq!(switch("term-behind", r#"{"ok":true,"result":{"focus":{"navigated":false}}}"#), failed("not-focused"));
}

#[test]
fn a_slow_or_missing_orca_command_is_given_up_on() {
    let slow = FakeCli::new("chat-slow", r#"{"ok":true}"#, true);
    let started = Instant::now();
    assert_eq!(open_bot_chat_with(&slow.cli, "helper", "chat-1", Duration::from_millis(300)), failed("timeout"));
    assert!(started.elapsed() < Duration::from_millis(1_500), "it does not wait for the command to end");
    assert_eq!(open_bot_chat_with(Path::new("no-such-orca"), "helper", "chat-1", PLENTY), failed("no-cli"));
    assert_eq!(open_bot_chat_with(&slow.cli, "helper", "../chat", PLENTY), failed("bad-id"));
    assert_eq!(switch_terminal_with(&slow.cli, "tab 1", PLENTY), failed("bad-id"));
    std::thread::sleep(Duration::from_millis(2_500));
}
