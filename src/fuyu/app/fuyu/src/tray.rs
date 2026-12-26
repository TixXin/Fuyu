use std::sync::Arc;

use app_kernel::{Kernel, Listed};
use app_shell_core::tray::{Command, IslandNow, listed};
use app_shell_native::{Icon, Row, Tray, TrayTold};
use app_shell_ui::tray::menu_rows;
use gpui::Window;

use crate::{
    places::BESIDE_THE_INSTALLED,
    update::State,
    words::{Lang, Word},
};

#[cfg(any(target_os = "macos", test))]
mod items;
#[cfg(target_os = "macos")]
#[path = "tray/mac.rs"]
mod mac;

#[cfg(not(target_os = "macos"))]
const PICTURE: &[u8] = include_bytes!("../icons/tray.png");

pub const STOP_WAITING: &str = "stop-waiting";
pub const UPDATE: &str = "update";
pub const UPDATE_VERSION: &str = "update:";

pub fn wait(lang: Lang, told: Arc<dyn Fn(TrayTold) + Send + Sync>) -> std::io::Result<Tray> {
    let tray = Tray::show(picture(kept_mark())?, Word::WaitingHint.text(lang), told)?;
    tray.menu_on_left_click();
    let row = |id: &str, word: Word, enabled| Row::Command { id: id.to_owned(), label: word.text(lang).to_owned(), on: None, enabled };
    tray.rows(&[row("waiting", Word::WaitingRow, false), Row::Line, row(STOP_WAITING, Word::WaitingQuit, true)])?;
    Ok(tray)
}

pub struct Menu {
    #[cfg(target_os = "macos")]
    items: items::Items<app_shell_native::StatusItem>,
    tray: Tray,
    lang: Lang,
    shown: Vec<Row>,
    visible: bool,
}

pub fn update_row(state: &State, lang: Lang) -> Row {
    let (word, version, enabled) = match state {
        State::Idle => (Word::CheckForUpdate, String::new(), true),
        State::Checking => (Word::Checking, String::new(), false),
        State::Downloading(version) => (Word::Downloading, version.clone(), false),
        State::Ready(offer, _) => (Word::UpdateTo, offer.version.to_string(), true),
        State::Portable(version) => (Word::GetPortable, version.clone(), true),
        State::Installing(version) => (Word::Installing, version.clone(), false),
    };
    let id = if version.is_empty() { UPDATE.to_owned() } else { format!("{UPDATE_VERSION}{version}") };
    Row::Command { id, label: word.text(lang).replacen("{}", &version, 1), on: None, enabled }
}

pub fn rows(commands: Vec<Listed>, island: IslandNow, lang: Lang) -> Vec<Row> {
    let wanted = commands.into_iter().filter(|one| one.command.in_tray);
    let named = wanted.map(|Listed { plugin, command, .. }| Command { plugin: plugin.to_string(), id: command.id, name: command.title.get(lang.locale()).to_owned() });
    menu_rows(&listed(named), island, lang.kit())
}

fn hint(lang: Lang, development: bool) -> &'static str {
    if development { Word::DevHint.text(lang) } else { "Fuyu" }
}

#[cfg(target_os = "macos")]
pub fn kept_mark() -> Option<Vec<u8>> {
    mac::kept_in(&crate::old::home()?)
}

#[cfg(not(target_os = "macos"))]
pub fn kept_mark() -> Option<Vec<u8>> {
    None
}

#[cfg(target_os = "macos")]
fn picture(kept: Option<Vec<u8>>) -> std::io::Result<Icon> {
    Ok(mac::icon(kept))
}

#[cfg(not(target_os = "macos"))]
fn picture(_: Option<Vec<u8>>) -> std::io::Result<Icon> {
    let picture = image::load_from_memory(PICTURE).map_err(std::io::Error::other)?.into_rgba8();
    let (width, height) = picture.dimensions();
    Ok(Icon { rgba: picture.into_raw(), width, height })
}

