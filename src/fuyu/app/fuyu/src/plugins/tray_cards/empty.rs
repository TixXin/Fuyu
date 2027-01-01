use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use app_kernel::{Kernel, Plugin, PluginState, Status, SwitchSnapshot};
use fuyu_api::{Manifest, Point, PointEntry};
use fuyu_view::{Node, Stack};
use gpui::{App, Window};

use super::{At, Bridge, Msg};
use crate::plugins::{failed::Issue, refresh::matching_install};

struct Saved {
    owner: Arc<PluginState>,
    result: Result<Box<Node>, Issue>,
    version: u64,
}

struct Slot {
    target: SwitchSnapshot,
    manifest: Arc<Manifest>,
    opted: bool,
    selected: bool,
    empty: bool,
    saved: Option<Saved>,
}

impl Slot {
    fn installed(&self, kernel: &Kernel) -> bool {
        kernel.plugins().iter().any(|plugin| {
            plugin.id.as_ref() == self.target.id()
                && !matches!(plugin.status, Status::Off { .. } | Status::NotNeeded | Status::Broken { .. })
                && plugin.manifest.as_ref().is_some_and(|manifest| Arc::ptr_eq(manifest, &self.manifest))
        })
    }
}

#[derive(Default)]
pub(in crate::plugins) struct Contents(HashMap<At, Slot>);

impl Contents {
    pub(super) fn offer(
        &mut self, bridge: &Bridge, at: &At, plugin: &Plugin, target: &SwitchSnapshot,
        manifest: &Arc<Manifest>, point: &PointEntry,
    ) -> bool {
        if !matches!(plugin.status, Status::Idle | Status::Running | Status::Starting | Status::Updating)
            || !target.saved_on() || target.paused() || target.runtime_blocked()
        {
            return false;
        }
        let mut prior = bridge.tray_contents.borrow_mut();
        let keep = prior.0.get(at).is_some_and(|slot| {
            slot.target.same_installation(target) && Arc::ptr_eq(manifest, &slot.manifest)
        });
        let mut slot = if keep {
            prior.0.remove(at).expect("matched tray slot")
        } else {
            Slot {
                target: target.clone(),
                manifest: manifest.clone(),
                opted: point.extra.get("hide_when_empty").and_then(serde_json::Value::as_bool) == Some(true),
                selected: false,
                empty: false,
                saved: None,
            }
        };
        if target.update_pending() {
            slot.empty = false;
            slot.saved = None;
        }
        let empty = slot.empty;
        self.0.insert(at.clone(), slot);
        empty
    }
}

impl Bridge {
    fn discard_tray(&self, at: &At, cx: &mut App) {
        self.forget_surface(at, cx);
        self.failed.borrow_mut().remove(at);
        self.views.borrow_mut().remove(at);
    }

    pub(super) fn replace_tray_contents(&self, contents: Contents, cx: &mut App) {
        let retired = self.tray_contents.replace(contents);
        for at in retired.0.keys() {
            self.discard_tray(at, cx);
        }
    }

    pub(in crate::plugins) fn forget_tray_plugin(&self, plugin: &str, cx: &mut App) {
        let at = self.tray_contents.borrow().0.keys().find(|at| &*at.plugin == plugin).cloned();
        if let Some(at) = at {
            self.tray_contents.borrow_mut().0.remove(&at);
            self.discard_tray(&at, cx);
        }
    }

    pub(in crate::plugins) fn reset_tray(&self, cx: &mut App) {
        self.cancel_unselected(&[], cx);
        self.tray_window.set(None);
        self.replace_tray_contents(Contents::default(), cx);
    }

    pub(super) fn tray_selection_changed(&self, selected: &[String], cx: &mut App) {
        self.cancel_unselected(selected, cx);
        drop(self.inbox.unbounded_send(Msg::TrayCards));
    }

    fn cancel_unselected(&self, selected: &[String], cx: &mut App) {
        let mut contents = self.tray_contents.borrow_mut();
        for (at, slot) in &mut contents.0 {
            if !slot.selected || selected.iter().any(|id| id == &*at.plugin) {
                continue;
            }
            slot.selected = false;
            slot.saved = None;
            if self.active(at) && self.kernel().is_some_and(|kernel| slot.installed(&kernel)) {
                self.surface_seen(at, false, cx);
            } else {
                self.forget_surface(at, cx);
            }
        }
    }

