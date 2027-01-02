use app_kernel::{Kernel, Plugin, PluginRecord, Status, SwitchSnapshot};
use app_shell_core::{
    open::session::OpenedBy,
    pages::layout::{Dock, PageLayout, arrange},
    tray::{Command as TrayCommand, Deed as TrayDeed, PageBinding, listed},
};
use app_shell_ui::{
    Island, PageEntry, Standing,
    tray::{Card, Page as TrayPage, TrayCard, TrayHost},
};
use fuyu_api::Point;
use gpui::{AnyElement, App, Context, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Window, div};

use super::{
    bridge::{At, Bridge, Msg},
    home::HOME,
    pages::standing,
};

mod empty;
mod retry;
mod visit;

pub(super) use empty::Contents;
use retry::TrayRetry;

fn binding(entry: &PageEntry, plugins: &[Plugin], previous: &[TrayPage]) -> Option<PageBinding> {
    let old = previous.iter().find(|page| page.key == entry.key).and_then(|page| page.binding.as_ref());
    if entry.key == HOME && entry.plugin.is_empty() {
        return Some(old.filter(|id| id.is_home()).cloned().unwrap_or_else(PageBinding::home));
    }
    let plugin = plugins.iter().find(|plugin| plugin.id.as_ref() == entry.plugin.as_str())?;
    let owner = plugin.manifest.as_ref()?;
    Some(old.filter(|id| id.belongs_to(owner)).cloned().unwrap_or_else(|| PageBinding::plugin(owner)))
}

fn current_plugin_page(kernel: &Kernel, plugins: &[Plugin], entry: &PageEntry, binding: &PageBinding) -> bool {
    bound_install(kernel, plugins, entry, binding).is_some()
}

fn bound_install(kernel: &Kernel, plugins: &[Plugin], entry: &PageEntry, binding: &PageBinding) -> Option<app_kernel::PluginState> {
    let plugin = entry.plugin.as_str();
    let found = plugins.iter().find(|one| one.id.as_ref() == plugin)?;
    let owner = found.manifest.as_ref()?;
    let (prefix, id) = entry.key.split_once('#')?;
    if !binding.belongs_to(owner) || prefix != plugin
        || !owner.points.iter().any(|point| point.kind == Point::IslandPage && point.id == id)
    {
        return None;
    }
    let PluginRecord::Installed(now) = kernel.plugin_states().remove(plugin)? else { return None };
    (now.saved_on() && !now.paused && !now.update_pending
        && now.matches_manifest(owner) == Some(true)
        && now.status.as_ref().and_then(standing).is_some()).then_some(now)
}

impl Bridge {
    pub fn set_tray(&self, card: Entity<TrayCard>, cx: &mut App) {
        let id = card.entity_id();
        let bridge = self.me.clone();
        card.update(cx, |card, _| card.on_card_selection(move |selected, cx| {
            if let Some(bridge) = bridge.upgrade()
                && bridge.tray_card.borrow().as_ref().is_some_and(|tray| tray.entity_id() == id)
            {
                bridge.tray_selection_changed(selected, cx);
            }
        }));
        if self.tray_card.borrow().as_ref().is_some_and(|old| old.entity_id() != id) {
            self.reset_tray(cx);
        }
        *self.tray_card.borrow_mut() = Some(card);
        self.sync_tray(cx);
    }

    pub fn set_tray_layout(&self, layout: PageLayout, cx: &mut App) {
        *self.tray_layout.borrow_mut() = layout.cleaned();
        self.sync_wings(cx);
        self.sync_tray(cx);
    }

    pub fn on_tray_deed(&self, take: impl Fn(TrayDeed, &mut App) + 'static) {
        *self.tray_deed.borrow_mut() = Some(Box::new(take));
    }

    pub fn on_tray_menu(&self, open: impl Fn(&mut App) + 'static) {
        *self.tray_menu.borrow_mut() = Some(Box::new(open));
    }

