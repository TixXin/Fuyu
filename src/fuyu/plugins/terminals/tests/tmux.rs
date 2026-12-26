mod support;

use fuyu_contracts_agents::jump::{Goto, Reach};
use support::{World, goto, host, lock, wait, window};
use terminals::tmux::{Listing, Recent, Told};

const PANES: &str = "/dev/ttys009\twork\t@1\t%2\t90\t1\n";
const TERMINAL: u32 = 30;
const GHOSTTY: u32 = 40;

fn in_tmux(session: &str) -> Goto {
    let mut goto = goto("claudeCode", session, "/Users/me/app", "Fix it");
    goto.host = host(&[100, 90, 80, TERMINAL], &[("TMUX", "/tmp/t,80,0")]);
    goto
}

fn world(clients: &str) -> World {
    let world = World::new("macos");
    world.shows([window(1, TERMINAL, "terminal", "zsh"), window(2, GHOSTTY, "ghostty", "work")]);
    world.runs(&[(100, "claude"), (90, "zsh"), (80, "tmux")]);
    world.runs(&[(600, "tmux"), (590, "zsh"), (580, "login"), (TERMINAL, "Terminal")]);
    world.runs(&[(700, "tmux"), (690, "zsh"), (680, "login"), (GHOSTTY, "ghostty")]);
    world.set_tty(100, "/dev/ttys009");
    world.has_tmux(PANES, clients);
    world.says("/usr/bin/osascript", "ok\n");
    world
}

fn tmux_runs(world: &World) -> Vec<String> {
    world.ran().into_iter().filter(|line| line.contains("tmux ")).collect()
}

fn fresh(world: World) -> World {
    World { jumper: terminals::serve::Jumper { recent: Recent::default(), ..world.jumper.clone() }, ..world }
}

fn front(world: &World, window: u64) {
    let mut open = lock(&world.desk.open);
    let at = open.iter().position(|one| one.id == window).unwrap();
    let found = open.remove(at);
    open.insert(0, found);
}

#[test]
fn a_jump_lands_in_the_terminal_that_is_attached_now_and_not_where_tmux_was_started() {
    let world = world("work\t700\t/dev/ttys001\t50\t$0\n");
    let landed = world.jump(in_tmux("s"));
    assert_eq!((landed.reach, landed.app.as_str()), (Reach::Session, "Ghostty"));
    assert_eq!(world.done(), ["focus 2"]);
    assert!(world.ran().iter().any(|line| line.contains("tty of s is \"/dev/ttys001\"")));
    assert!(tmux_runs(&world).iter().any(|line| line.ends_with("select-window -t @1 ; select-pane -t %2")));
}

#[test]
fn of_several_attached_terminals_the_one_used_last_is_taken() {
    for (clients, app) in [
        ("work\t600\t/dev/ttys002\t50\t$0\nwork\t700\t/dev/ttys001\t60\t$0\nother\t1\t/dev/ttys003\t90\t$0\n", "Ghostty"),
        ("work\t700\t/dev/ttys001\t50\t$0\nwork\t600\t/dev/ttys002\t60\t$0\n", "Terminal"),
    ] {
        assert_eq!(world(clients).jump(in_tmux("s")).app, app);
    }
}

#[test]
fn without_an_attached_terminal_the_recorded_one_is_taken() {
    let detached = world("");
    assert_eq!(detached.jump(in_tmux("s")).app, "Terminal");
    let gone = world("work\t999\t/dev/ttys001\t50\t$0\n");
    assert_eq!(gone.jump(in_tmux("s")).app, "Terminal");
}

#[test]
fn a_session_in_tmux_is_seen_only_through_a_terminal_that_is_attached() {
    let world = world("work\t700\t/dev/ttys001\t50\t$0\n");
    assert!(wait(world.jumper.in_front(vec![in_tmux("s")])).is_empty(), "the first terminal shows something else");
    front(&world, 2);
    assert_eq!(wait(world.jumper.in_front(vec![in_tmux("s")])), ["s"]);
}

#[test]
fn a_session_in_tmux_that_is_attached_twice_is_seen_in_both() {
    let world = world("work\t700\t/dev/ttys001\t60\t$0\nwork\t600\t/dev/ttys002\t50\t$0\n");
    for window in [1, 2] {
        front(&world, window);
        assert_eq!(wait(world.jumper.in_front(vec![in_tmux("s")])), ["s"], "window {window}");
    }
}

