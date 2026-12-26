mod support;

use fuyu_contracts_agents::jump::{Goto, Line, Wire, Words};
use fuyu_system_net::net::{Chunk, Part};
use support::{World, goto, host, lock, wait, window};

fn session(pids: &[u32], env: &[(&str, &str)]) -> Goto {
    let mut goto = goto("claudeCode", "s", "E:/app", "修登录");
    goto.host = host(pids, env);
    goto
}

fn say(world: &World, goto: &Goto, text: &str) -> Option<Wire> {
    wait(world.jumper.say(Words { goto: goto.clone(), text: text.to_owned() }))
}

fn inputs(world: &World, program: &str) -> Vec<(String, Option<String>)> {
    world.runs_of(program).into_iter().map(|run| (run.args.join(" "), run.stdin)).collect()
}

fn answers(world: &World, status: u16, body: &str) {
    let head = Chunk::Head {
        status,
        url: String::new(),
        headers: Vec::new(),
        not_modified: false,
        validators: Default::default(),
    };
    world.net.answer(vec![head, Chunk::Text { text: body.to_owned() }, Chunk::End { bytes: body.len() as u64 }]);
}

fn wezterm(world: &World) -> Goto {
    world.shows([window(1, 50, "wezterm-gui", "wezterm")]);
    world.runs(&[(100, "claude"), (90, "pwsh"), (50, "wezterm-gui")]);
    let cli = "C:/apps/wezterm-gui/wezterm.exe";
    let panes = r#"[{"pane_id":3,"title":"别的"},{"pane_id":7,"title":"修登录"}]"#;
    let mut says = lock(&world.machine.says);
    says.push((format!("{cli} cli list"), 0, panes.to_owned()));
    says.push((format!("{cli} cli send-text"), 0, String::new()));
    session(&[100, 90], &[("WEZTERM_PANE", "7")])
}

#[test]
fn words_go_into_the_wezterm_pane_as_a_paste_and_then_enter() {
    let world = World::windows();
    let goto = wezterm(&world);
    let line = wait(world.jumper.way_in(&goto));
    assert_eq!(line, Line { wire: Some(Wire::Wezterm), alive: true, needs_extension: false });
    assert_eq!(say(&world, &goto, "两行\n-x\n"), Some(Wire::Wezterm));
    assert_eq!(wait(world.jumper.stop(&goto)), Some(Wire::Wezterm));
    let typed: Vec<_> = inputs(&world, "wezterm.exe").into_iter().filter(|(args, _)| args.contains("send-text")).collect();
    let paste = "cli send-text --pane-id 7".to_owned();
    let keys = "cli send-text --pane-id 7 --no-paste".to_owned();
    assert_eq!(
        typed,
        [(paste, Some("两行\n-x".to_owned())), (keys.clone(), Some("\r".to_owned())), (keys, Some("\u{1b}".to_owned()))]
    );
}

#[test]
fn a_session_that_ended_or_runs_elsewhere_has_no_way_in() {
    let world = World::windows();
    let mut goto = wezterm(&world);
    let gone = session(&[1000], &[("WEZTERM_PANE", "7")]);
    assert_eq!(wait(world.jumper.way_in(&gone)), Line::default());
    goto.remote = true;
    assert_eq!(wait(world.jumper.way_in(&goto)), Line::default());
    assert_eq!(say(&world, &goto, "好"), None);
    assert!(inputs(&world, "wezterm.exe").is_empty());
}

