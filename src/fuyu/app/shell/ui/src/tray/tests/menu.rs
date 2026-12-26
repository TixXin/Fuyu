use app_kit::Lang;
use app_shell_core::tray::{IslandNow, MenuPick};
use app_shell_native::Row;

use super::command;
use crate::tray::menu_rows;

fn labels(island: IslandNow, lang: Lang) -> Vec<String> {
    let label = |row| match row {
        Row::Command { label, enabled, .. } => {
            assert!(enabled);
            label
        }
        Row::Line => "-".to_owned(),
        Row::More { label, .. } => label,
    };
    let rows = menu_rows(&[command("tidy", "Tidy up")], island, lang);
    rows.into_iter().map(label).collect()
}

#[test]
fn the_menu_speaks_both_languages() {
    assert_eq!(
        labels(IslandNow::Behind, Lang::Zh),
        ["Tidy up", "-", "隐藏岛屿", "设置", "重启", "退出"]
    );
    assert_eq!(
        labels(IslandNow::Off, Lang::En),
        ["Tidy up", "-", "Show island", "Settings", "Restart", "Quit"]
    );
}

#[test]
fn a_row_comes_back_as_what_it_stands_for() {
    let rows = menu_rows(&[command("tidy", "Tidy up")], IslandNow::Shown, Lang::En);
    let picks: Vec<MenuPick> = rows
        .iter()
        .filter_map(|row| match row {
            Row::Command { id, .. } => MenuPick::read(id),
            Row::Line | Row::More { .. } => None,
        })
        .collect();
    let tidy = MenuPick::Command {
        plugin: "ann.tools".to_owned(),
        id: "tidy".to_owned(),
    };
    assert_eq!(
        picks,
        [
            tidy,
            MenuPick::Island,
            MenuPick::Settings,
            MenuPick::Restart,
            MenuPick::Quit
        ]
    );
}
