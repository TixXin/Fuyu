use fuyu_libs_agents::Found;

use super::{Commands, END, inspect, install, remove};

fn commands() -> Commands {
    Commands { status: "fuyu relay status codex".into(), approval: "fuyu relay approval codex".into() }
}

#[test]
fn quotes_inside_a_string_or_a_comment_open_no_long_string() {
    for first in ["rule = '\"\"\"'\n", "msg = \"'''\"\n", "a = 1 # \"\"\"\n"] {
        let once = install(first, &commands()).unwrap().content;
        assert!(matches!(inspect(&once, &commands()).found, Found::Ours), "{first}");
        assert_eq!(install(&once, &commands()).unwrap().content, once, "{first}");
    }
}

#[test]
fn a_bracket_in_a_quoted_key_still_heads_a_table() {
    let once = install("", &commands()).unwrap().content;
    let trust = "[hooks.state.\"C:/work/[v2]/config.toml:stop:0:0\"]\ntrusted_hash = \"x\"\n";
    let trusted = once.replace(END, &format!("{trust}{END}"));
    assert!(matches!(inspect(&trusted, &commands()).found, Found::Ours));
    assert!(install(&trusted, &commands()).unwrap().content.contains("[v2]"));
}

#[test]
fn a_list_written_over_several_lines_is_not_cut_in_two() {
    let before = "allow = [\n  [\"git\", \"status\"]\n]\n";
    let once = install(before, &commands()).unwrap().content;
    assert!(once.starts_with(before), "{once}");
}

#[test]
fn a_comment_does_not_make_a_hook_of_the_user_ours_or_old() {
    let theirs = "[[hooks.Stop]]\n\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"say done\"\n# was fuyu-agent-status, or fuyu relay status codex\n";
    let installed = install(theirs, &commands()).unwrap();
    assert!(installed.taken.is_empty() && installed.content.contains("say done"), "{}", installed.content);
}

#[test]
fn a_hook_of_the_user_that_only_mentions_ours_refuses_the_change() {
    let theirs = "[[hooks.Stop]]\n\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"say done\"\nstatusMessage = \"fuyu relay status codex\"\n";
    assert!(install(theirs, &commands()).is_err());
    assert!(remove(theirs, &[]).is_err());
}
