use std::sync::Arc;

use app_kit::badge::Keys;
use app_shell_core::{
    open::session::OpenedBy,
    tray::{Deed, IslandNow, IslandStep, icon_shown},
};
use app_shell_settings::{AtLogin, LoginItem, PLUGIN_SETTINGS, Target, island_keys};
use app_shell_ui::{board::welcome::Action, tray::Feature};
use futures::channel::mpsc::UnboundedSender;
use gpui::{App, AsyncApp};

use super::{Event, Front};
use crate::{tastes, words::Lang};

pub(super) const OFF: &str = "island_off";
const GUIDE: &str = "guide";
const BACKGROUND: &str = "background";

impl Front {
    pub(super) fn tray_actions(&self, cx: &mut AsyncApp) {
        let zh = self.lang.get() == Lang::Zh;
        let feature = |id: &'static str, icon: &'static str, cn: &'static str, en: &'static str| Feature {
            plugin: Default::default(),
            id: id.into(),
            name: if zh { cn } else { en }.into(),
            icon: icon.into(),
            shortcut: Default::default(),
            on: true,
            settings: Default::default(),
            choices: Vec::new(),
        };
        let mode = if self.off.get() {
            feature(BACKGROUND, "eye", "临时唤出", "Peek")
        } else {
            feature(BACKGROUND, "eye-off", "关闭岛", "Turn off")
        };
        let guide = feature(GUIDE, "house", "引导", "Guide");
        cx.update(|cx| self.tray_card.update(cx, |card, cx| {
            card.update_state(|state| {
                state.island = self.shown.get();
                state.features.retain(|item| !item.plugin.is_empty());
                state.features.splice(0..0, [mode, guide]);
            }, cx);
        }));
    }

    pub(super) fn island_off(&self, off: bool, cx: &mut AsyncApp) {
        self.off.set(off);
        drop(self.island().update(cx, |island, window, cx| island.temporary(false, window, cx)));
        let now = IslandNow::at_start(off);
        if self.shown.get() == now {
            self.apply_tray_settings(cx);
        } else {
            self.turn_to(now, cx);
        }
        self.tray_actions(cx);
    }

    pub(super) fn read_off(&self, cx: &mut AsyncApp) {
        let off = self.tastes.kept().get::<bool>(OFF).ok().flatten().unwrap_or(false);
        if off != self.off.get() {
            self.island_off(off, cx);
        }
    }

    fn unfold(&self, cx: &mut AsyncApp) {
        drop(self.island().update(cx, |island, window, cx| island.unfold(OpenedBy::Click, window, cx)));
    }

    fn save_off(&self, off: bool, cx: &mut AsyncApp) {
        if self.saving_off.replace(true) {
            return;
        }
        let (kept, events) = (self.tastes.kept(), self.events.clone());
        cx.background_executor().spawn(async move {
            let result = kept.set(OFF, &off).map(|()| off);
            drop(events.unbounded_send(Event::IslandOff(result)));
        }).detach();
    }

    pub(super) fn step(&self, step: IslandStep, cx: &mut AsyncApp) {
        match step {
            IslandStep::TurnOff => return self.save_off(true, cx),
            IslandStep::TurnOn => return self.save_off(false, cx),
            IslandStep::Hide if self.off.get() => return self.turn_to(IslandNow::Off, cx),
            _ => self.turn_to(step.leads_to(), cx),
        }
        if step == (IslandStep::Show { focused: true }) {
            self.unfold(cx);
        }
    }

    pub(super) fn turn_to(&self, now: IslandNow, cx: &mut AsyncApp) {
        let before = self.shown.replace(now);
        if before == now {
            return;
        }
        log::info!(target: "app_island_visibility", "state {before:?} -> {now:?} off={}", self.off.get());
        let keys = if now == IslandNow::Behind { self.layer_keys() } else { String::new() };
        drop(self.island().update(cx, |island, window, cx| {
            if !now.is_shown() {
                island.fold(window, cx);
            }
            if before.is_shown() != now.is_shown() {
                island.temporary(now.is_shown() && self.off.get(), window, cx);
                island.show(now.is_shown(), window, cx);
            }
            if now == IslandNow::Behind {
                island.go_behind(&keys, window, cx);
            } else {
                island.come_front(window, cx);
            }
        }));
        self.list_in_tray();
        cx.update(|cx| self.tray_card.update(cx, |card, cx| card.update_state(|state| state.island = now, cx)));
        self.apply_tray_settings(cx);
    }

    fn layer_keys(&self) -> String {
        let commands = self.engine.get().map(|engine| engine.kernel().commands()).unwrap_or_default();
        let key = commands.into_iter().find(|listed| *listed.plugin == *island_keys::OWNER && listed.command.id == island_keys::LAYER).and_then(|listed| listed.key);
        Keys::system_wide(&key.unwrap_or_default()).shown().to_string()
    }

    pub(super) fn island_key(&self, command: &str, cx: &mut AsyncApp) {
        let now = self.shown.get();
        match (command, now) {
            (island_keys::OPEN, _) => {
                self.step(IslandStep::Show { focused: false }, cx);
                drop(self.island().update(cx, |island, window, cx| island.open_key_pressed(now != IslandNow::Shown, window, cx)));
            }
            (island_keys::LAYER, IslandNow::Shown) => self.turn_to(IslandNow::Behind, cx),
            (island_keys::LAYER, IslandNow::Behind) => self.turn_to(IslandNow::Shown, cx),
            _ => {}
        }
    }

    pub(super) fn apply_tray_settings(&self, cx: &mut AsyncApp) {
        let settings = self.tastes.tray();
        let shown = icon_shown(settings.visible, !self.off.get() && (self.shown.get().is_shown() || self.windows.attached()));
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
                drop(self.island().update(cx, |island, window, cx| island.open_at(Some(&key), OpenedBy::Click, window, cx)));
            }
            Deed::Feature { plugin, id, .. } if plugin.is_empty() => match id.as_str() {
                GUIDE => self.guide(Action::Guide, cx),
                BACKGROUND if self.off.get() => self.step(IslandStep::Show { focused: true }, cx),
                BACKGROUND => self.step(IslandStep::TurnOff, cx),
                _ => {}
            },
            Deed::Command { plugin, id } | Deed::Feature { plugin, id, .. } => {
                if let Some(engine) = self.engine.get() {
                    engine.press(&plugin, &id);
                }
            }
            Deed::TurnOnFeature { plugin, .. } => cx.update(|cx| self.settings.show(Target::Plugin(plugin), cx)),
            Deed::Quiet(on) => {
                let mut settings = self.tastes.island();
                settings.scenes.quiet_in_fullscreen = on;
                drop(self.island().update(cx, |island, _, cx| island.set_settings(settings.clone(), cx)));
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
        let pop_up = self.island().update(cx, |_, window, _| self.tray.borrow().as_ref().and_then(|tray| tray.pop_up(window)));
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
