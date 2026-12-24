use super::command;
use crate::tray::{Deed, IslandNow, IslandStep, MenuPick, MenuRow, menu_rows};

#[test]
fn plugin_commands_come_first_with_a_line_after_them() {
    let refresh = command("ann.give", "refresh", "Refresh");
    let rows = menu_rows(std::slice::from_ref(&refresh), IslandNow::Shown);
    assert_eq!(
        rows,
        [
            MenuRow::Command(refresh),
            MenuRow::Line,
            MenuRow::Island { shown: true },
            MenuRow::Settings,
            MenuRow::Restart,
            MenuRow::Quit
        ]
    );
    let alone = menu_rows(&[], IslandNow::Hidden);
    assert_eq!(alone.first(), Some(&MenuRow::Island { shown: false }));
    assert!(!alone.contains(&MenuRow::Line));
}

#[test]
fn the_menu_lists_no_more_commands_than_the_card() {
    let many: Vec<_> = (0..12)
        .map(|at| command("ann.give", &at.to_string(), "Run"))
        .collect();
    let rows = menu_rows(&many, IslandNow::Off);
    let commands = rows.iter().filter(|row| matches!(row, MenuRow::Command(_)));
    assert_eq!(commands.count(), 8);
}

#[test]
fn every_row_is_told_apart_when_it_is_picked() {
    let commands = [
        command("ann.give", "refresh", "Refresh"),
        command("bob.give", "refresh", "Refresh"),
    ];
    for row in menu_rows(&commands, IslandNow::Behind) {
        let pick = row.pick();
        assert_eq!(pick.is_none(), row == MenuRow::Line);
        let read = pick.as_ref().and_then(|pick| MenuPick::read(&pick.name()));
        assert_eq!(read, pick);
    }
}

#[test]
fn a_picked_command_names_its_plugin_and_command() {
    for odd in [
        "command",
        "command\nrefresh",
        "command\nann.give\n",
        "command\n\nrefresh",
        "format-disk",
        "",
    ] {
        assert_eq!(MenuPick::read(odd), None, "{odd}");
    }
}

#[test]
fn the_island_row_does_what_its_name_says() {
    for (island, step) in [
        (IslandNow::Shown, IslandStep::Hide),
        (IslandNow::Hidden, IslandStep::Show { focused: true }),
        (IslandNow::Off, IslandStep::TurnOn),
    ] {
        assert_eq!(MenuPick::Island.deed(island), Deed::Island(step));
    }
}