#[test]
fn the_editor_extension_types_in_the_terminal_it_knows_and_cannot_press_escape() {
    let world = World::windows();
    world.runs(&[(100, "claude"), (90, "pwsh"), (50, "code")]);
    world.fs.put("C:/home/.fuyu/editor-bridges/vscode-50.json", r#"{"pid":50,"port":4321,"bearer":"abc"}"#);
    world.fs.put("C:/home/.fuyu/editor-bridges/vscode-7.json", r#"{"pid":7,"port":9999,"bearer":"old"}"#);
    let goto = session(&[100, 90], &[("TERM_PROGRAM", "vscode")]);
    answers(&world, 200, r#"{"matched":true}"#);
    answers(&world, 200, r#"{"ok":true}"#);
    assert_eq!(say(&world, &goto, "好"), Some(Wire::Editor));
    let asked = world.net.asked();
    assert_eq!(
        asked.iter().map(|one| one.url.as_str()).collect::<Vec<_>>(),
        ["http://127.0.0.1:4321/probe", "http://127.0.0.1:4321/send-text"]
    );
    assert!(asked.iter().all(|one| one.headers.contains(&("Authorization".into(), "Bearer abc".into()))));
    let Some(Part::Text { text }) = asked[1].body.first() else { panic!("no body") };
    let body: serde_json::Value = serde_json::from_str(text).expect("json");
    assert_eq!((&body["text"], &body["addNewLine"]), (&"好".into(), &true.into()));
    assert!(body["pids"].as_array().is_some_and(|pids| pids.contains(&90.into())));

    answers(&world, 200, r#"{"matched":true}"#);
    assert_eq!(wait(world.jumper.stop(&goto)), None);
    answers(&world, 200, r#"{"matched":true}"#);
    answers(&world, 404, r#"{"ok":false}"#);
    assert_eq!(say(&world, &goto, "好"), None);
}

#[test]
fn an_editor_without_the_extension_is_told_apart_from_a_plain_console() {
    let world = World::windows();
    world.runs(&[(100, "claude"), (90, "pwsh"), (50, "code")]);
    let line = wait(world.jumper.way_in(&session(&[100, 90], &[])));
    assert_eq!(line, Line { wire: None, alive: true, needs_extension: true });
    let world = World::windows();
    world.runs(&[(100, "claude"), (90, "pwsh"), (50, "windowsterminal")]);
    let line = wait(world.jumper.way_in(&session(&[100, 90], &[])));
    assert_eq!(line, Line { wire: None, alive: true, needs_extension: false });
}

#[test]
fn on_a_mac_words_go_into_the_tmux_pane_the_agent_runs_in() {
    let world = World::new("macos");
    world.runs(&[(100, "claude"), (90, "zsh")]);
    world.set_tty(100, "/dev/ttys001");
    world.has_tmux("/dev/ttys001\tmain\t@1\t%4\t90\t1\n", "");
    let goto = session(&[100], &[("TMUX", "/private/tmp/tmux-501/default,1,0")]);
    assert_eq!(wait(world.jumper.way_in(&goto)).wire, Some(Wire::Tmux));
    assert_eq!(say(&world, &goto, "短的"), Some(Wire::Tmux));
    assert_eq!(say(&world, &goto, "- 一条\n两条"), Some(Wire::Tmux));
    assert_eq!(say(&world, &goto, "ls;"), Some(Wire::Tmux));
    assert_eq!(wait(world.jumper.stop(&goto)), Some(Wire::Tmux));
    let typed: Vec<_> = inputs(&world, "tmux")
        .into_iter()
        .filter_map(|(args, input)| {
            let socket = "-S /private/tmp/tmux-501/default ";
            let args = args.strip_prefix(socket)?.to_owned();
            (!args.starts_with("list-panes")).then_some((args, input))
        })
        .collect();
    assert_eq!(
        typed,
        [
            ("if-shell -F -t %4 #{pane_in_mode} send-keys -t %4 -X cancel".to_owned(), None),
            ("send-keys -t %4 -l -- 短的".to_owned(), None),
            ("send-keys -t %4 Enter".to_owned(), None),
            ("if-shell -F -t %4 #{pane_in_mode} send-keys -t %4 -X cancel".to_owned(), None),
            ("load-buffer -b fuyu-say -".to_owned(), Some("- 一条\n两条".to_owned())),
            ("paste-buffer -p -d -b fuyu-say -t %4".to_owned(), None),
            ("send-keys -t %4 Enter".to_owned(), None),
            ("if-shell -F -t %4 #{pane_in_mode} send-keys -t %4 -X cancel".to_owned(), None),
            ("load-buffer -b fuyu-say -".to_owned(), Some("ls;".to_owned())),
            ("paste-buffer -p -d -b fuyu-say -t %4".to_owned(), None),
            ("send-keys -t %4 Enter".to_owned(), None),
            ("if-shell -F -t %4 #{pane_in_mode} send-keys -t %4 -X cancel".to_owned(), None),
            ("send-keys -t %4 Escape".to_owned(), None),
        ]
    );
}
