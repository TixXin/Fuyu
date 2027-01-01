use terminals::editor::{extension_among, focus_link};
use terminals::host::{app_of_path, apps_of_env, display_name};
use terminals::matching::{
    Candidate, Hints, bare_segment, best_window, is_ambiguous_terminal, only_tab_titled, preferred_window,
    sure_window, window_of_processes,
};
use terminals::orca;
use terminals::panes::{is_tty_path, mac_script, wezterm_cli, wezterm_pane};
use terminals::tabs::conversation_url_matches;
use terminals::tmux::{clients_of, find_pane, socket_from_env};

fn candidates(list: &[(&str, &str, u32)]) -> Vec<Candidate> {
    list.iter()
        .enumerate()
        .map(|(at, (app, title, pid))| Candidate {
            id: at as u64 + 1,
            pid: *pid,
            title: (*title).to_string(),
            app: (*app).to_string(),
            path: String::new(),
        })
        .collect()
}

fn hints(folder: &str, title: &str, agent: &str) -> Hints {
    Hints::new(folder, title, agent)
}

#[test]
fn session_windows_are_matched_by_folder_and_title() {
    let windows = candidates(&[
        ("chrome", "fuyu settings regression - Google Chrome", 1),
        ("code", "README.md - code - Visual Studio Code", 2),
        ("code", "message_window.rs - fuyu - Visual Studio Code", 2),
        ("windowsterminal", "✳ 插件市场功能", 3),
        ("windowsterminal", r"PS E:\Projects\MioPicFlow>", 3),
        ("codex", "Codex", 4),
    ]);
    let find = |folder: &str, title: &str, agent: &str| best_window(&windows, &hints(folder, title, agent));
    assert_eq!(find("E:/x/fuyu", "插件市场功能", "claudeCode"), Some(3));
    assert_eq!(find("", "插件市场…", "claudeCode"), Some(3));
    assert_eq!(find("E:/x/fuyu", "别的标题", "claudeCode"), Some(2));
    assert_eq!(find("E:/x/code", "", "claudeCode"), Some(1));
    assert_eq!(find("E:/x/MioPicFlow", "", "claudeCode"), Some(4));
    assert_eq!(find("E:/x/elsewhere", "", "codex"), Some(5));
    assert_eq!(find("E:/x/elsewhere", "", "claudeCode"), None);
    assert_eq!(find("", "x", "claudeCode"), None);
}

#[test]
fn the_session_process_chain_picks_its_nearest_window() {
    let windows = candidates(&[
        ("orca", "orca", 10),
        ("code", "main.rs - other - Visual Studio Code", 20),
        ("code", "lib.rs - fuyu - Visual Studio Code", 20),
        ("explorer", "Program Manager", 1),
    ]);
    let folder = hints("E:/fuyu", "", "claudeCode");
    assert_eq!(window_of_processes(&windows, &[100, 90, 11, 10, 1], &folder), Some(0));
    assert_eq!(window_of_processes(&windows, &[100, 90, 20], &folder), Some(2));
    assert_eq!(window_of_processes(&windows, &[100, 1], &folder), None);
    assert_eq!(window_of_processes(&windows, &[], &folder), None);
}

#[test]
fn an_unmatched_windows_terminal_window_is_ambiguous_only_beside_its_siblings() {
    let windows = candidates(&[
        ("windowsterminal", "管理员: powershell", 50),
        ("windowsterminal", "✳ Claude Code", 50),
        ("windowsterminal", "✳ Fix the login flow", 50),
        ("code", "a - Visual Studio Code", 20),
        ("code", "b - Visual Studio Code", 20),
    ]);
    let titled = hints("", "Fix the login flow", "claudeCode");
    assert!(!is_ambiguous_terminal(&windows, 2, &titled));
    assert!(is_ambiguous_terminal(&windows, 0, &hints("E:/a21", "hi", "claudeCode")));
    assert!(is_ambiguous_terminal(&windows, 1, &titled));
    assert!(!is_ambiguous_terminal(&windows[..1], 0, &titled));
    let apart = candidates(&[("windowsterminal", "one", 1), ("windowsterminal", "two", 2)]);
    assert!(!is_ambiguous_terminal(&apart, 0, &titled));
    assert!(!is_ambiguous_terminal(&windows, 3, &titled));
}

