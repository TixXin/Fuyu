use std::sync::Arc;

use app_kernel::Listed;
use app_shell_core::tray::{Command, IslandNow};
use app_shell_native::{Icon, Row, Tray, TrayTold};
use app_shell_ui::tray::menu_rows;

use crate::words::{Lang, Word};

const PICTURE: &[u8] = include_bytes!("../icons/tray.png");

pub struct Menu {
    tray: Tray,
    lang: Lang,
    shown: Vec<Row>,
}

pub fn rows(commands: Vec<Listed>, island: IslandNow, lang: Lang) -> Vec<Row> {
    let wanted = commands.into_iter().filter(|listed| listed.command.in_tray);
    let named = wanted.map(|Listed { plugin, command, .. }| Command { plugin: plugin.to_string(), id: command.id, name: command.title.get(lang.locale()).to_owned() });
    menu_rows(&named.collect::<Vec<_>>(), island, lang.kit())
}

fn picture() -> std::io::Result<Icon> {
    let picture = image::load_from_memory(PICTURE).map_err(std::io::Error::other)?.into_rgba8();
    let (width, height) = picture.dimensions();
    Ok(Icon { rgba: picture.into_raw(), width, height })
}

impl Menu {
    pub fn show(lang: Lang, told: Arc<dyn Fn(TrayTold) + Send + Sync>) -> std::io::Result<Self> {
        let mut menu = Self { tray: Tray::show(picture()?, Word::Name.text(lang), told)?, lang, shown: Vec::new() };
        menu.set(Vec::new(), IslandNow::Shown)?;
        Ok(menu)
    }

    pub fn speak(&mut self, lang: Lang) -> std::io::Result<()> {
        self.lang = lang;
        self.tray.hint(Word::Name.text(lang))
    }

    pub fn set(&mut self, commands: Vec<Listed>, island: IslandNow) -> std::io::Result<()> {
        let rows = rows(commands, island, self.lang);
        if rows != self.shown {
            self.tray.rows(&rows)?;
            self.shown = rows;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use app_shell_core::tray::MenuPick;

    use super::*;

    fn listed(id: &str, in_tray: bool) -> Listed {
        let command = serde_json::json!({ "id": id, "title": { "zh": "收好", "en": "Tidy up" }, "in_tray": in_tray });
        Listed { plugin: "@a/b".into(), command: serde_json::from_value(command).unwrap(), key: None, holds_key: false }
    }

    #[test]
    fn only_the_commands_that_ask_are_above_the_fixed_rows_and_all_can_be_picked() {
        let rows = rows(vec![listed("tidy", true), listed("other", false)], IslandNow::Shown, Lang::Zh);
        assert!(matches!(&rows[..2], [Row::Command { label, .. }, Row::Line] if label == "收好"));
        let picks = rows.iter().filter_map(|row| if let Row::Command { id, .. } = row { Some(MenuPick::read(id).unwrap()) } else { None });
        let command = MenuPick::Command { plugin: "@a/b".into(), id: "tidy".into() };
        assert_eq!(picks.collect::<Vec<_>>(), [command, MenuPick::Island, MenuPick::Settings, MenuPick::Restart, MenuPick::Quit]);
    }

    #[test]
    fn the_picture_opens() {
        let icon = picture().unwrap();
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    }
}
