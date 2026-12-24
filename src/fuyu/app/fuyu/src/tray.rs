use std::sync::Arc;

use app_shell_native::{Icon, Row, Tray, TrayTold};

use crate::words::{Lang, Word};

const PICTURE: &[u8] = include_bytes!("../icons/tray.png");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Show,
    Settings,
    Restart,
    Quit,
}

const PICKS: [(Pick, &str, Word); 4] =
    [(Pick::Show, "show", Word::Show), (Pick::Settings, "settings", Word::Settings), (Pick::Restart, "restart", Word::Restart), (Pick::Quit, "quit", Word::Quit)];

impl Pick {
    pub fn read(id: &str) -> Option<Self> {
        PICKS.iter().find(|(_, name, _)| *name == id).map(|(pick, ..)| *pick)
    }
}

fn rows(lang: Lang) -> Vec<Row> {
    let row = |(_, id, word): &(Pick, &str, Word)| Row::Command { id: (*id).to_owned(), label: word.text(lang).to_owned(), on: None, enabled: true };
    let (first, rest) = PICKS.split_at(2);
    first.iter().map(row).chain([Row::Line]).chain(rest.iter().map(row)).collect()
}

fn picture() -> std::io::Result<Icon> {
    let picture = image::load_from_memory(PICTURE).map_err(std::io::Error::other)?.into_rgba8();
    let (width, height) = picture.dimensions();
    Ok(Icon { rgba: picture.into_raw(), width, height })
}

pub fn show(lang: Lang, told: Arc<dyn Fn(TrayTold) + Send + Sync>) -> std::io::Result<Tray> {
    let tray = Tray::show(picture()?, Word::Name.text(lang), told)?;
    tray.rows(&rows(lang))?;
    Ok(tray)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_can_be_picked() {
        for lang in [Lang::Zh, Lang::En] {
            let picks = rows(lang).into_iter().filter_map(|row| match row {
                Row::Command { id, .. } => Some(Pick::read(&id)),
                Row::Line => None,
            });
            assert_eq!(picks.collect::<Vec<_>>(), [Some(Pick::Show), Some(Pick::Settings), Some(Pick::Restart), Some(Pick::Quit)]);
        }
        assert_eq!(Pick::read("else"), None);
    }

    #[test]
    fn the_picture_opens() {
        let icon = picture().unwrap();
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    }
}
