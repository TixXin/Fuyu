use super::command;
use crate::tray::{MAX_COMMANDS, listed};

#[test]
fn the_card_keeps_named_commands_once_and_at_most_eight() {
    let kept = listed([
        command("ann.give", "refresh", "Refresh"),
        command("ann.give", "", "No id"),
        command("ann.give", "mute", " "),
        command("ann.give", "refresh", "Again"),
        command("bob.give", "refresh", "Refresh"),
    ]);
    assert_eq!(
        kept,
        [
            command("ann.give", "refresh", "Refresh"),
            command("bob.give", "refresh", "Refresh")
        ]
    );
    let kept = listed((0..12).map(|at| command("ann.give", &at.to_string(), "Run")));
    assert_eq!(kept.len(), MAX_COMMANDS);
    assert_eq!(kept.last().map(|last| last.id.as_str()), Some("7"));
}
