use std::collections::HashSet;

use app_kernel::{Kernel, Plugin, Status};
use app_shell_core::{
    pages::layout::{PageLayout, arrange},
    tray::{Command as TrayCommand, Deed as TrayDeed, listed},
};
use app_shell_ui::{
    PageEntry, Standing,
    tray::{Card, Page as TrayPage, TrayCard, TrayHost},
};
use fuyu_api::Point;
use gpui::{AnyElement, App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Window, div};

use super::{
    bridge::{At, Bridge, Msg},
    pages::standing,
};

impl Bridge {
    pub fn set_tray(&self, card: Entity<TrayCard>, cx: &mut App) {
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

    fn tray_at(&self, plugin: &str) -> Option<At> {
        let plugins = self.kernel()?.plugins();
        let found = plugins.iter().find(|one| *one.id == *plugin && !matches!(one.status, Status::Off { .. }))?;
        let point = found.manifest.as_ref()?.points.iter().find(|point| point.kind == Point::Tray)?;
        Some(At::new(plugin, Point::Tray, &point.id))
    }

    fn tray_cards(&self, plugins: &[Plugin]) -> Vec<Card> {
        let locale = self.locale();
        let mut cards = Vec::new();
        for plugin in plugins {
            let (Some(standing), Some(manifest)) = (standing(&plugin.status), &plugin.manifest) else { continue };
            let Some(point) = manifest.points.iter().find(|point| point.kind == Point::Tray) else { continue };
            let replaced = matches!(plugin.status, Status::Updating | Status::Starting);
            let drawn = self.views.borrow().contains_key(&At::new(&plugin.id, Point::Tray, &point.id));
            let from: SharedString = manifest.title.get(locale).to_owned().into();
            let title = point.title.get(locale);
            let title = if title.is_empty() { from.clone() } else { title.to_owned().into() };
            cards.push(Card {
                plugin: plugin.id.to_string().into(),
                from,
                title,
                standing: if replaced && drawn { Standing::Ready } else { standing },
                empty: false,
            });
        }
        cards
    }

    fn tray_pages(&self, kernel: &Kernel, plugins: &[Plugin]) -> Vec<TrayPage> {
        let mut entries: Vec<PageEntry> = plugins.iter().flat_map(|plugin| self.entries(kernel, plugin)).collect();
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
                let name = layout.name(&key).map_or_else(|| entry.title.clone(), |name| name.to_owned().into());
                let icon = layout.icon(&key).filter(|icon| app_kit::has_icon(icon))
                    .map_or_else(|| entry.icon.clone(), |icon| app_kit::icon::IconSource::Name(icon.to_owned().into()));
                Some(TrayPage { key: entry.key.clone(), name, icon })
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
        let plugins = kernel.plugins();
        let cards = self.tray_cards(&plugins);
        let pages = self.tray_pages(&kernel, &plugins);
        let commands = self.tray_commands(&kernel);
        tray.update(cx, |card, cx| {
            card.update_state(
                |state| {
                    state.cards = cards;
                    state.pages = pages;
                    state.commands = commands;
                },
                cx,
            );
        });
    }

    pub(super) fn tray_cards_now(&self, plugins: &[SharedString], cx: &mut App) {
        let now: HashSet<At> = plugins.iter().filter_map(|plugin| self.tray_at(plugin)).collect();
        let before: HashSet<At> = self.shown.borrow().iter().filter(|at| at.surface.point == Point::Tray).cloned().collect();
        for gone in before.difference(&now) {
            self.surface_seen(gone, false, cx);
        }
        for come in now.difference(&before) {
            self.surface_seen(come, true, cx);
        }
    }
}

impl TrayHost for Bridge {
    fn deed(&self, deed: TrayDeed, cx: &mut App) {
        if let TrayDeed::Retry { plugin } = &deed {
            self.retry(plugin.clone(), cx);
        }
        if let Some(take) = self.tray_deed.borrow().as_ref() {
            take(deed, cx);
        }
    }

    fn card(&self, plugin: &str, window: &mut Window, cx: &mut App) -> AnyElement {
        self.tray_window.set(Some(window.window_handle()));
        let at = self.tray_at(plugin);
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

    fn cards_seen(&self, plugins: &[SharedString], _: &mut App) {
        drop(self.inbox.unbounded_send(Msg::TrayCards { plugins: plugins.to_vec() }));
    }

    fn menu_wanted(&self, cx: &mut App) {
        if let Some(open) = self.tray_menu.borrow().as_ref() {
            open(cx);
        }
    }
}
