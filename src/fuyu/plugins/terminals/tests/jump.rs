mod support;

use fuyu_contracts_agents::jump::{Reach, Why};
use support::{World, goto, host, lock, wait, window};
use terminals::memory::{Book, Seen, prune};
use terminals::missing::Role;

const WT: &str = "windowsterminal";

fn with_host(mut goto: fuyu_contracts_agents::jump::Goto, pids: &[u32], env: &[(&str, &str)]) -> fuyu_contracts_agents::jump::Goto {
    goto.host = host(pids, env);
    goto
}

#[test]
fn a_new_session_id_after_clear_still_reaches_the_same_window() {
    let world = World::windows();
    world.shows([window(1, 40, "code", "main.rs - app - Visual Studio Code"), window(2, 50, "cmd", "cmd")]);
    world.runs(&[(100, "claude"), (90, "cmd"), (50, "cmd")]);
    for session in ["before-clear", "after-clear"] {
        let landed = world.jump(with_host(goto("claudeCode", session, "E:/app", "Fix it"), &[100, 90], &[]));
        assert_eq!((landed.reach, landed.app.as_str()), (Reach::Session, "cmd"));
    }
    assert_eq!(world.done(), ["focus 2", "focus 2"]);
    assert!(world.file("seen.json").contains("claudeCode:after-clear"));
}

#[test]
fn several_windows_terminals_are_told_apart_and_none_is_guessed() {
    let world = World::windows();
    world.shows([window(1, 50, WT, "PowerShell"), window(2, 50, WT, "✳ Other task")]);
    world.runs(&[(100, "claude"), (90, "pwsh"), (50, WT)]);
    let asked = with_host(goto("claudeCode", "s", "E:/app", "Fix the login flow"), &[100, 90], &[]);

    let unsure = world.jump(asked.clone());
    assert_eq!((unsure.reach, unsure.why), (Reach::Nowhere, None));
    assert!(world.done().is_empty(), "no other window is raised when unsure");

    world.reach_is_there();
    *lock(&world.hands.console) = Some(2);
    lock(&world.hands.console_tabs).insert(2);
    let landed = world.jump(asked);
    assert_eq!((landed.reach, landed.app.as_str()), (Reach::Session, "Windows Terminal"));
    assert_eq!(world.done(), ["focus 2"]);
    assert!(world.asked().contains(&"console_tab 2".to_string()));
}

#[test]
fn a_windows_terminal_tab_is_also_found_by_its_title_in_a_sibling_window() {
    let world = World::windows();
    world.shows([window(1, 50, WT, "✳ Fix the login flow"), window(2, 50, WT, "PowerShell")]);
    world.reach_is_there();
    lock(&world.hands.shown).insert(1, vec![support::element(7, Role::Tab, "✳ Fix the login flow")]);
    let landed = world.jump(goto("claudeCode", "s", "E:/app", "Fix the login flow"));
    assert_eq!(landed.reach, Reach::Session);
    assert!(world.asked().contains(&"press 7".to_string()));
}

#[test]
fn without_the_tab_capability_windows_terminal_is_only_raised() {
    let world = World::windows();
    world.shows([window(1, 50, WT, "✳ Fix the login flow")]);
    let landed = world.jump(goto("claudeCode", "s", "E:/app", "Fix the login flow"));
    assert_eq!((landed.reach, landed.app.as_str()), (Reach::Window, "Windows Terminal"));
}

#[test]
fn the_claude_desktop_window_is_raised_before_the_session_link_is_sent() {
    let world = World::windows();
    world.shows([window(1, 9, "chrome", "news"), window(2, 70, "claude", "Claude")]);
    let mut asked = goto("claudeCode", "s", "E:/app", "Fix it");
    asked.link = "claude://claude.ai/epitaxy/local_abc".to_string();
    let landed = world.jump(asked.clone());
    assert_eq!((landed.reach, landed.app.as_str()), (Reach::Session, "Claude"));
    assert_eq!(world.done(), ["focus 2", "open claude://claude.ai/epitaxy/local_abc"]);

    let closed = World::windows();
    let landed = closed.jump(asked);
    assert_eq!((landed.reach, landed.app.as_str()), (Reach::Session, "Claude"));
    assert_eq!(closed.done(), ["open claude://claude.ai/epitaxy/local_abc"]);
}