    pub(super) fn tray_cards_now(&self, cx: &mut App) {
        let Some(tray) = self.tray_card.borrow().clone() else { return };
        let selection = tray.read(cx).card_selection(cx);
        self.tray_window.set(selection.map(|(window, _, _)| window));
        let Some((_, selected, shown)) = selection else {
            self.cancel_unselected(&[], cx);
            return;
        };
        let mut now = HashSet::new();
        let mut check = Vec::new();
        for (at, slot) in &mut self.tray_contents.borrow_mut().0 {
            let chosen = selected.iter().any(|id| id == &*at.plugin);
            if chosen && !slot.selected && slot.empty {
                check.push(at.clone());
            }
            slot.selected = chosen;
            if shown.iter().any(|id| id.as_str() == &*at.plugin) {
                now.insert(at.clone());
            }
        }
        let before: HashSet<_> = self.shown.borrow().iter()
            .filter(|at| at.surface.point == Point::Tray).cloned().collect();
        for gone in before.difference(&now) {
            self.surface_seen(gone, false, cx);
        }
        for come in now.difference(&before) {
            self.surface_seen(come, true, cx);
        }
        for at in check {
            self.render(at, cx);
        }
    }

    pub(in crate::plugins) fn tray_accepts(&self, at: &At, owner: &PluginState, cx: &App) -> bool {
        let tray = self.tray_card.borrow();
        let Some((window, selected, shown)) = tray.as_ref().and_then(|tray| tray.read(cx).card_selection(cx)) else {
            return false;
        };
        let contents = self.tray_contents.borrow();
        let Some(slot) = contents.0.get(at) else { return false };
        let visible = self.active(at) && shown.iter().any(|id| id.as_str() == &*at.plugin);
        slot.selected && (slot.empty || visible) && self.tray_window.get() == Some(window)
            && selected.iter().any(|id| id == &*at.plugin)
            && owner.matches_manifest(&slot.manifest) == Some(true)
            && !owner.update_pending
            && matches!(owner.status, Some(Status::Idle | Status::Starting | Status::Running))
    }

    pub(in crate::plugins) fn tray_changed(&self, at: At, cx: &mut App) {
        let should_draw = self.tray_contents.borrow_mut().0.get_mut(&at).is_some_and(|slot| {
            slot.saved = None;
            slot.selected && (slot.empty || self.active(&at))
        });
        if should_draw {
            self.render(at, cx);
        }
    }

    pub(in crate::plugins) fn tray_saved(&self, at: &At) -> bool {
        self.tray_contents.borrow().0.get(at).is_some_and(|slot| slot.saved.is_some())
    }

    pub(in crate::plugins) fn tray_drawn(
        &self, at: At, owner: Arc<PluginState>, result: Result<Box<Node>, Issue>, window: &mut Window, cx: &mut App,
    ) {
        let mut contents = self.tray_contents.borrow_mut();
        let Some(slot) = contents.0.get_mut(&at) else { return };
        let empty = slot.opted && matches!(result.as_deref(), Ok(Node::Stack(stack)) if stack == &Stack::default());
        let changed = slot.empty != empty;
        slot.empty = empty;
        slot.saved = (!empty).then(|| Saved { owner, result, version: self.refresh.borrow().version(&at, "") });
        drop(contents);
        if empty {
            self.views.borrow_mut().remove(&at);
            self.failed.borrow_mut().remove(&at);
        }
        if changed {
            self.sync_tray(cx);
        }
        self.attach_tray(&at, window, cx);
    }

    pub(in crate::plugins) fn attach_tray_cards(&self, window: &mut Window, cx: &mut App) {
        let ready: Vec<_> = self.tray_contents.borrow().0.iter()
            .filter(|(_, slot)| slot.saved.is_some()).map(|(at, _)| at.clone()).collect();
        for at in ready {
            self.attach_tray(&at, window, cx);
        }
    }

    fn attach_tray(&self, at: &At, window: &mut Window, cx: &mut App) {
        if !self.active(at) { return; }
        self.in_window(at, window, cx, |window, cx| {
            let saved = self.tray_contents.borrow_mut().0.get_mut(at).and_then(|slot| slot.saved.take());
            let Some(Saved { owner, result, version }) = saved else { return };
            if version != self.refresh.borrow().version(at, "") { return; }
            let Some(kernel) = self.kernel() else { return };
            let Some(now) = matching_install(&kernel, at, &owner) else { return };
            if now.since != owner.since || !self.tray_accepts(at, &now, cx) { return; }
            self.failed.borrow_mut().remove(at);
            let valid = result.is_ok();
            let tree = result.unwrap_or_else(|issue| Box::new(self.failed_tree(at, issue)));
            self.install(at, *tree, window, cx, |source| {
                self.refresh.borrow_mut().installed_rows(at, source, valid.then_some(owner));
            });
        });
    }

    pub(super) fn tray_body(&self, plugin: &str, window: &Window, cx: &App) -> Option<At> {
        if self.tray_window.get() != Some(window.window_handle()) { return None; }
        let tray = self.tray_card.borrow();
        let (live, _, shown) = tray.as_ref()?.read(cx).card_selection(cx)?;
        if live != window.window_handle() || !shown.iter().any(|id| id == plugin) { return None; }
        let contents = self.tray_contents.borrow();
        let (at, slot) = contents.0.iter().find(|(at, _)| &*at.plugin == plugin)?;
        (self.active(at) && !slot.empty && slot.installed(self.kernel()?.as_ref())).then(|| at.clone())
    }
}
