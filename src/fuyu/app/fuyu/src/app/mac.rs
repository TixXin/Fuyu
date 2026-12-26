use app_shell_ui::Island;
use futures::channel::mpsc::UnboundedSender;
use gpui::{Application, AsyncApp, WindowHandle};

use super::{Event, Front};
use crate::start::{Asks, opened};

impl Front {
    pub(super) fn mac_changed(&self, cx: &mut AsyncApp) {
        let next = self.tastes.mac();
        let before = self.mac.replace(next);
        apply(self.island(), next, cx);
        if self.settings.is_open() && next.hover_haptic && (!before.hover_haptic || before.hover_haptic_strength != next.hover_haptic_strength) {
            cx.update(|_| tap_trackpad(next.hover_haptic_strength));
        }
    }

    pub(super) fn space_changed(&self, cx: &mut AsyncApp) {
        let area = self
            .island()
            .update(cx, |island, _, _| island.panel_area())
            .ok()
            .flatten();
        if let Some(switched) = self.spaces.switched(area) {
            drop(self.island().update(cx, |island, _, cx| island.space_switched(switched, cx)));
        }
    }
}

fn tap_trackpad(strength: app_shell_core::open::haptic::Strength) {
    use app_shell_core::open::haptic::Strength;
    use app_shell_native::haptic::{HapticStrength, perform};
    let mapped = match strength {
        Strength::Light => HapticStrength::Light,
        Strength::Medium => HapticStrength::Medium,
        Strength::Strong => HapticStrength::Strong,
    };
    perform(mapped);
}

pub(super) fn apply(island: WindowHandle<Island>, mac: app_shell_settings::MacSettings, cx: &mut AsyncApp) {
    let haptic = mac.hover_haptic.then_some(mac.hover_haptic_strength);
    drop(island.update(cx, |island, _, cx| {
        island.set_hover_haptic(haptic);
        island.set_space_switch(mac.space_sweep, mac.space_number, cx);
    }));
}

pub(super) fn hear_the_system(application: &Application, events: &UnboundedSender<Event>) {
    let (links, again) = (events.clone(), events.clone());
    application.on_open_urls(move |urls| drop(links.unbounded_send(Event::Handed(opened(urls)))));
    application.on_reopen(move |_| drop(again.unbounded_send(Event::Handed(Asks::default()))));
}