#[test]
fn an_address_of_another_kind_is_never_opened() {
    let world = World::windows();
    let mut asked = goto("claudeCode", "s", "E:/app", "Fix it");
    asked.link = "file:///C:/x.exe".to_string();
    assert_eq!(world.jump(asked).reach, Reach::Nowhere);
    assert!(world.done().is_empty());
}

#[test]
fn an_exited_parent_leaves_the_environment_to_find_the_terminal() {
    let world = World::windows();
    world.shows([
        window(1, 40, "code", "main.rs - other - Visual Studio Code"),
        window(2, 60, "wezterm-gui", "something else"),
    ]);
    let env = [("TERM_PROGRAM", "WezTerm"), ("WEZTERM_EXECUTABLE", "C:/w/wezterm-gui.exe")];
    let landed = world.jump(with_host(goto("claudeCode", "s", "E:/app", "Fix it"), &[100], &env));
    assert_eq!(landed.app, "WezTerm");
    assert_eq!(world.done(), ["focus 2"]);
}

#[test]
fn the_program_a_session_ran_in_is_remembered_after_it_is_gone() {
    let world = World::windows();
    world.shows([window(1, 40, "chrome", "news"), window(2, 50, "alacritty", "shell")]);
    world.runs(&[(100, "claude"), (50, "alacritty")]);
    let asked = with_host(goto("claudeCode", "s", "E:/app", "Fix it"), &[100], &[]);
    assert_eq!(world.jump(asked.clone()).app, "Alacritty");
    lock(&world.machine.alive).clear();
    assert_eq!(world.jump(asked).app, "Alacritty");
}

#[test]
fn a_closed_session_says_so() {
    let world = World::windows();
    world.shows([window(1, 40, "chrome", "news")]);
    let landed = world.jump(with_host(goto("claudeCode", "s", "E:/app", "Fix it"), &[100], &[]));
    assert_eq!((landed.reach, landed.why), (Reach::Nowhere, Some(Why::Ended)));
    assert!(world.file("focus.log").contains("process=ended"));
}

#[test]
fn a_reused_process_number_is_not_taken_for_the_session() {
    let world = World::windows();
    world.shows([window(1, 40, "cmd", "cmd")]);
    world.runs(&[(40, "cmd")]);
    let mut asked = goto("claudeCode", "s", "E:/app", "Fix it");
    asked.host = host(&[40], &[]);
    asked.host.processes[0].started = Some(5);
    let landed = world.jump(asked);
    assert_eq!((landed.reach, landed.why), (Reach::Nowhere, Some(Why::Ended)));
}

