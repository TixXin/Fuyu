mod login;
mod quiet;

#[cfg(test)]
mod eligibility;

use app_kit::badge::Keys;
use app_shell_core::{
    open::session::OpenedBy,
    tray::{Deed, IslandNow, IslandStep, icon_shown},
};
use app_shell_native::Pixels;
use app_shell_settings::{PLUGIN_SETTINGS, REMINDER_MODE, ReminderMode, Target, Updater, island_keys};
use app_shell_ui::{Island, board::welcome::Action, tray::Feature};
use gpui::{AsyncApp, Context, Window};

use super::{Engine, Event, Front, Updated, Updates};
use crate::{greeting, words::Lang};
pub(super) use login::Login;
pub use login::LoginEvent;
pub(super) use quiet::Quiet;
pub use quiet::IslandRead;

pub(super) const OFF: &str = "island_off";
const GUIDE: &str = "guide";
const BACKGROUND: &str = "background";

fn island_on(off: bool, shown: IslandNow, attached: bool) -> bool {
    !off && (shown.is_shown() || attached)
}

pub(super) fn ask_quit(event: &Event, settings: &crate::settings::Settings, cx: &mut AsyncApp) -> bool {
    let quit = match event {
        Event::TrayDeed(Deed::Quit) => true,
        Event::Tray(super::TrayTold::Picked(id)) => matches!(super::MenuPick::read(id), Some(super::MenuPick::Quit)),
        _ => false,
    };
    if quit {
        cx.update(|cx| settings.ask_quit(cx));
    }
    quit
}

impl Front {
    pub(super) fn list_in_tray(&self) {
        let kernel = self.engine.get().map(Engine::kernel);
        let update = self.updates.as_ref().map(Updates::state);
        if let Some(Err(error)) = self.tray.borrow_mut().as_mut().map(|tray| tray.set(kernel.as_deref(), self.shown.get(), update.as_ref())) {
            log::warn!("the tray menu stays as it was: {error}");
        }
    }

    pub(super) fn pick_update(&self, version: Option<String>) {
        if let Some(updates) = &self.updates {
            updates.pick(version);
        }
    }

    fn update_reminder_mode(&self) -> ReminderMode {
        let saved = self.settings.kept().get::<String>(REMINDER_MODE).ok().flatten();
        ReminderMode::parse(saved.as_deref())
    }

    pub(super) fn sync_update_ui(&self, cx: &mut AsyncApp) {
        let lang = self.lang.get();
        let mode = self.update_reminder_mode();
        let news = self.updates.as_ref().map(Updater::news);
        let cue = (mode != ReminderMode::Manual)
            .then(|| news.as_ref().and_then(|news| greeting::update_cue(news, lang)))
            .flatten();
        let hovers: Vec<_> = (mode != ReminderMode::Manual)
            .then(|| news.as_ref().and_then(|news| greeting::update_hover(news, lang)))
            .flatten()
            .into_iter()
            .collect();
        drop(self.island().update(cx, |island, window, cx| {
            island.set_update_cue(cue, window, cx);
            island.set_host_hovers(hovers, cx);
        }));
    }

    pub(super) fn sync_update_lang(&self, lang: Lang, cx: &mut AsyncApp) {
        if let Some(updates) = &self.updates {
            updates.speak(lang == Lang::Zh);
        }
        self.sync_update_ui(cx);
    }

