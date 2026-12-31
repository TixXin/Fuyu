use std::collections::BTreeMap;

use app_kernel::WidgetPatch;
use app_shell_core::board::layout::Settings;
use app_shell_ui::board::{BoardDeed, Piece};
use fuyu_api::{Point, WidgetContext};
use gpui::App;
use serde_json::Value;

use super::{bridge::{At, Bridge}, faces::Place};

fn apply(settings: &mut Settings, revision: &mut u64, expected: u64, patch: BTreeMap<String, Value>) -> bool {
    if *revision != expected || patch.len() > 64 {
        return false;
    }
    let Some(next) = revision.checked_add(1) else { return false };
    let mut updated = settings.clone();
    for (key, value) in patch {
        if key.is_empty() {
            return false;
        }
        if value.is_null() {
            updated.remove(&key);
        } else if let Ok(value) = serde_json::from_value(value) {
            updated.insert(key, value);
        } else {
            return false;
        }
    }
    if updated.len() > 64 || !serde_json::to_vec(&updated).is_ok_and(|bytes| bytes.len() <= 65536) {
        return false;
    }
    *settings = updated;
    *revision = next;
    true
}

impl Bridge {
    pub(super) fn context_for(&self, piece: &Piece, cx: &App) -> WidgetContext {
        let card = piece.id.strip_prefix("desktop/");
        let saved = |settings: &Settings, revision| {
            let config = settings.iter().filter_map(|(key, value)| Some((key.clone(), serde_json::to_value(value).ok()?))).collect();
            (config, revision)
        };
        let (config, revision) = match card {
            Some(id) => self.desktop().and_then(|desktop| {
                let item = desktop.read(cx).cards().get(id)?;
                (piece.plugin == item.plugin.as_str() && piece.widget == item.widget.as_str()).then(|| saved(&item.settings, item.revision))
            }),
            None => self.board_of(&piece.id).and_then(|(board, id)| {
                let item = board.read(cx).layout().item(&id)?;
                (piece.plugin == item.plugin.as_str() && piece.widget == item.widget.as_str()).then(|| saved(&item.settings, item.revision))
            }),
        }.unwrap_or_default();
        WidgetContext {
            instance: piece.id.to_string(),
            place: if card.is_some() { "desktop" } else { "home" }.to_owned(),
            size: piece.widget_size.name().to_owned(),
            config,
            revision,
        }
    }

    fn board_of(&self, instance: &str) -> Option<(gpui::Entity<app_shell_ui::board::Board>, String)> {
        match Place::of(instance) {
            (Place::Home, id) => Some((self.board()?, id.to_owned())),
            (Place::Glance, id) => Some((self.glance_board()?, id.to_owned())),
            (Place::Desktop, _) => None,
        }
    }

    fn widget_for_update(&self, plugin: &str, instance: &str, cx: &App) -> Option<String> {
        if instance.is_empty() {
            return None;
        }
        let board = self.board();
        let layout = board.as_ref().map(|board| board.read(cx).layout());
        if let Some(id) = instance.strip_prefix("desktop/") {
            if id.is_empty() || layout.is_some_and(|layout| layout.item(instance).is_some()) {
                return None;
            }
            let desktop = self.desktop()?;
            let mut found = desktop.read(cx).cards().items.iter().filter(|card| card.id == id);
            let card = found.next()?;
            (found.next().is_none() && card.plugin == plugin).then(|| card.widget.clone())
        } else {
            let (board, id) = self.board_of(instance)?;
            let mut found = board.read(cx).layout().items.iter().filter(|item| item.id == id);
            let item = found.next()?;
            (found.next().is_none() && item.plugin == plugin).then(|| item.widget.clone())
        }
    }

    pub(super) fn receive_widget_update(
        &self,
        plugin: &str,
        instance: &str,
        expected: u64,
        patch: WidgetPatch,
        cx: &mut App,
    ) {
        let Some(kernel) = self.kernel() else { return };
        let Some(widget) = self.widget_for_update(plugin, instance, cx) else { return };
        patch.owner.try_with_current(&kernel, plugin, &widget, || {
            self.apply_widget(plugin, instance, expected, patch.values, cx);
        });
    }

    fn apply_widget(&self, plugin: &str, instance: &str, expected: u64, patch: BTreeMap<String, Value>, cx: &mut App) {
        let widget = if let Some(id) = instance.strip_prefix("desktop/") {
            let Some(desktop) = self.desktop() else { return };
            let mut cards = desktop.read(cx).cards().clone();
            let Some(item) = cards.items.iter_mut().find(|item| item.id == id && item.plugin == plugin) else { return };
            if !apply(&mut item.settings, &mut item.revision, expected, patch) {
                return;
            }
            let widget = item.widget.clone();
            desktop.update(cx, |desk, cx| desk.set(desk.settings(), cards, cx));
            self.save_desktop(&desktop, cx);
            widget
        } else {
            let Some((board, id)) = self.board_of(instance) else { return };
            let mut layout = board.read(cx).layout().clone();
            let Some(item) = layout.items.iter_mut().find(|item| item.id == id && item.plugin == plugin) else { return };
            if !apply(&mut item.settings, &mut item.revision, expected, patch) {
                return;
            }
            let widget = item.widget.clone();
            board.update(cx, |board, cx| board.set_layout(layout.clone(), cx));
            if Place::of(instance).0 == Place::Glance {
                self.glance_told(BoardDeed::Changed(layout), cx);
            } else {
                self.board_told(BoardDeed::Changed(layout), cx);
            }
            widget
        };
        let mut at = At::new(plugin, Point::Widget, &widget);
        at.surface.instance = Some(instance.to_owned());
        self.redraw_widgets(&at, cx);
        self.check_card_pages(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Bridge {
        pub(in crate::plugins) fn update_widget(&self, plugin: &str, instance: &str, expected: u64, patch: BTreeMap<String, Value>, cx: &mut App) {
            self.apply_widget(plugin, instance, expected, patch, cx);
        }
    }

    #[test]
    fn an_old_update_cannot_replace_a_new_city_or_another_card() {
        let mut first = Settings::new();
        let mut revision = 0;
        let patch = |city: &str| BTreeMap::from([("city".to_owned(), Value::from(city))]);
        assert!(apply(&mut first, &mut revision, 0, patch("Paris")));
        assert!(!apply(&mut first, &mut revision, 0, patch("Rome")));
        assert_eq!(serde_json::to_value(&first).unwrap()["city"], "Paris");
        assert_eq!(revision, 1);
    }
}