    pub(crate) fn open_tray_page(
        &self,
        deed: &TrayDeed,
        island_on: bool,
        island: &mut Island,
        window: &mut Window,
        cx: &mut Context<Island>,
        show: impl FnOnce(&mut Island, &mut Window, &mut Context<Island>),
    ) -> Option<Dock> {
        let TrayDeed::BoundPage { key, binding } = deed else { return None };
        let tray = self.tray_card.borrow().clone()?;
        if !tray.read(cx).offers_page(key, binding, island_on) {
            return None;
        }
        let dock = {
            let layout = self.tray_layout.borrow();
            if layout.is_hidden(key) {
                return None;
            }
            layout.dock(key, self.wing_sides())
        };
        let kernel = self.kernel()?;
        let paired = kernel.plugins_with_switches();
        self.retries.borrow_mut().sync(&paired, self.locale());
        let plugins: Vec<_> = paired.iter().map(|(plugin, _)| plugin.clone()).collect();
        let mut pages: Vec<_> = paired
            .iter()
            .flat_map(|(plugin, target)| self.entries_for(plugin, target))
            .collect();
        if self.board().is_some() {
            pages.push(self.home_entry());
        }
        let entry = pages.iter().find(|entry| entry.key.as_str() == key)?;
        if key == HOME {
            if !entry.plugin.is_empty() || !binding.is_home() {
                return None;
            }
        } else if !current_plugin_page(&kernel, &plugins, entry, binding) {
            return None;
        }
        if dock != Dock::Top {
            return self.open_tray_wing(dock, entry, binding, island_on, cx).then_some(dock);
        }
        island.set_pages(pages, cx);
        show(island, window, cx);
        island.open_at(Some(key), OpenedBy::Click, window, cx);
        Some(Dock::Top)
    }

    fn tray_cards(&self, plugins: &[(Plugin, SwitchSnapshot)], cx: &mut App) -> Vec<(Card, Option<TrayRetry>)> {
        let locale = self.locale();
        let mut cards = Vec::new();
        let mut contents = Contents::default();
        for (plugin, target) in plugins {
            let (Some(standing), Some(manifest)) = (standing(&plugin.status), &plugin.manifest) else { continue };
            let Some(point) = manifest.points.iter().find(|point| point.kind == Point::Tray) else { continue };
            let replaced = matches!(plugin.status, Status::Updating | Status::Starting);
            let at = At::new(&plugin.id, Point::Tray, &point.id);
            let empty = contents.offer(self, &at, plugin, target, manifest, point);
            let drawn = self.views.borrow().contains_key(&at);
            let from: SharedString = manifest.title.get(locale).to_owned().into();
            let title = point.title.get(locale);
            let title = if title.is_empty() { from.clone() } else { title.to_owned().into() };
            let card = Card {
                plugin: plugin.id.to_string().into(),
                from,
                title,
                standing: if replaced && drawn { Standing::Ready } else { standing },
                empty,
            };
            cards.push((card, TrayRetry::new(plugin, &point.id, target)));
        }
        self.replace_tray_contents(contents, cx);
        cards
    }

    fn tray_pages(
        &self,
        paired: &[(Plugin, SwitchSnapshot)],
        plugins: &[Plugin],
        previous: &[TrayPage],
    ) -> Vec<TrayPage> {
        let mut entries: Vec<PageEntry> = paired
            .iter()
            .flat_map(|(plugin, target)| self.entries_for(plugin, target))
            .collect();
        if self.board().is_some() {
            entries.insert(0, self.home_entry());
        }
        let layout = self.tray_layout.borrow();
        let keys: Vec<&str> = entries.iter().map(|entry| entry.key.as_ref()).collect();
        arrange(&keys, &layout.order)
            .into_iter()
            .filter(|key| !layout.is_hidden(key))
            .filter_map(|key| {
                let entry = entries.iter().find(|entry| entry.key.as_ref() == key.as_str())?;
                let binding = binding(entry, plugins, previous)?;
                let name = layout.name(&key).map_or_else(|| entry.title.clone(), |name| name.to_owned().into());
                let icon = layout.icon(&key).filter(|icon| app_kit::has_icon(icon))
                    .map_or_else(|| entry.icon.clone(), |icon| app_kit::icon::IconSource::Name(icon.to_owned().into()));
                Some(TrayPage { key: entry.key.clone(), binding: Some(binding), name, icon })
            })
            .collect()
    }

    fn tray_commands(&self, kernel: &Kernel) -> Vec<TrayCommand> {
        let locale = self.locale();
        let wanted = kernel.commands().into_iter().filter(|listed| listed.command.in_tray);
        let named = wanted.map(|one| TrayCommand {
            plugin: one.plugin.to_string(),
            id: one.command.id,
            name: one.command.title.get(locale).to_owned(),
        });
        listed(named)
    }

