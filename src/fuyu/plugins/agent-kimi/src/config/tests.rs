use fuyu_libs_agents::Found;

use super::{END, inspect, install, remove};

const COMMAND: &str = "fuyu relay status kimiCode";
const NOTED: &str = "[[hooks]]\nevent = \"Stop\"\ncommand = \"say done\"\n# was fuyu-agent-status before\n# fuyu relay status kimiCode is the new one\n";

#[test]
fn a_comment_that_names_fuyu_does_not_make_a_hook_ours() {
    let once = install(NOTED, COMMAND).unwrap();
    assert!(once.taken.is_empty() && once.content.starts_with(NOTED), "{}", once.content);
    assert_eq!(remove(&once.content, &[]).unwrap().matches("say done").count(), 1);
}

#[test]
fn quotes_inside_a_string_or_a_comment_open_no_long_string() {
    for first in ["rule = '\"\"\"'\n", "msg = \"'''\"\n", "a = 1 # \"\"\"\n"] {
        let once = install(first, COMMAND).unwrap().content;
        assert!(inspect(&once, COMMAND) == Found::Ours, "{first}");
        assert_eq!(install(&once, COMMAND).unwrap().content, once, "{first}");
    }
}

#[test]
fn a_bracket_in_a_quoted_key_still_heads_a_table() {
    let once = install("", COMMAND).unwrap().content;
    let added = "[providers.\"C:/work/[v2]\"]\ntype = \"openai\"\n";
    let edited = once.replace(END, &format!("{added}{END}"));
    assert!(inspect(&edited, COMMAND) == Found::Ours);
    assert!(remove(&edited, &[]).unwrap().contains("[v2]"));
}

#[test]
fn a_list_written_over_several_lines_is_not_cut_in_two() {
    let before = "allow = [\n  [\"git\", \"status\"]\n]\n";
    let once = install(before, COMMAND).unwrap().content;
    assert!(once.starts_with(before), "{once}");
}

#[test]
fn a_file_that_cannot_be_read_gets_nothing_added_back() {
    let old = vec!["[[hooks]]\nevent = \"Stop\"\ncommand = \"fuyu-agent-status\"\n".to_owned()];
    assert!(remove("model = [", &old).is_err());
    assert_eq!(remove("model = [", &[]).unwrap(), "model = [");
}

#[test]
fn a_change_that_would_move_a_table_onto_a_hook_of_the_user_is_refused() {
    let theirs = "[[hooks]]\nevent = \"Stop\"\ncommand = \"say done\"\n\n[[hooks]]\nevent = \"Stop\"\ncommand = \"fuyu relay status kimiCode\"\n\n[hooks.env]\nA = \"1\"\n";
    assert!(install(theirs, COMMAND).is_err());
    assert!(remove(theirs, &[]).is_err());
}
