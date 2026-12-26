use app_kit::Lang;
use app_shell_core::tray::{self, Command, IslandNow, MenuRow};
use app_shell_native::Row;

use super::words::Word;

pub fn menu_rows(commands: &[Command], island: IslandNow, lang: Lang) -> Vec<Row> {
    let made = |row: MenuRow| {
        let Some(pick) = row.pick() else {
            return Row::Line;
        };
        let label = match row {
            MenuRow::Command(command) => command.name,
            MenuRow::Island { shown: true } => Word::HideIsland.text(lang).to_owned(),
            MenuRow::Island { shown: false } => Word::ShowIsland.text(lang).to_owned(),
            MenuRow::Restart => Word::Restart.text(lang).to_owned(),
            MenuRow::Quit => Word::Quit.text(lang).to_owned(),
            MenuRow::Settings | MenuRow::Line => Word::Settings.text(lang).to_owned(),
        };
        Row::Command {
            id: pick.name(),
            label,
            on: None,
            enabled: true,
        }
    };
    tray::menu_rows(commands, island)
        .into_iter()
        .map(made)
        .collect()
}
