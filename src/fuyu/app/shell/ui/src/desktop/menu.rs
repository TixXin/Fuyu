use app_kit::Lang;
use app_shell_core::{
    board::size::WidgetSize,
    desktop::{
        GAP,
        arrange::cleared,
        cards::Card,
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

fn through_row(card: &Card, supported: bool, lang: Lang) -> Option<Row> {
    if !supported && !card.click_through {
        return None;
    }
    let title = Word::ClickThrough.text(lang);
    let help = Word::HoldShift.text(lang);
    let action = if card.click_through { "off" } else { "on" };
    Some(row(
        id(&card.id, &["through", action]),
        format!("{title} #{} ({help})", card.id),
        Some(card.click_through),
    ))
}

impl Desktop {
    pub(super) fn rows(&mut self, card: &str, lang: Lang) -> Vec<Row> {
        self.size_for = None;
        let Some(found) = self.cards.get(card) else {
            return Vec::new();
        };
        let kind = self.kind(&found.plugin, &found.widget);
        let mut rows = Vec::new();
        let target = self.window_of(card).filter(|_| !self.settings.locked && kind.is_some());
        if let Some(kind) = kind.filter(|_| target.is_some()) {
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
        rows.extend(through_row(found, self.can_pass_through(card), lang));
        if kind.is_some_and(|kind| kind.settings) {
            let label = Word::Settings.text(lang).to_owned();
            rows.push(row(id(card, &["settings"]), label, None));
        }
        rows.push(Row::Line);
        let label = Word::Remove.text(lang).to_owned();
        rows.push(row(id(card, &["remove"]), label, None));
        self.size_for = target;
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
                self.size_for = None;
                self.settings.locked = !self.settings.locked;
                self.hold = None;
                self.tell(DesktopDeed::Set(self.settings), cx);
                self.sync(cx);
            }
            ["through", "on"] if self.can_pass_through(card) => {
                self.click_through(card, true, cx);
            }
            ["through", "off"] => self.click_through(card, false, cx),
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
        let Some(window) = self.size_for.take() else { return };
        if self.settings.locked || !self.is_awake() || self.window_of(card) != Some(window) {
            return;
        }
        let Some(found) = self.cards.get(card) else { return };
        let Some(kind) = self.kind(&found.plugin, &found.widget) else { return };
        if !kind.offered().contains(&size) {
            return;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_panel_prevents_enabling_but_never_prevents_restoring() {
        let mut card = Card { id: "42".into(), ..Card::default() };
        assert!(through_row(&card, false, Lang::Zh).is_none());
        assert!(matches!(
            through_row(&card, true, Lang::En),
            Some(Row::Command { label, on: Some(false), enabled: true, .. })
                if label.contains("#42") && label.contains("Shift")
        ));
        card.click_through = true;
        for supported in [false, true] {
            assert!(matches!(
                through_row(&card, supported, Lang::Zh),
                Some(Row::Command { label, on: Some(true), enabled: true, .. })
                    if label.contains("#42") && label.contains("点穿")
            ));
        }
    }
}
