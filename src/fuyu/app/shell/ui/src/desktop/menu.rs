use app_kit::Lang;
use app_shell_core::{
    board::size::WidgetSize,
    desktop::{
        GAP,
        arrange::cleared,
        fit::{fit, usual},
        frame::Frame,
        plan::on,
    },
};
use app_shell_native::Row;
use gpui::Context;

use super::{Desktop, DesktopDeed, words::Word};
use crate::board::WidgetKind;

const OURS: &str = "desktop";
const SPLIT: char = '|';

const fn size_name(size: WidgetSize) -> Word {
    match size {
        WidgetSize::S => Word::Small,
        WidgetSize::M => Word::Medium,
        WidgetSize::L => Word::Large,
        WidgetSize::W => Word::Wide,
    }
}

fn id(card: &str, act: &[&str]) -> String {
    let mut made = format!("{OURS}{SPLIT}{card}");
    for part in act {
        made.push(SPLIT);
        made.push_str(part);
    }
    made
}

fn row(id: String, label: String, on: Option<bool>) -> Row {
    Row::Command {
        id,
        label,
        on,
        enabled: true,
    }
}

impl Desktop {
    pub(super) fn rows(&self, card: &str, lang: Lang) -> Vec<Row> {
        let Some(found) = self.cards.get(card) else {
            return Vec::new();
        };
        let kind = self.kind(&found.plugin, &found.widget);
        let mut rows = Vec::new();
        if let Some(kind) = kind {
            let now = fit(&found.frame, kind.offered()).size;
            let sizes = kind.offered().iter().map(|size| {
                let is_now = *size == now && usual(now) == (found.frame.width, found.frame.height);
                let label = size_name(*size).text(lang).to_owned();
                row(id(card, &["size", size.name()]), label, Some(is_now))
            });
            rows.push(Row::More {
                label: Word::Size.text(lang).to_owned(),
                rows: sizes.collect(),
            });
        }
        let is_full = self.cards.is_full();
        let adds = self.kinds.iter().filter(|_| !is_full).map(|kind| {
            row(
                id(card, &["add", &kind.plugin, &kind.widget]),
                kind.title.to_string(),
                None,
            )
        });
        rows.push(Row::More {
            label: Word::Add.text(lang).to_owned(),
            rows: adds.collect(),
        });
        rows.push(Row::Line);
        rows.push(row(
            id(card, &["lock"]),
            Word::Lock.text(lang).to_owned(),
            Some(self.settings.locked),
        ));
        if kind.is_some_and(|kind| kind.settings) {
            let label = Word::Settings.text(lang).to_owned();
            rows.push(row(id(card, &["settings"]), label, None));
        }
        rows.push(Row::Line);
        let label = Word::Remove.text(lang).to_owned();
        rows.push(row(id(card, &["remove"]), label, None));
        rows
    }

    pub fn picked(&mut self, row: &str, cx: &mut Context<Self>) -> bool {
        let parts: Vec<&str> = row.split(SPLIT).collect();
        let [OURS, card, act @ ..] = parts.as_slice() else {
            return false;
        };
        match act {
            ["size", size] => {
                if let Some(size) = WidgetSize::named(size) {
                    self.resize(card, size, cx);
                }
            }
            ["add", plugin, widget] => {
                let beside = self.spots.iter().find(|spot| spot.id == *card);
                let ground = beside.map(|spot| spot.ground);
                self.add(plugin, widget, ground, cx);
            }
            ["lock"] => {
                self.settings.locked = !self.settings.locked;
                self.hold = None;
                self.tell(DesktopDeed::Set(self.settings), cx);
                self.sync(cx);
            }
            ["settings"] => {
                let id = (*card).to_owned().into();
                self.tell(DesktopDeed::Settings { id }, cx);
            }
            ["remove"] => self.remove(card, cx),
            _ => return false,
        }
        true
    }

    fn resize(&mut self, card: &str, size: WidgetSize, cx: &mut Context<Self>) {
        let Some(spot) = self.spots.iter().find(|spot| spot.id == card) else {
            return;
        };
        let (width, height) = usual(size);
        let wanted = Frame::new(spot.frame.left, spot.frame.top, width, height);
        let ground = &self.grounds[spot.ground];
        let others = on(&self.spots, spot.ground, Some(card));
        let Some(frame) = cleared(wanted, &others, ground.canvas(), GAP) else {
            return;
        };
        if self.cards.put(card, ground.home(), frame) {
            self.changed(cx);
        }
    }

    pub(super) fn kind(&self, plugin: &str, widget: &str) -> Option<&WidgetKind> {
        self.kinds
            .iter()
            .find(|kind| kind.plugin == plugin && kind.widget == widget)
    }
}
