use std::ops::Deref;

use app_shell_settings::{Source, Target, widget_target::{Destination, Failure}};
use app_shell_ui::Island;
use futures::channel::mpsc::UnboundedSender;
use gpui::{App, Entity};

use super::{Bridge, Event, Settings};

pub type Delivery = dyn FnOnce(&Bridge, &mut App) -> Result<Option<Target>, Failure> + Send;

pub(super) struct Host(Settings);

impl Deref for Host {
    type Target = Settings;

    fn deref(&self) -> &Settings {
        &self.0
    }
}

impl Host {
    pub(super) fn new(settings: Settings, bridge: &Bridge, events: UnboundedSender<Event>) -> Self {
        let desk = settings.desk();
        bridge.on_widget_request(move |pick| {
            if let Some(openings) = desk.widget_targets() {
                let request = pick.begin(openings, Destination::Fresh);
                drop(events.unbounded_send(Event::WidgetSettings(Box::new(request))));
            }
        });
        Self(settings)
    }

    pub(super) fn show(&self, target: Target, cx: &mut App) {
        if let Some(openings) = self.desk().widget_targets() {
            openings.fresh(cx);
        }
        self.0.show(target, cx);
    }

    pub(super) fn show_without_island(&self, target: Target, cx: &mut App) {
        if let Some(openings) = self.desk().widget_targets() {
            openings.fresh(cx);
        }
        self.0.show_without_island(target, cx);
    }

    pub(super) fn show_fresh(&self, island: Option<Entity<Island>>, cx: &mut App) {
        if let Some(openings) = self.desk().widget_targets() {
            openings.fresh(cx);
        }
        self.0.show_fresh(island, cx);
    }

    pub(super) fn widget(&self, bridge: &Bridge, request: Box<Delivery>, cx: &mut App) {
        match request(bridge, cx) {
            Ok(Some(target)) => self.0.show(target, cx),
            Ok(None) | Err(Failure::Superseded) => {}
            Err(error) => log::debug!("widget settings request rejected: {error:?}"),
        }
    }
}

#[cfg(test)]
#[path = "tests/host.rs"]
mod tests;