    pub(super) fn updated(&self, said: Updated, cx: &mut AsyncApp) {
        if said == Updated::Leaving {
            return self.hear(Event::TrayDeed(Deed::Quit), cx);
        }
        let waiting = self.updates.as_ref().and_then(Updates::waiting).map(Into::into);
        cx.update(|cx| {
            self.tray_card.update(cx, |card, cx| card.update_state(|state| state.update = waiting, cx));
            self.settings.reload(cx);
        });
        self.list_in_tray();
        self.sync_update_ui(cx);
        let lang = self.lang.get();
        let quieted = match &said {
            Updated::Ready(version) | Updated::Portable(version) => {
                self.update_reminder_mode() != ReminderMode::Full
                    || self.updates.as_ref().is_some_and(|updates| updates.is_quieted(version))
            }
            _ => false,
        };
        if quieted {
            return;
        }
        let summary = self.updates.as_ref().map(|u| u.summary_line(lang == Lang::Zh)).unwrap_or_default();
        let now = app_system_base::clock::wall_ms() as f64;
        if let Some(notice) = greeting::about_update(&said, &summary, lang, now) {
            drop(self.island().update(cx, |island, window, cx| log::info!("about an update: {:?}", island.notify_user(notice, window, cx))));
        }
    }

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
            if now == IslandNow::Hidden {
                cx.update(|cx| self.plugins.refresh_tray_visits(self.island_on(), cx));
            }
            return;
        }
        drop(self.island().update(cx, |island, window, cx| self.turn_in_window(before, now, island, window, cx)));
        self.visibility_changed(now, cx);
    }

    fn turn_in_window(&self, before: IslandNow, now: IslandNow, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        log::info!(target: "app_island_visibility", "state {before:?} -> {now:?} off={}", self.off.get());
        if !now.is_shown() {
            island.fold(window, cx);
        }
        if before.is_shown() != now.is_shown() {
            island.temporary(now.is_shown() && self.off.get(), window, cx);
            island.show(now.is_shown(), window, cx);
        }
        if now == IslandNow::Behind {
            island.go_behind(&self.layer_keys(), window, cx);
        } else {
            island.come_front(window, cx);
        }
    }

    fn visibility_changed(&self, now: IslandNow, cx: &mut AsyncApp) {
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
            (island_keys::LOCK, IslandNow::Shown | IslandNow::Behind) => {
                drop(self.island().update(cx, |island, window, cx| island.toggle_lock(window, cx)));
            }
            (island_keys::LAYER, IslandNow::Shown) => self.turn_to(IslandNow::Behind, cx),
            (island_keys::LAYER, IslandNow::Behind) => self.turn_to(IslandNow::Shown, cx),
            _ => {}
        }
    }

    fn island_on(&self) -> bool {
        island_on(self.off.get(), self.shown.get(), self.windows.attached())
    }

    pub(super) fn apply_tray_settings(&self, cx: &mut AsyncApp) {
        let settings = self.tastes.tray();
        let island_on = self.island_on();
        let shown = icon_shown(settings.visible, island_on);
        if let Some(Err(error)) = self.tray.borrow_mut().as_mut().map(|tray| tray.set_visible(shown)) {
            log::warn!("the tray icon visibility did not change: {error}");
        }
        cx.update(|cx| {
            self.tray_card.update(cx, |card, cx| {
                if !shown {
                    self.login.close(card, cx);
                    card.close(cx);
                }
                self.login.layout(settings.style, card, cx);
                card.set_settings(settings, cx);
            });
            self.plugins.refresh_tray_visits(island_on, cx);
        });
    }

    fn tray_page(&self, deed: &Deed, cx: &mut AsyncApp) {
        if self.leaving.get() {
            return;
        }
        let mut changed = false;
        drop(self.island().update(cx, |island, window, cx| {
            self.plugins.open_tray_page(deed, self.island_on(), island, window, cx, |island, window, cx| {
                let before = self.shown.replace(IslandNow::Shown);
                if before != IslandNow::Shown {
                    changed = true;
                    self.turn_in_window(before, IslandNow::Shown, island, window, cx);
                }
            })
        }));
        if changed {
            self.visibility_changed(IslandNow::Shown, cx);
        }
    }

    pub(super) fn tray_deed(&self, deed: Deed, cx: &mut AsyncApp) {
        match deed {
            Deed::Island(step) => self.step(step, cx),
            Deed::Update(version) if self.updates.is_some() => self.pick_update(Some(version)),
            Deed::Settings | Deed::Update(_) => cx.update(|cx| self.settings.show(Target::Overview, cx)),
            Deed::PluginSettings => cx.update(|cx| self.settings.show(Target::Page(PLUGIN_SETTINGS), cx)),
            Deed::BoundPage { .. } => self.tray_page(&deed, cx),
            Deed::Page { .. } => {}
            Deed::Feature { plugin, id, .. } if plugin.is_empty() => match id.as_str() {
                GUIDE => self.guide(Action::Guide, cx),
                BACKGROUND if self.off.get() => self.step(IslandStep::Show { focused: true }, cx),
                BACKGROUND => self.step(IslandStep::TurnOff, cx),
                _ => {}
            },
            Deed::Command { plugin, id } if plugin == island_keys::OWNER => self.island_key(&id, cx),
            Deed::Command { plugin, id } | Deed::Feature { plugin, id, .. } => {
                if let Some(engine) = self.engine.get() {
                    engine.press(&plugin, &id);
                }
            }
            Deed::TurnOnFeature { plugin, .. } => cx.update(|cx| self.settings.show(Target::Plugin(plugin), cx)),
            Deed::Quiet(on) => self.quiet.save(on, self.settings.desk(), self.events.clone(), cx),
            Deed::StartWithSystem(_) => cx.update(|cx| self.tray_card.update(cx, |card, cx| self.login.refresh(card, cx))),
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

    pub(super) fn tray_clicked(&self, icon: Pixels, cx: &mut AsyncApp) {
        if self.leaving.get() {
            return;
        }
        cx.update(|cx| self.tray_card.update(cx, |card, cx| {
            self.login.close(card, cx);
            card.clicked(icon, cx);
            if card.is_open(cx) {
                self.login.refresh(card, cx);
            }
        }));
    }
}