    pub(super) fn sync_tray(&self, cx: &mut App) {
        let (Some(kernel), Some(tray)) = (self.kernel(), self.tray_card.borrow().clone()) else { return };
        let paired = kernel.plugins_with_switches();
        self.retries.borrow_mut().sync(&paired, self.locale());
        let cards = self.tray_cards(&paired, cx);
        let plugins: Vec<_> = paired.iter().map(|(plugin, _)| plugin.clone()).collect();
        let pages = self.tray_pages(&paired, &plugins, &tray.read(cx).state().pages);
        let commands = self.tray_commands(&kernel);
        let deliver = self.tray_retry(tray.entity_id());
        tray.update(cx, |card, cx| {
            card.update_with_retries(
                cards,
                deliver,
                |state| {
                    state.pages = pages;
                    state.commands = commands;
                },
                cx,
            );
        });
        self.tray_cards_now(cx);
    }
}

impl TrayHost for Bridge {
    fn deed(&self, deed: TrayDeed, cx: &mut App) {
        if matches!(deed, TrayDeed::Page { .. } | TrayDeed::Retry { .. }) {
            return;
        }
        if let Some(take) = self.tray_deed.borrow().as_ref() {
            take(deed, cx);
        }
    }

    fn card(&self, plugin: &str, window: &mut Window, cx: &mut App) -> AnyElement {
        let at = self.tray_body(plugin, window, cx);
        let failure = self.failures.borrow().get(plugin).cloned();
        let inside = at.as_ref().and_then(|at| self.element(at));
        let toasts = inside.as_ref().and_then(|view| view.read(cx).toasts());
        div()
            .id(SharedString::from(format!("plugin-tray-card {plugin}")))
            .relative()
            .w_full()
            .children(failure)
            .children(inside)
            .children(toasts)
            .into_any_element()
    }

    fn cards_seen(&self, _: &[SharedString], _: &mut App) {
        drop(self.inbox.unbounded_send(Msg::TrayCards));
    }

    fn menu_wanted(&self, cx: &mut App) {
        if let Some(open) = self.tray_menu.borrow().as_ref() {
            open(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use app_shell_core::wing::WingSettings;
    use app_shell_ui::Room;
    use gpui::{AppContext, TestAppContext};

    use super::*;
    use crate::offer::fake;

    #[gpui::test]
    fn a_wing_that_cannot_take_the_request_does_not_open_the_island(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let world = {
            let _inside = runtime.enter();
            fake::World::new()
        };
        let (bridge, _) = Bridge::new(true);
        bridge.kernel.replace(Some(world.kernel.clone()));
        let saves = Rc::new(Cell::new(0));
        let writes = saves.clone();
        bridge.keeps_wings(move |_, _| writes.set(writes.get() + 1), |_| {}, |_, _, _, _| {});
        cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
        let host = bridge.clone();
        let window = cx.add_window(move |_, _| {
            Island::new(host, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
        });
        window.update(cx, |island, window, cx| {
            bridge.begin_home(|_| {}, island, window, cx);
            let mut layout = PageLayout::default();
            layout.set_dock(HOME, Dock::Right);
            bridge.set_tray_layout(layout, cx);
            let mut settings = WingSettings::default();
            settings.right.on = true;
            bridge.set_wings(settings.clone(), cx);
            let tray = cx.new(|cx| TrayCard::headless(bridge.clone(), Vec::new(), (0, 0), cx));
            bridge.set_tray(tray.clone(), cx);
            let deed = tray.read(cx).state().pages[0].deed();
            let wing = bridge.wings.all().pop().unwrap();
            assert!(wing.read(cx).has(HOME));
            let mut reject = |cx: &mut Context<Island>| {
                assert!(!wing.read(cx).has(HOME));
                let result = bridge.open_tray_page(&deed, true, island, window, cx, |_, _, _| panic!("unexpected show"));
                assert_eq!(result, None);
                assert!(!wing.read(cx).is_open());
                assert!(!island.is_open() && island.active_page().is_none());
            };
            wing.update(cx, |wing, cx| wing.set_hidden(true, cx));
            reject(cx);
            wing.update(cx, |wing, cx| {
                wing.set_hidden(false, cx);
                wing.set_settings(settings.clone(), false, cx);
            });
            reject(cx);
            wing.update(cx, |wing, cx| {
                wing.set_settings(settings, true, cx);
                wing.set_pages(Vec::new(), Vec::new(), cx);
            });
            reject(cx);
            bridge.tray_card.take();
            bridge.set_wings(WingSettings::default(), cx);
        }).unwrap();
        cx.run_until_parked();
        assert_eq!(saves.get(), 0);
        runtime.block_on(world.kernel.close());
    }
}