#[test]
fn folder_names_and_added_editors_match_their_window_titles() {
    let windows = candidates(&[
        ("cursor", "README.md — blog", 42),
        ("cursor", "focus.rs — Fuyu", 42),
        ("zed", "Fuyu — main.rs", 70),
        ("rustrover", "shop – lib.rs", 80),
        ("trae cn", "Fuyu", 90),
        ("zcode", "ZCode", 95),
        ("zcode", "Fuyu - ZCode", 96),
    ]);
    let fuyu = hints("/Users/me/Fuyu", "", "claudeCode");
    let blog = hints("/Users/me/blog", "", "claudeCode");
    assert_eq!(window_of_processes(&windows, &[100, 42], &fuyu), Some(1));
    assert_eq!(window_of_processes(&windows, &[100, 42], &blog), Some(0));
    assert_eq!(best_window(&windows[2..], &fuyu), Some(0));
    assert_eq!(best_window(&windows[4..], &fuyu), Some(0));
    assert_eq!(best_window(&windows[5..], &fuyu), Some(1));
    let zcode = ["zcode".to_string()];
    let none = hints("", "", "claudeCode");
    assert_eq!(preferred_window(&windows[..6], &none, &zcode), Some(5));
    assert_eq!(preferred_window(&windows, &fuyu, &zcode), Some(6));
}