#[test]
fn nobody_sees_a_detached_session() {
    let world = world("other\t700\t/dev/ttys001\t50\t$0\n");
    for window in [1, 2] {
        front(&world, window);
        assert!(wait(world.jumper.in_front(vec![in_tmux("s")])).is_empty(), "window {window}");
    }
}

#[test]
fn a_pane_shared_by_two_grouped_sessions_is_found_through_either() {
    let world = world("work-1\t700\t/dev/ttys001\t50\t$0\n");
    world.has_tmux(&format!("{PANES}{}", PANES.replace("work", "work-1")), "work-1\t700\t/dev/ttys001\t50\t$0\n");
    assert_eq!(world.jump(in_tmux("s")).app, "Ghostty");
    assert_eq!(wait(world.jumper.in_front(vec![in_tmux("s")])), ["s"]);
}

#[test]
fn variables_left_by_the_first_terminal_do_not_choose_the_tab() {
    let wezterm = world("work\t700\t/dev/ttys001\t50\t$0\n");
    wezterm.runs(&[(100, "claude"), (90, "zsh"), (80, "tmux")]);
    wezterm.runs(&[(700, "tmux"), (690, "zsh"), (680, "login"), (50, "wezterm-gui")]);
    wezterm.shows([window(3, 50, "wezterm-gui", "zsh")]);
    wezterm.set_env(700, &[("WEZTERM_PANE", "7")]);
    wezterm.says("C:/apps/wezterm-gui/wezterm cli list", r#"[{"pane_id":3,"title":"a"},{"pane_id":7,"title":"b"}]"#);
    wezterm.says("C:/apps/wezterm-gui/wezterm cli activate-pane", "");
    let mut asked = in_tmux("s");
    asked.host.env.insert("WEZTERM_PANE".to_string(), "3".to_string());
    assert_eq!(wezterm.jump(asked).app, "WezTerm");
    let ran = wezterm.ran();
    assert!(ran.iter().any(|line| line.ends_with("activate-pane --pane-id 7")), "{ran:?}");

    let orca = world("work\t700\t/dev/ttys001\t50\t$0\n");
    orca.shows([window(4, 60, "orca", "Orca")]);
    front(&orca, 4);
    let mut asked = in_tmux("s");
    asked.host.env.insert("ORCA_TERMINAL_HANDLE".to_string(), "term_1".to_string());
    assert!(wait(orca.jumper.in_front(vec![asked])).is_empty());
}

#[test]
fn a_program_that_only_inherited_the_variable_is_judged_by_its_own_window() {
    let world = world("work\t700\t/dev/ttys001\t50\t$0\n");
    world.runs(&[(300, "codex"), (290, "zsh"), (20, "code")]);
    world.set_tty(300, "/dev/ttys020");
    world.shows([window(5, 20, "code", "app")]);
    front(&world, 5);
    let mut asked = goto("codex", "editor", "/Users/me/app", "Fix it");
    asked.host = host(&[300, 290], &[("TMUX", "/tmp/t,80,0")]);
    assert_eq!(wait(world.jumper.in_front(vec![asked.clone()])), ["editor"]);
    assert_eq!(world.jump(asked.clone()).app, "VS Code");
    world.tmux_is_late();
    front(&world, 5);
    let world = fresh(world);
    assert_eq!(wait(world.jumper.in_front(vec![asked])), ["editor"]);
}

#[test]
fn a_client_from_another_computer_does_not_hide_the_terminal_that_is_here() {
    let ssh = "work\t500\t/dev/ttys030\t90\t$0\n";
    let world = world(&format!("{ssh}work\t700\t/dev/ttys001\t50\t$0\n"));
    world.runs(&[(500, "tmux"), (490, "zsh"), (480, "sshd")]);
    let landed = world.jump(in_tmux("s"));
    assert_eq!((landed.reach, landed.app.as_str()), (Reach::Session, "Ghostty"));
    assert!(world.ran().iter().any(|line| line.contains("tty of s is \"/dev/ttys001\"")), "{:?}", world.ran());

    world.has_tmux(PANES, ssh);
    front(&world, 1);
    assert_eq!(world.jump(in_tmux("s")).app, "Terminal", "only the other computer is attached");
    assert!(!world.ran().iter().any(|line| line.contains("/dev/ttys030")), "{:?}", world.ran());
}

#[test]
fn a_wezterm_window_that_is_not_listed_is_still_brought_forward_by_its_own_command() {
    let world = world("work\t700\t/dev/ttys001\t50\t$0\n");
    lock(&world.desk.open).clear();
    world.runs(&[(700, "tmux"), (690, "zsh"), (50, "wezterm-gui")]);
    world.set_env(700, &[("WEZTERM_PANE", "7"), ("TERM_PROGRAM", "WezTerm")]);
    world.finds("wezterm", "/opt/bin/wezterm");
    world.says("/opt/bin/wezterm cli list", r#"[{"pane_id":7,"title":"b"}]"#);
    world.says("/opt/bin/wezterm cli activate-pane", "");
    world.jump(in_tmux("s"));
    assert!(world.ran().iter().any(|line| line.ends_with("activate-pane --pane-id 7")), "{:?}", world.ran());
}

#[test]
fn a_terminal_started_from_a_pane_is_not_taken_for_that_pane() {
    let world = world("work\t600\t/dev/ttys002\t50\t$0\n");
    world.runs(&[(300, "claude"), (290, "zsh"), (20, "alacritty"), (90, "zsh"), (80, "tmux"), (TERMINAL, "Terminal")]);
    world.set_tty(300, "/dev/ttys020");
    world.shows([window(5, 20, "alacritty", "zsh")]);
    let mut asked = in_tmux("own");
    asked.host = host(&[300, 290, 20, 90, 80, TERMINAL], &[("TMUX", "/tmp/t,80,0")]);
    assert!(wait(world.jumper.in_front(vec![asked.clone()])).is_empty(), "Terminal shows the pane, not the session");
    front(&world, 5);
    assert_eq!(wait(world.jumper.in_front(vec![asked.clone()])), ["own"]);
    assert_eq!(world.jump(asked).app, "Alacritty");
    assert!(!world.ran().iter().any(|line| line.contains("select-pane")), "{:?}", world.ran());
}

#[test]
fn a_session_with_a_terminal_of_its_own_inside_a_pane_still_belongs_to_the_pane() {
    let world = world("work\t700\t/dev/ttys001\t50\t$0\n");
    world.set_tty(100, "/dev/ttys021");
    front(&world, 2);
    assert_eq!(wait(world.jumper.in_front(vec![in_tmux("s")])), ["s"]);
    assert_eq!(world.jump(in_tmux("s")).app, "Ghostty");
}

#[test]
fn a_session_in_a_popup_is_followed_to_the_terminal_around_it() {
    let panes = format!("{PANES}/dev/ttys040\tmain\t@8\t%8\t890\t1\n");
    let clients = "work\t800\t/dev/ttys041\t60\t$0\nmain\t700\t/dev/ttys001\t50\t$3\n";
    let world = world("");
    world.has_tmux(&panes, clients);
    world.runs(&[(800, "tmux"), (790, "zsh"), (80, "tmux")]);
    world.set_env(800, &[("TMUX", "/tmp/t,80,3")]);
    assert!(wait(world.jumper.in_front(vec![in_tmux("s")])).is_empty());
    front(&world, 2);
    assert_eq!(wait(world.jumper.in_front(vec![in_tmux("s")])), ["s"]);
    assert_eq!(tmux_runs(&world).len(), 1, "{:?}", tmux_runs(&world));
    let landed = world.jump(in_tmux("s"));
    assert_eq!((landed.reach, landed.app.as_str()), (Reach::Session, "Ghostty"));

    let mut direct = in_tmux("direct");
    world.runs(&[(400, "claude"), (80, "tmux")]);
    world.set_tty(400, "/dev/ttys042");
    direct.host = host(&[400, 80, TERMINAL], &[("TMUX", "/tmp/t,80,3")]);
    assert_eq!(wait(world.jumper.in_front(vec![direct.clone()])), ["direct"]);
    front(&world, 1);
    assert!(wait(world.jumper.in_front(vec![direct.clone()])).is_empty());
    assert_eq!(world.jump(direct).app, "Ghostty");
}

#[test]
fn a_tmux_inside_a_tmux_is_followed_to_the_terminal_around_both() {
    let world = world("work\t800\t/dev/ttys041\t60\t$0\n");
    let outer = |shown: &str| format!("/dev/ttys041\tmain\t@8\t%8\t790\t{shown}\n/dev/ttys042\tmain\t@9\t%9\t780\t1\n");
    let clients = "main\t700\t/dev/ttys001\t50\t$3\n";
    world.has_tmux_at("/tmp/outer", &outer("1"), clients);
    world.runs(&[(800, "tmux"), (790, "zsh"), (70, "tmux")]);
    world.set_env(800, &[("TMUX", "/tmp/outer,70,3")]);
    front(&world, 2);
    for _ in 0..2 {
        assert_eq!(wait(world.jumper.in_front(vec![in_tmux("a"), in_tmux("b")])), ["a", "b"]);
    }
    assert_eq!(tmux_runs(&world).len(), 2, "each server once: {:?}", tmux_runs(&world));
    front(&world, 1);
    assert!(wait(world.jumper.in_front(vec![in_tmux("a")])).is_empty());

    assert_eq!(world.jump(in_tmux("a")).app, "Ghostty");
    let ran = tmux_runs(&world);
    assert!(ran.iter().any(|line| line.ends_with("-S /tmp/t select-window -t @1 ; select-pane -t %2")), "{ran:?}");
    assert!(ran.iter().any(|line| line.ends_with("-S /tmp/outer select-window -t @8 ; select-pane -t %8")), "{ran:?}");

    world.has_tmux_at("/tmp/outer", &outer("0"), clients);
    front(&world, 2);
    let world = fresh(world);
    assert!(wait(world.jumper.in_front(vec![in_tmux("a")])).is_empty(), "the outer tmux shows another window");
}

#[test]
fn orca_is_known_by_the_variables_of_the_attached_client() {
    let world = world("work\t700\t/dev/ttys001\t50\t$0\n");
    world.runs(&[(700, "tmux"), (690, "zsh"), (60, "orca-daemon")]);
    world.set_env(700, &[("ORCA_TERMINAL_HANDLE", "term_1")]);
    world.shows([window(4, 61, "orca", "Orca")]);
    assert!(wait(world.jumper.in_front(vec![in_tmux("s")])).is_empty());
    front(&world, 4);
    assert_eq!(wait(world.jumper.in_front(vec![in_tmux("s")])), ["s"]);
    assert_eq!(world.jump(in_tmux("s")).app, "Orca");
}

#[test]
fn only_the_tmux_window_on_screen_counts_as_seen() {
    let world = world("");
    let panes = format!("{}/dev/ttys010\twork\t@2\t%3\t91\t1\n", PANES.replace("\t1\n", "\t0\n"));
    world.has_tmux(&panes, "work\t700\t/dev/ttys001\t50\t$0\n");
    world.runs(&[(101, "claude"), (91, "zsh"), (80, "tmux")]);
    world.set_tty(101, "/dev/ttys010");
    let mut other = in_tmux("shown");
    other.host = host(&[101, 91, 80, TERMINAL], &[("TMUX", "/tmp/t,80,0")]);
    front(&world, 2);
    assert_eq!(wait(world.jumper.in_front(vec![in_tmux("hidden"), other])), ["shown"]);
    assert_eq!(world.jump(in_tmux("hidden")).app, "Ghostty", "a jump goes there all the same");
}

#[test]
fn one_session_that_cannot_find_tmux_does_not_answer_for_the_others() {
    let world = world("work\t700\t/dev/ttys001\t50\t$0\n");
    world.tmux_is_only_at("/opt/local/bin/tmux");
    world.set_path(80, "/opt/local/bin/tmux");
    world.runs(&[(300, "codex"), (290, "zsh")]);
    let mut lost = goto("codex", "lost", "/Users/me/app", "Fix it");
    lost.host = host(&[300, 290], &[("TMUX", "/tmp/t,80,0")]);
    front(&world, 2);
    for _ in 0..2 {
        assert_eq!(wait(world.jumper.in_front(vec![lost.clone(), in_tmux("a"), in_tmux("b")])), ["a", "b"]);
    }
    assert_eq!(tmux_runs(&world).len(), 4, "the usual places and then the running one: {:?}", tmux_runs(&world));
}

#[test]
fn many_sessions_asked_about_again_and_again_ask_tmux_once() {
    let world = world("work\t700\t/dev/ttys001\t50\t$0\n");
    front(&world, 2);
    let sessions = vec![in_tmux("a"), in_tmux("b"), in_tmux("c")];
    for _ in 0..3 {
        assert_eq!(wait(world.jumper.in_front(sessions.clone())), ["a", "b", "c"]);
    }
    assert_eq!(tmux_runs(&world).len(), 1, "{:?}", tmux_runs(&world));

    world.jump(in_tmux("a"));
    assert_eq!(tmux_runs(&world).len(), 3, "a jump asks afresh, once, and then selects");
}

#[test]
fn a_tmux_that_is_slow_missing_or_not_running_is_given_up_quickly() {
    let slow = world("");
    slow.tmux_is_late();
    assert!(wait(slow.jumper.in_front(vec![in_tmux("a"), in_tmux("b")])).is_empty());
    assert_eq!(tmux_runs(&slow).len(), 1, "one wait for all sessions");
    assert_eq!(slow.jump(in_tmux("a")).app, "Terminal");
    assert_eq!(tmux_runs(&slow).len(), 2, "no other copy of tmux is tried");
    let limits: Vec<_> = slow.runs_of("tmux").iter().map(|run| run.timeout_ms).collect();
    assert!(limits.iter().all(|limit| limit.is_some_and(|ms| ms <= 1_000)), "{limits:?}");

    let (missing, not_running) = (world(""), world(""));
    missing.no_tmux();
    not_running.tmux_is_not_running();
    for world in [missing, not_running] {
        assert!(wait(world.jumper.in_front(vec![in_tmux("a"), in_tmux("b")])).is_empty());
        assert!(tmux_runs(&world).len() <= 3 && world.looked_up().is_empty(), "{:?}", tmux_runs(&world));
        assert_eq!(world.jump(in_tmux("a")).app, "Terminal");
    }
}

#[test]
fn tmux_is_told_to_keep_the_tabs_and_waits_for_no_login_shell() {
    let world = world("work\t700\t/dev/ttys001\t50\t$0\n");
    world.jump(in_tmux("s"));
    let runs = world.runs_of("tmux");
    assert!(!runs.is_empty());
    for run in runs {
        assert_eq!(run.env.get("LC_ALL").map(String::as_str), Some("en_US.UTF-8"));
        assert!(run.env.contains_key("PATH"));
    }
}

#[test]
fn a_tmux_outside_the_usual_folders_is_the_one_that_runs_or_the_one_on_the_path() {
    let running = world("");
    running.tmux_is_only_at("/nix/bin/tmux");
    running.set_path(80, "/nix/bin/tmux");
    running.has_tmux(PANES, "work\t700\t/dev/ttys001\t50\t$0\n");
    assert_eq!(running.jump(in_tmux("s")).app, "Ghostty");
    assert!(running.looked_up().is_empty());

    let on_path = world("work\t700\t/dev/ttys001\t50\t$0\n");
    on_path.tmux_is_only_at("/opt/local/bin/tmux");
    on_path.finds("tmux", "/opt/local/bin/tmux");
    assert_eq!(on_path.jump(in_tmux("s")).app, "Ghostty");
}

#[test]
fn on_windows_tmux_is_never_asked() {
    let world = world("work\t700\t/dev/ttys001\t50\t$0\n");
    let world = World { jumper: terminals::serve::Jumper { system: "windows".to_string(), ..world.jumper.clone() }, ..world };
    assert_eq!(wait(world.jumper.in_front(vec![in_tmux("s")])), ["s"]);
    assert_eq!(world.jump(in_tmux("s")).app, "Terminal");
    assert!(tmux_runs(&world).is_empty());
}

#[test]
fn what_tmux_said_is_used_again_for_two_seconds_only() {
    let program = "/opt/homebrew/bin/tmux".to_string();
    let listing = |lines: &str| Listing { program: program.clone(), lines: lines.to_string() };
    let said = |lines: &str| Told { listing: Some(listing(lines)), tried: vec![program.clone()], late: false };
    let nothing = Told { late: true, ..Told::default() };
    let recent = Recent::default();
    assert_eq!(recent.get(None, 10_000), None);
    recent.put(None, 10_000, said("a"));
    recent.put(Some("/tmp/t"), 10_500, nothing.clone());
    assert_eq!(recent.get(None, 11_999), Some(said("a")));
    assert_eq!(recent.get(Some("/tmp/other"), 11_999), None);
    assert_eq!(recent.get(None, 12_000), None);
    assert_eq!(recent.get(Some("/tmp/t"), 12_000), Some(nothing), "no answer is remembered too");
    assert_eq!(recent.get(Some("/tmp/t"), 9_000), None, "the clock was set back");
}