impl Menu {
    pub fn show(lang: Lang, kept: Option<Vec<u8>>, visible: bool, told: Arc<dyn Fn(TrayTold) + Send + Sync>) -> std::io::Result<Self> {
        let mut menu = Self {
            #[cfg(target_os = "macos")]
            items: Default::default(),
            tray: Tray::show(picture(kept)?, hint(lang, BESIDE_THE_INSTALLED), told)?,
            lang, shown: Vec::new(), visible: true,
        };
        menu.set(None, IslandNow::Shown, None)?;
        menu.set_visible(visible)?;
        Ok(menu)
    }

    pub fn speak(&mut self, lang: Lang) -> std::io::Result<()> {
        self.lang = lang;
        self.tray.hint(hint(lang, BESIDE_THE_INSTALLED))
    }

    pub fn set(&mut self, kernel: Option<&Kernel>, island: IslandNow, update: Option<&State>) -> std::io::Result<()> {
        let commands = kernel.map(Kernel::commands).unwrap_or_default();
        #[cfg(target_os = "macos")]
        self.sync_items(kernel, &commands);
        let mut rows = rows(commands, island, self.lang);
        if let Some(update) = update {
            rows.insert(rows.len().saturating_sub(1), update_row(update, self.lang));
        }
        if rows != self.shown {
            self.tray.rows(&rows)?;
            self.shown = rows;
        }
        Ok(())
    }

    pub fn set_visible(&mut self, on: bool) -> std::io::Result<()> {
        if self.visible != on {
            self.tray.visible(on)?;
            self.visible = on;
        }
        Ok(())
    }

    pub fn pop_up(&self, window: &Window) -> Option<Box<dyn FnOnce() -> bool>> {
        self.tray.pop_up(window)
    }
}

#[cfg(test)]
mod tests {
    use app_shell_core::tray::MenuPick;

    use super::*;

    fn listed(id: &str, in_tray: bool) -> Listed {
        let command = serde_json::json!({ "id": id, "title": { "zh": "收好", "en": "Tidy up" }, "in_tray": in_tray });
        Listed { plugin: "@a/b".into(), command: serde_json::from_value(command).unwrap(), key: None, holds_key: false, on_win_v: false }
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
    fn an_independent_item_does_not_change_tray_membership() {
        for in_tray in [true, false] {
            let mut command = listed("open", in_tray);
            let before = rows(vec![command.clone()], IslandNow::Off, Lang::En);
            let item = serde_json::json!({"title": {"zh": "开", "en": "Open"}});
            command.command.extra.insert("mac_menu_item".into(), item);
            assert_eq!(rows(vec![command], IslandNow::Off, Lang::En), before);
        }
    }

    #[test]
    fn the_picture_opens() {
        let icon = picture(None).unwrap();
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_menu_bar_picture_is_a_jellyfish_on_nothing() {
        let icon = picture(None).unwrap();
        assert_eq!((icon.width, icon.height), (52, 36));
        let alpha = |x: u32, y: u32| icon.rgba[((y * icon.width + x) * 4 + 3) as usize];
        assert_eq!([alpha(0, 0), alpha(51, 0), alpha(0, 35), alpha(51, 35)], [0; 4]);
        let clear = icon.rgba.chunks(4).filter(|pixel| pixel[3] == 0).count();
        assert!(clear > 52 * 36 / 5, "{clear} clear pixels");
        assert!(icon.rgba.chunks(4).any(|pixel| pixel[3] == 255));
        assert!(icon.rgba.chunks(4).all(|pixel| pixel[..3] == [0, 0, 0]));
    }

    #[test]
    fn the_hint_is_the_name_and_says_when_it_is_a_development_build() {
        assert_eq!([hint(Lang::Zh, false), hint(Lang::En, false)], ["Fuyu", "Fuyu"]);
        assert_eq!([hint(Lang::Zh, true), hint(Lang::En, true)], ["Fuyu 开发版", "Fuyu Dev"]);
    }
}