#[test]
fn editor_titles_match_through_their_markers_remote_labels_and_parent_folders() {
    assert_eq!(bare_segment(" ● main.rs "), "main.rs");
    assert_eq!(bare_segment("fuyu (workspace)"), "fuyu");
    assert_eq!(bare_segment("visual studio code [管理员]"), "visual studio code");
    assert_eq!(bare_segment("app (workspace) [ssh: dev-box]"), "app");
    assert_eq!(bare_segment("notes [draft]"), "notes [draft]");

    let windows = candidates(&[
        ("code", "● lib.rs - other - Visual Studio Code", 1),
        ("code", "● main.rs - fuyu (Workspace) - Visual Studio Code [Administrator]", 1),
    ]);
    assert_eq!(best_window(&windows, &hints("E:/fuyu", "", "claudeCode")), Some(1));

    let parent = candidates(&[("code", "README.md - fuyu-lanes - Visual Studio Code", 1)]);
    assert_eq!(best_window(&parent, &hints(r"E:\Projects\fuyu-lanes\3\", "", "claudeCode")), Some(0));
    assert_eq!(best_window(&parent, &hints("E:/3", "", "claudeCode")), None);

    let remote = candidates(&[("code", "mep.pdf - louis [SSH: dev-box] - Visual Studio Code", 1)]);
    assert_eq!(best_window(&remote, &hints("/home/louis/mywork/au_n2p2", "", "claudeCode")), Some(0));
}

#[test]
fn a_tab_is_taken_only_when_one_alone_shows_the_title() {
    let tabs = ["PowerShell", "✳ 设置界面完善思路", "⠐ 插件市场功能改版与签名", "Ubuntu", "Ubuntu"];
    assert_eq!(only_tab_titled(tabs, "插件市场功能改版与签名"), Some(2));
    assert_eq!(only_tab_titled(tabs, "插件市场功能…"), Some(2));
    assert_eq!(only_tab_titled(tabs, "插件市场功能"), None);
    assert_eq!(only_tab_titled(tabs, "Ubuntu"), None);
    assert_eq!(only_tab_titled(tabs, "u"), None);
}

#[test]
fn the_environment_names_the_program_when_the_processes_are_gone() {
    let of = |pairs: &[(&str, &str)]| {
        apps_of_env(&pairs.iter().map(|(name, value)| ((*name).to_string(), (*value).to_string())).collect())
    };
    let wezterm = ("WEZTERM_EXECUTABLE", r"C:\Program Files\WezTerm\wezterm-gui.exe");
    assert_eq!(of(&[("TERM_PROGRAM", "WezTerm"), wezterm]), ["wezterm-gui"]);
    let askpass = ("VSCODE_GIT_ASKPASS_NODE", "/Applications/Cursor.app/Contents/Frameworks/node");
    assert_eq!(of(&[("TERM_PROGRAM", "vscode"), wezterm, askpass]), ["cursor"]);
    assert_eq!(of(&[("TERM_PROGRAM", "vscode")]), ["code", "visual studio code"]);
    assert_eq!(of(&[("TERM_PROGRAM", "ghostty")]), ["ghostty"]);
    assert_eq!(of(&[("TERM_PROGRAM", "Apple_Terminal")]), ["terminal"]);
    assert_eq!(of(&[("TERM_PROGRAM", "iTerm.app")]), ["iterm", "iterm2"]);
    assert_eq!(of(&[("TERM_PROGRAM", "mintty")]), ["mintty"]);
    assert_eq!(of(&[("WT_SESSION", "1")]), ["windowsterminal"]);
    assert_eq!(of(&[("WT_SESSION", "1"), ("ORCA_TERMINAL_HANDLE", "term_1")]), ["orca"]);
    assert_eq!(of(&[("TERM_PROGRAM", "")]), Vec::<String>::new());
    assert_eq!(app_of_path(r"C:\Apps\WorkBuddy\versions\5.12.1\WorkBuddy-app.exe"), "workbuddy-app");
    assert_eq!(display_name("workbuddy-app"), "WorkBuddy");
    assert_eq!(display_name("trae cn"), "TRAE CN");
    assert_eq!(display_name("something"), "something");
}

#[test]
fn an_editor_terminal_is_asked_for_through_the_extension_link() {
    assert_eq!(
        focus_link("vscode", "tixxin.focusd-island", &[120, 88], "✳ 修复 a&b"),
        "vscode://tixxin.focusd-island/focus?pids=120,88&title=%E2%9C%B3%20%E4%BF%AE%E5%A4%8D%20a%26b"
    );
    assert_eq!(focus_link("cursor", "tixxin.fuyu", &[], ""), "cursor://tixxin.fuyu/focus?pids=");
    let none = serde_json::Value::Null;
    assert_eq!(extension_among(&["tixxin.focusd-island-tools-1.0.0"], &none), None);
    assert_eq!(extension_among(&["TixXin.Fuyu-0.2.0"], &none), Some("tixxin.fuyu"));
    assert_eq!(extension_among(&["tixxin.focusd-island-0.1.0"], &none), Some("tixxin.focusd-island"));
    let obsolete = serde_json::json!({ "tixxin.fuyu-0.1.0": true });
    assert_eq!(extension_among(&["tixxin.fuyu-0.1.0"], &obsolete), None);
}

#[test]
fn a_very_long_title_is_cut_before_it_goes_into_the_link() {
    let link = |title: &str| focus_link("vscode", "tixxin.fuyu", &[1], title);
    let cut = link(&"修".repeat(500));
    assert!(cut.len() < 1200 && cut.ends_with("%E2%80%A6"), "{}", cut.len());
    assert!(!link(&"修".repeat(120)).ends_with("%E2%80%A6"));
}

#[test]
fn panes_are_told_by_their_id_terminal_or_title() {
    let list = r#"[{"pane_id":0,"title":"◑ Fuyu 上游仓库","tty_name":"/dev/ttys002"},
        {"pane_id":4,"title":"✳ T7 shield sync","tty_name":"/dev/ttys007"},
        {"pane_id":5,"title":"scg6928@ln2: ~"}]"#;
    assert_eq!(wezterm_pane(list, Some("4"), Some("/dev/ttys002"), ""), Some(4));
    assert_eq!(wezterm_pane(list, Some("9"), Some("/dev/ttys002"), ""), Some(0));
    assert_eq!(wezterm_pane(list, Some("4; x"), None, "T7 shield sync"), Some(4));
    assert_eq!(wezterm_pane(list, None, None, "nothing like it"), None);
    assert_eq!(wezterm_cli(Some(r"C:\w\wezterm-gui.exe"), "windows").as_deref(), Some("C:/w/wezterm.exe"));
    assert_eq!(wezterm_cli(Some("/A/WezTerm.app/x/wezterm-gui"), "macos").as_deref(), Some("/A/WezTerm.app/x/wezterm"));
    assert_eq!(wezterm_cli(None, "windows"), None);
    let inside = "/Applications/WezTerm.app/Contents/MacOS/wezterm";
    assert_eq!(wezterm_cli(Some("/Applications/WezTerm.app"), "macos").as_deref(), Some(inside));
}

#[test]
fn tmux_and_terminal_names_are_checked_before_they_are_used() {
    assert_eq!(socket_from_env("/private/tmp/tmux-501/default,2048,0"), Some("/private/tmp/tmux-501/default"));
    assert_eq!(socket_from_env("relative/socket,2048,0"), None);
    assert_eq!(socket_from_env(""), None);
    let panes = "/dev/ttys010\tmain\t@0\t%0\t410\t1\n/dev/ttys012\twork\t@3\t%7\t520\t0\n/dev/ttys015\tbad\t3\t%9\t600\t1\n";
    assert_eq!(find_pane(panes, Some("/dev/ttys012"), &[]).map(|pane| pane.pane), Some("%7".to_string()));
    assert_eq!(find_pane(panes, None, &[999, 410, 1]).map(|pane| pane.window), Some("@0".to_string()));
    assert_eq!(find_pane(panes, Some("/dev/ttys015"), &[600]), None);
    let clients = "main\t1200\t/dev/ttys001\t9\t$0\nwork\t1450\t/dev/ttys004\t5\t$1\nwork\t1500\t/dev/ttys005\t7\t$1\n";
    let of = |session: &str| -> Vec<_> {
        clients_of(clients, &[session.to_string()]).into_iter().map(|one| (one.pid, one.tty)).collect()
    };
    assert_eq!(of("work"), [(1500, Some("/dev/ttys005".to_string())), (1450, Some("/dev/ttys004".to_string()))]);
    assert_eq!(of("detached"), []);

    assert!(is_tty_path("/dev/ttys003"));
    for bad in ["/dev/ttys003\" & do shell script \"x", "/dev/tty", "ttys003", "/dev/ttys012; rm -rf /"] {
        assert!(!is_tty_path(bad), "{bad}");
        assert_eq!(mac_script("terminal", bad), None);
    }
    let ghostty = mac_script("ghostty", "/dev/ttys003").unwrap_or_default();
    assert!(ghostty.contains("tty of s is \"/dev/ttys003\"") && ghostty.contains("focus s"));
    assert_eq!(mac_script("alacritty", "/dev/ttys003"), None);
}

#[test]
fn orca_takes_only_well_formed_ids_and_one_clear_match() {
    assert!(orca::is_terminal_handle("term_0a1b-2c"));
    for bad in ["term_", "term_x y", "other_1", "term_1;rm"] {
        assert!(!orca::is_terminal_handle(bad), "{bad}");
    }
    assert!(orca::is_chat_id("a-b_1") && !orca::is_chat_id("a b") && !orca::is_chat_id(""));
    assert_eq!(orca::bot_of_folder(r"C:\Users\me\.orca\bots\helper\").as_deref(), Some("helper"));
    assert_eq!(orca::bot_of_folder("/home/me/bots/helper"), None);
    assert_eq!(orca::cli_path(r"C:\O\Orca.exe", "windows"), "C:/O/resources/bin/orca.exe");
    for (path, bundle) in [
        ("/Applications/Orca.app", "/Applications/Orca.app"),
        ("/Users/a b/Apps/Orca.app", "/Users/a b/Apps/Orca.app"),
        ("/Applications/Orca.app/Contents/Frameworks/Orca Helper.app/Contents/MacOS/Orca Helper", "/Applications/Orca.app"),
        ("/Applications/Orca.app/Contents/MacOS/Orca", "/Applications/Orca.app"),
    ] {
        assert_eq!(orca::cli_path(path, "macos"), format!("{bundle}/Contents/Resources/bin/orca"), "{path}");
    }
    assert_eq!(orca::cli_path("/usr/local/bin/orca", "macos"), "");
    let list = r#"{"result":{"terminals":[
        {"handle":"term_1","agentIdentity":"claude","title":"✳ Fix login","worktreePath":"E:\\a"},
        {"handle":"term_2","agentIdentity":"codex","title":"Fix login","worktreePath":"E:/a/"},
        {"handle":"term_3","agentIdentity":"claude","title":"gone","worktreePath":"E:\\a","orphaned":true}]}}"#;
    assert_eq!(orca::terminal_titled(list, "claude", "Fix login").as_deref(), Some("term_1"));
    assert_eq!(orca::only_terminal_in(list, "codex", r"E:\a").as_deref(), Some("term_2"));
    assert_eq!(orca::terminal_titled(list, "claude", "gone"), None);
    assert!(orca::replies_match("The login flow is fixed now.", "The login flow is fixed now, see below"));
    assert!(!orca::replies_match("done", "done"));
    assert!(orca::is_worktree_item("worktree-list-option-%7Crepo%3A%3AE%3A%5Ca", "repo::E:/a"));
    assert!(!orca::is_worktree_item("worktree-list-option-%7Cother%3A%3AE%3A%5Ca", "repo::E:/a"));
    assert!(orca::is_project_item("worktree-list-option-project%2Fme%2Ffuyu", "", "Fuyu"));
    assert!(!orca::is_project_item("worktree-list-option-project1", "浮屿项目", "Fuyu"));
    assert!(orca::can_activate("repo::E:/a") && !orca::can_activate("folder:x") && !orca::can_activate("a\nb"));
}

#[test]
fn only_the_very_conversation_of_the_desktop_app_matches() {
    assert!(conversation_url_matches("https://127.0.0.1:5000/c/abc?x=1#y", "abc"));
    assert!(conversation_url_matches("/c/abc/sub", "abc"));
    for url in ["/c/abcd", "/x/c/abc", "https://host/c/ab", ""] {
        assert!(!conversation_url_matches(url, "abc"), "{url}");
    }
    assert!(!conversation_url_matches("/c/a/b", "a/b"));
}

#[test]
fn a_window_is_only_named_when_no_other_could_be_meant() {
    let windows = candidates(&[
        ("ghostty", "", 5),
        ("orca", "orca", 10),
        ("orca", "", 10),
        ("code", "main.rs - other - Visual Studio Code", 20),
        ("code", "lib.rs - fuyu - Visual Studio Code", 20),
        ("explorer", "Program Manager", 1),
    ]);
    let folder = hints("E:/fuyu", "", "claudeCode");
    assert_eq!(sure_window(&windows, &[100, 5], &folder), Some(0));
    assert_eq!(sure_window(&windows, &[100, 10], &folder), Some(1));
    assert_eq!(sure_window(&windows, &[100, 20], &folder), Some(4));
    assert_eq!(sure_window(&windows, &[100, 20], &hints("E:/elsewhere", "", "claudeCode")), None);
    assert_eq!(sure_window(&windows, &[100, 1], &folder), None);
}
