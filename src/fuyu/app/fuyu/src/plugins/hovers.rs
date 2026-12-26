use app_shell_ui::Island;
use fuyu_api::Point;
use fuyu_view::Hover;
use gpui::{Context, SharedString};

use super::{
    bridge::{At, Bridge},
    convert::{self, Assets},
    pages::first_page,
    placed::read,
};

impl Bridge {
    pub(super) fn hovers(&self, island: &mut Island, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        let mut entries = Vec::new();
        let mut presses = Vec::new();
        for placed in kernel.placed(Point::Hover) {
            let Some(hover) = read::<Hover>(&placed) else { continue };
            let (svg, picture) = self.finders(&kernel, &placed.plugin);
            let page = first_page(&kernel, &placed.plugin);
            let entry = convert::hover(&placed.plugin, &placed.surface.id, &hover, page, Assets { svg: &svg, picture: &picture });
            presses.push((entry.key.clone(), hover.on));
            entries.push(entry);
        }
        self.pressable(Point::Hover, presses);
        island.set_hovers(entries, cx);
    }

    pub(super) fn hovers_seen(&self, keys: &[SharedString]) {
        let Some(kernel) = self.kernel() else { return };
        let now: Vec<At> = keys.iter().filter_map(|key| At::of(Point::Hover, key)).collect();
        let before = self.hovered.replace(now.clone());
        for at in &before {
            if !now.contains(at) {
                kernel.visible(&at.plugin, at.surface.clone(), false);
            }
        }
        for at in &now {
            if !before.contains(at) {
                kernel.visible(&at.plugin, at.surface.clone(), true);
            }
        }
    }

    pub(super) fn hovers_gone(&self, plugin: &str) {
        self.hovered.borrow_mut().retain(|at| *at.plugin != *plugin);
    }

    pub(super) fn hover_pressed(&self, key: &SharedString, action: Option<String>) {
        match action {
            None => self.pressed(Point::Hover, key),
            Some(action) => {
                if let Some(at) = At::of(Point::Hover, key) {
                    let (action, seal) = convert::unpacked(action);
                    self.act(&at, action, seal);
                }
            }
        }
    }
}
