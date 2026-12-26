use std::sync::Arc;

use app_shell_core::{
    open::session::OpenedBy,
    tray::{Deed, IslandNow, IslandStep, icon_shown},
};
use app_shell_settings::{AtLogin, LoginItem, PLUGIN_SETTINGS, Target};
use futures::channel::mpsc::UnboundedSender;
use gpui::{App, AsyncApp};

use super::{Event, Front};
use crate::tastes;

impl Front {
    pub(super) fn apply_tray_settings(&self, cx: &mut AsyncApp) {
        let settings = self.tastes.tray();
        let shown = icon_shown(settings.visible, self.shown.get() != IslandNow::Off);
        if let Some(Err(error)) = self.tray.borrow_mut().as_mut().map(|tray| tray.set_visible(shown)) {
            log::warn!("the tray icon visibility did not change: {error}");
        }
        cx.update(|cx| {
            self.tray_card.update(cx, |card, cx| {
                card.set_settings(settings, cx);
                if shown {
                    card.warm(cx);
                } else {
                    card.close(cx);
                }
            });
        });
    }

    pub(super) fn tray_deed(&self, deed: Deed, cx: &mut AsyncApp) {
        match deed {
            Deed::Island(step) => self.step(step, cx),
            Deed::Update(version) if self.updates.is_some() => self.pick_update(Some(version)),
            Deed::Settings | Deed::Update(_) => cx.update(|cx| self.settings.show(Target::Overview, cx)),
            Deed::PluginSettings => cx.update(|cx| self.settings.show(Target::Page(PLUGIN_SETTINGS), cx)),
            Deed::Page { key } => {
                self.step(IslandStep::Show { focused: false }, cx);
                drop(self.island.update(cx, |island, window, cx| island.open_at(Some(&key), OpenedBy::Click, window, cx)));
            }
            Deed::Command { plugin, id } | Deed::Feature { plugin, id, .. } => {
                if let Some(engine) = self.engine.get() {
                    engine.press(&plugin, &id);
                }
            }
            Deed::TurnOnFeature { plugin, .. } => cx.update(|cx| self.settings.show(Target::Plugin(plugin), cx)),
            Deed::Quiet(on) => {
                let mut settings = self.tastes.island();
                settings.scenes.quiet_in_fullscreen = on;
                drop(self.island.update(cx, |island, _, cx| island.set_settings(settings.clone(), cx)));
                cx.update(|cx| self.tray_card.update(cx, |card, cx| card.update_state(|state| state.quiet = Some(on), cx)));
                let (kept, shown, events) = (self.tastes.kept(), self.settings.clone(), self.events.clone());
                cx.spawn(async move |cx| {
                    let work = cx.background_executor().spawn(async move { kept.replace(tastes::ISLAND, &settings) });
                    if let Err(error) = work.await {
                        log::warn!("game mode was not kept: {error}");
                        drop(events.unbounded_send(Event::Tastes));
                    }
                    cx.update(|cx| shown.reload(cx));
                })
                .detach();
            }
            Deed::StartWithSystem(on) => {
                let Some(item) = self.login.clone() else { return };
                let events = self.events.clone();
                cx.background_executor()
                    .spawn(async move {
                        if let Err(error) = item.set(on) {
                            log::warn!("opening at login was not changed: {error}");
                        }
                        let now = item.now().map(|at| at == AtLogin::On);
                        drop(events.unbounded_send(Event::Autostart(now)));
                    })
                    .detach();
            }
            Deed::Retry { .. } | Deed::Switch { .. } | Deed::Restart | Deed::Quit => {}
        }
    }

    pub(super) fn tray_menu(&self, cx: &mut AsyncApp) {
        self.list_in_tray();
        let pop_up = self.island.update(cx, |_, window, _| self.tray.borrow().as_ref().and_then(|tray| tray.pop_up(window)));
        match pop_up {
            Ok(Some(pop_up)) => drop(pop_up()),
            _ => log::warn!("the tray menu has no window to open from"),
        }
    }

    pub(super) fn login_told(&self, on: Option<bool>, cx: &mut App) {
        let known = self.tray_card.read(cx).state().starts_with_system;
        self.tray_card.update(cx, |card, cx| card.update_state(|state| state.starts_with_system = on, cx));
        if known.is_some() && known != on {
            self.settings.reload(cx);
        }
    }
}

pub(super) fn ask_login(login: Option<&Arc<dyn LoginItem>>, events: &UnboundedSender<Event>, cx: &AsyncApp) {
    let Some(item) = login.cloned() else { return };
    let events = events.clone();
    let ask = async move { drop(events.unbounded_send(Event::Autostart(item.now().map(|now| now == AtLogin::On)))) };
    cx.background_executor().spawn(ask).detach();
}