#[test]
fn a_background_wezterm_tab_is_activated() {
    let world = World::windows();
    world.shows([window(1, 60, "wezterm-gui", "some other tab")]);
    world.runs(&[(100, "claude"), (90, "pwsh"), (60, "wezterm-gui")]);
    world.says("C:/apps/wezterm-gui/wezterm.exe cli list", r#"[{"pane_id":3,"title":"✳ Fix it"}]"#);
    world.says("C:/apps/wezterm-gui/wezterm.exe cli activate-pane --pane-id 3", "");
    let landed = world.jump(with_host(goto("claudeCode", "s", "E:/app", "Fix it"), &[100, 90], &[("WEZTERM_PANE", "3")]));
    assert_eq!(landed.reach, Reach::Session);
    assert!(world.ran().iter().any(|line| line.ends_with("activate-pane --pane-id 3")));
}

#[test]
fn on_a_mac_a_wezterm_command_that_is_only_on_the_path_is_used() {
    let world = World::new("macos");
    let mut shown = window(1, 60, "wezterm-gui", "some other tab");
    shown.app.as_mut().expect("an app").path = "/Applications/WezTerm.app".to_string();
    world.shows([shown]);
    world.runs(&[(100, "claude"), (90, "zsh"), (60, "wezterm-gui")]);
    lock(&world.machine.found).insert("wezterm".to_string(), "/opt/homebrew/bin/wezterm".to_string());
    world.says("/opt/homebrew/bin/wezterm cli list", r#"[{"pane_id":3,"title":"✳ Fix it"}]"#);
    world.says("/opt/homebrew/bin/wezterm cli activate-pane --pane-id 3", "");
    let landed = world.jump(with_host(goto("claudeCode", "s", "E:/app", "Fix it"), &[100, 90], &[("WEZTERM_PANE", "3")]));
    assert_eq!(landed.reach, Reach::Session);
    assert!(world.ran().iter().any(|line| line == "/opt/homebrew/bin/wezterm cli activate-pane --pane-id 3"), "{:?}", world.ran());
}

#[test]
fn wezterm_is_only_asked_through_a_program_that_is_running_or_installed() {
    let world = World::windows();
    let env = [("WEZTERM_PANE", "3"), ("WEZTERM_EXECUTABLE", "C:/repo/wezterm-gui.exe")];
    world.says("C:/repo/wezterm.exe", "[]");
    let landed = world.jump(with_host(goto("claudeCode", "s", "E:/app", "Fix it"), &[], &env));
    assert_eq!(landed.reach, Reach::Nowhere);
    assert!(world.ran().is_empty(), "{:?}", world.ran());
}

#[test]
fn a_remote_session_is_found_by_title_and_folder_alone() {
    let world = World::windows();
    world.shows([
        window(1, 40, "code", "main.rs - local - Visual Studio Code"),
        window(2, 40, "code", "a.py - remote-app [SSH: box] - Visual Studio Code"),
    ]);
    world.runs(&[(100, "claude"), (40, "code")]);
    let mut asked = with_host(goto("claudeCode", "s", "/srv/remote-app", "Train"), &[100], &[("WT_SESSION", "1")]);
    asked.remote = true;
    asked.link = "claude://claude.ai/epitaxy/local_abc".to_string();
    let landed = world.jump(asked.clone());
    assert_eq!(landed.app, "VS Code");
    assert_eq!(world.done()[0], "focus 2");
    assert!(world.done().iter().all(|done| !done.starts_with("open claude")));
    assert_eq!(world.file("seen.json"), "");
    assert!(wait(world.jumper.in_front(vec![asked])).is_empty());
}

#[test]
fn an_orca_tab_is_switched_by_its_handle() {
    let world = World::windows();
    world.shows([window(1, 80, "orca", "Orca")]);
    world.says("C:/apps/orca/resources/bin/orca.exe terminal switch --terminal term_ab", "");
    let landed = world.jump(with_host(goto("claudeCode", "s", "E:/app", "Fix it"), &[], &[("ORCA_TERMINAL_HANDLE", "term_ab")]));
    assert_eq!((landed.reach, landed.app.as_str()), (Reach::Session, "Orca"));
}

#[test]
fn an_orca_chat_is_opened_on_its_very_tab() {
    let world = World::windows();
    world.shows([window(1, 80, "orca", "Orca")]);
    let shown = r#"{"ok":true,"result":{"orcaSessionId":"c1","places":[{"kind":"chat","worktreeId":"r::E:/app","title":"Fix it","hostId":"local"}]}}"#;
    world.says("C:/apps/orca/resources/bin/orca.exe agent show orca_session_id:c1", shown);
    world.says("C:/apps/orca/resources/bin/orca.exe worktree activate --worktree id:r::E:/app", r#"{"ok":true}"#);
    let asked = with_host(goto("claudeCode", "s", "E:/app", "Fix it"), &[], &[("ORCA_AGENT_SESSION_ID", "c1")]);

    assert_eq!(world.jump(asked.clone()).reach, Reach::Window);
    assert!(world.ran().iter().any(|line| line.contains("worktree activate")));

    world.reach_is_there();
    let mut tab = support::element(9, Role::Tab, "Fix it");
    tab.texts = vec!["Fix it".to_string()];
    lock(&world.hands.shown).insert(1, vec![tab]);
    assert_eq!(world.jump(asked).reach, Reach::Session);
    assert!(world.asked().contains(&"press 9".to_string()));
}

#[test]
fn an_orca_session_without_a_hook_is_found_in_its_terminal_list() {
    let world = World::windows();
    world.shows([window(1, 40, "code", "x - app - Visual Studio Code"), window(2, 80, "orca", "Orca")]);
    let list = r#"{"result":{"terminals":[{"handle":"term_1","agentIdentity":"claude","title":"Fix it"}]}}"#;
    world.says("C:/apps/orca/resources/bin/orca.exe terminal list", list);
    world.says("C:/apps/orca/resources/bin/orca.exe terminal switch --terminal term_1", "");
    let landed = world.jump(goto("claudeCode", "s", "E:/app", "Fix it"));
    assert_eq!((landed.reach, landed.app.as_str()), (Reach::Session, "Orca"));
}

#[test]
fn a_workbuddy_in_the_tray_is_brought_out_or_named_as_missing() {
    let world = World::windows();
    let asked = goto("workbuddy", "s", "E:/app", "Fix it");
    assert_eq!(world.jump(asked.clone()).why, Some(Why::NotRunning));
    world.runs(&[(30, "WorkBuddy-app")]);
    assert_eq!(world.jump(asked.clone()).why, Some(Why::Hidden));

    world.reach_is_there();
    *lock(&world.hands.wakes) = vec![window(5, 30, "workbuddy-app", "app - WorkBuddy")];
    let landed = world.jump(asked.clone());
    assert_eq!((landed.reach, landed.app.as_str()), (Reach::Window, "WorkBuddy"));

    let linked = World::windows();
    let mut asked = asked;
    asked.link = "workbuddy://chat/abc".to_string();
    linked.shows([window(5, 30, "workbuddy", "WorkBuddy")]);
    assert_eq!(linked.jump(asked).reach, Reach::Session);
    assert_eq!(linked.done(), ["open workbuddy://chat/abc", "focus 5"]);
}

#[test]
fn an_editor_terminal_is_shown_through_the_extension_or_it_is_asked_for() {
    let world = World::windows();
    world.shows([window(1, 40, "code", "main.rs - app - Visual Studio Code")]);
    world.runs(&[(100, "claude"), (90, "pwsh"), (40, "code")]);
    let asked = with_host(goto("claudeCode", "s", "E:/app", "Fix"), &[100, 90], &[]);
    let landed = world.jump(asked.clone());
    assert_eq!((landed.reach, landed.extension.as_str()), (Reach::Window, "VS Code"));

    world.fs.put("C:/home/.vscode/extensions/tixxin.fuyu-0.3.0/package.json", "{}");
    let landed = world.jump(asked);
    assert_eq!((landed.reach, landed.extension.as_str()), (Reach::Session, ""));
    assert_eq!(world.done().last().map(String::as_str), Some("open vscode://tixxin.fuyu/focus?pids=100,90,40&title=Fix"));
}

#[test]
fn a_refused_window_still_counts_and_no_editor_link_is_sent() {
    let world = World::windows();
    world.shows([window(1, 40, "code", "main.rs - app - Visual Studio Code")]);
    world.fs.put("C:/home/.vscode/extensions/tixxin.fuyu-0.3.0/package.json", "{}");
    *lock(&world.desk.refuses) = true;
    let landed = world.jump(goto("claudeCode", "s", "E:/app", "Fix it"));
    assert_eq!((landed.reach, landed.why), (Reach::Window, Some(Why::Refused)));
    assert_eq!(world.done(), ["focus 1"]);
}

#[test]
fn cursor_opens_its_conversation_only_when_it_runs_in_no_terminal() {
    let world = World::windows();
    let mut asked = goto("cursor", "c1", "E:/app", "Fix it");
    asked.link = "cursor://anysphere.cursor-deeplink/agent?id=c1".to_string();
    assert_eq!(world.jump(asked.clone()).reach, Reach::Session);
    assert_eq!(world.done(), ["open cursor://anysphere.cursor-deeplink/agent?id=c1"]);

    let terminal = World::windows();
    terminal.shows([window(1, 50, "cmd", "cmd")]);
    terminal.runs(&[(100, "cursor-agent"), (50, "cmd")]);
    assert_eq!(terminal.jump(with_host(asked, &[100], &[])).app, "cmd");
    assert_eq!(terminal.done(), ["focus 1"]);
}

#[test]
fn an_antigravity_conversation_is_picked_in_its_desktop_app() {
    let world = World::windows();
    world.shows([window(1, 40, "antigravity", "Antigravity")]);
    world.reach_is_there();
    let mut link = support::element(4, Role::Link, "Fix it");
    link.url = "https://127.0.0.1/c/abc".to_string();
    lock(&world.hands.shown).insert(1, vec![link]);
    assert_eq!(world.jump(goto("antigravity", "abc", "E:/app", "Fix it")).reach, Reach::Session);
    assert!(world.asked().contains(&"press 4".to_string()));
}

#[test]
fn a_mac_terminal_tab_and_tmux_pane_are_selected() {
    let world = World::new("macos");
    world.shows([window(1, 40, "terminal", "zsh")]);
    world.runs(&[(100, "claude"), (90, "zsh"), (85, "login"), (40, "Terminal")]);
    world.set_tty(100, "/dev/ttys003");
    world.says("/usr/bin/osascript -e tell application \"Terminal\"", "ok\n");
    let landed = world.jump(with_host(goto("claudeCode", "s", "/Users/me/app", "Fix it"), &[100, 90], &[]));
    assert_eq!((landed.reach, landed.app.as_str()), (Reach::Session, "Terminal"));
    assert!(world.ran().iter().any(|line| line.contains("/dev/ttys003")));

    let tmux = World::new("macos");
    tmux.shows([window(1, 40, "ghostty", "work")]);
    tmux.runs(&[(100, "claude"), (90, "zsh"), (80, "tmux")]);
    tmux.runs(&[(700, "tmux"), (690, "zsh"), (680, "login"), (40, "ghostty")]);
    tmux.has_tmux("/dev/ttys009\twork\t@1\t%2\t90\t1\n", "work\t700\t/dev/ttys001\t50\t$0\n");
    tmux.says("/usr/bin/osascript", "ok\n");
    let landed = tmux.jump(with_host(goto("claudeCode", "s", "/Users/me/app", "Fix it"), &[100, 90], &[("TMUX", "/tmp/t,1,0")]));
    assert_eq!((landed.reach, landed.app.as_str()), (Reach::Session, "Ghostty"));
    assert!(tmux.ran().iter().any(|line| line.contains("tty of s is \"/dev/ttys001\"")));
    assert!(tmux.ran().contains(&"/opt/homebrew/bin/tmux -S /tmp/t select-window -t @1 ; select-pane -t %2".to_string()));
}

#[test]
fn a_mac_terminal_out_of_sight_is_reached_and_one_in_sight_goes_first() {
    let asked = with_host(goto("claudeCode", "s", "/Users/me/app", "Fix it"), &[100, 90], &[]);
    let seen = |windows: Vec<fuyu_system_desktop::windows::Window>| {
        let world = World::new("macos");
        world.shows(windows);
        world.runs(&[(100, "claude"), (90, "zsh"), (40, "Terminal")]);
        let landed = world.jump(asked.clone());
        assert_eq!((landed.reach, landed.app.as_str()), (Reach::Window, "Terminal"));
        world.done()
    };
    let news = window(1, 9, "chrome", "news");
    let mut away = window(2, 40, "terminal", "");
    away.minimized = true;
    assert_eq!(seen(vec![news.clone(), away.clone()]), ["focus 2"]);
    let near = window(3, 40, "terminal", "");
    assert_eq!(seen(vec![news.clone(), near.clone(), away.clone()]), ["focus 3"]);
    away.title = "Fix it".to_string();
    assert_eq!(seen(vec![news, near, away]), ["focus 2"]);
}

#[test]
fn a_session_counts_as_seen_when_its_window_is_in_front() {
    let world = World::windows();
    world.shows([window(1, 50, "cmd", "cmd"), window(2, 40, "code", "x")]);
    world.runs(&[(100, "claude"), (50, "cmd")]);
    world.runs(&[(200, "codex"), (40, "code")]);
    let sessions = vec![
        with_host(goto("claudeCode", "here", "E:/a", ""), &[100], &[]),
        with_host(goto("codex", "behind", "E:/b", ""), &[200], &[]),
    ];
    assert_eq!(wait(world.jumper.in_front(sessions.clone())), ["here"]);
    lock(&world.desk.open).insert(0, window(3, 1, "explorer", "files"));
    assert!(wait(world.jumper.in_front(sessions)).is_empty());
}

#[test]
fn a_desktop_app_is_found_by_its_program_name() {
    let world = World::windows();
    world.shows([window(1, 9, "chrome", "news"), window(2, 30, "doubao", "豆包")]);
    let asked = goto("doubao", "s", "", "Fix it");
    assert_eq!(world.jump(asked.clone()).app, "Doubao");
    assert_eq!(wait(world.jumper.in_front(vec![asked])), ["s"]);

    let both = World::windows();
    both.shows([window(1, 40, "antigravity", "Antigravity"), window(2, 50, "antigravity ide", "app - Antigravity IDE")]);
    assert_eq!(both.jump(goto("antigravity", "s", "E:/app", "")).app, "Antigravity IDE");
    let mut desktop = goto("antigravity", "s", "E:/app", "");
    desktop.apps = vec!["antigravity".to_string()];
    assert_eq!(both.jump(desktop).app, "Antigravity");
}

#[test]
fn the_log_keeps_no_titles_and_stays_small() {
    let world = World::windows();
    world.shows([window(1, 50, "cmd", "secret window title")]);
    world.fs.put("data//focus.log", "旧的一行记录\n".repeat(4_000));
    world.jump(goto("claudeCode", "abcdefghij", "E:/private-folder", "secret title"));
    let log = world.file("focus.log");
    assert!(log.len() < 40_000, "{}", log.len());
    assert!(log.contains("claudeCode abcdefgh |"));
    assert!(!log.contains("secret") && !log.contains("private"));
}

#[test]
fn the_desktop_in_front_does_not_count_as_seeing_a_session() {
    let world = World::windows();
    world.shows([window(3, 10, "explorer", "files")]);
    world.runs(&[(100, "claude"), (50, "cmd"), (10, "explorer")]);
    let session = with_host(goto("claudeCode", "here", "E:/a", ""), &[100], &[]);
    assert!(wait(world.jumper.in_front(vec![session])).is_empty());
}

#[test]
fn a_window_found_only_by_its_folder_is_not_remembered() {
    let world = World::windows();
    world.shows([window(1, 40, "code", "main.rs - app - Visual Studio Code")]);
    world.runs(&[(100, "claude")]);
    let landed = world.jump(with_host(goto("claudeCode", "s", "E:/app", "Fix it"), &[100], &[]));
    assert_eq!(landed.app, "VS Code");
    assert_eq!(world.file("seen.json"), "");
}

#[test]
fn old_places_are_forgotten_and_no_more_than_256_are_kept() {
    let now: u64 = 1_000 * 60 * 60 * 1000;
    let seen = |seen_at| Seen { app: "cmd".to_string(), seen_at };
    let mut book: Book = (0..300).map(|n| (format!("s{n}"), seen(now - n))).collect();
    prune(&mut book, now);
    assert_eq!(book.len(), 256);
    assert!(book.contains_key("s0") && !book.contains_key("s299"));
    book.insert("old".to_string(), seen(now - 49 * 60 * 60 * 1000));
    book.remove("s1");
    prune(&mut book, now);
    assert!(!book.contains_key("old") && book.len() == 255);
}

#[test]
fn a_mac_tab_that_could_not_be_picked_is_reported_as_only_the_window() {
    let world = World::new("macos");
    world.shows([window(1, 40, "ghostty", "work")]);
    world.runs(&[(100, "claude"), (90, "zsh"), (80, "tmux")]);
    world.runs(&[(700, "tmux"), (690, "zsh"), (680, "login"), (40, "ghostty")]);
    world.has_tmux("/dev/ttys009\twork\t@1\t%2\t90\t1\n", "work\t700\t/dev/ttys001\t50\t$0\n");
    world.says("/usr/bin/osascript", "no\n");
    let landed = world.jump(with_host(goto("claudeCode", "s", "/Users/me/app", "Fix it"), &[100, 90], &[("TMUX", "/tmp/t,1,0")]));
    assert_eq!((landed.reach, landed.app.as_str()), (Reach::Window, "Ghostty"));
}
