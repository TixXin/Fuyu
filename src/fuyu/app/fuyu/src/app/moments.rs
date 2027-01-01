use std::time::Instant;

use app_shell_native::Moment;
use app_shell_ui::Island;
use gpui::{AsyncApp, WindowHandle};

use super::{Front, SETTLED};

impl Front {
    fn look_again(&self, cx: &mut AsyncApp) {
        let (island, begun) = (self.island(), self.begun);
        drop(look_above(island, begun, cx));
        cx.spawn(async move |cx| {
            cx.background_executor().timer(SETTLED).await;
            drop(look_above(island, begun, cx));
        })
        .detach();
    }

    pub(super) fn moment(&self, moment: Moment, cx: &mut AsyncApp) {
        if let Some(engine) = self.engine.get().filter(|_| matches!(moment, Moment::Resumed)) {
            engine.network_changed();
            self.first.resumed();
        }
        if matches!(moment, Moment::ScreensChanged | Moment::Resumed) {
            self.pins.screens_changed();
        }
        let layout = matches!(moment, Moment::ScreensChanged | Moment::Resumed | Moment::Rescaled(_) | Moment::SpaceChanged);
        if layout {
            cx.update(|cx| self.plugins.wing_screens_changed(cx));
        }
        if layout || moment == Moment::FrontChanged {
            cx.update(|cx| self.plugins.popup_screens(moment, cx));
        }
        match moment {
            Moment::Rescaled(_) | Moment::ScreensChanged | Moment::Resumed => drop(self.island().update(cx, |island, _, cx| island.screens_changed(cx))),
            Moment::Pressed(at) => drop(self.island().update(cx, |island, window, cx| island.pressed(at, window, cx))),
            Moment::FrontChanged => self.look_again(cx),
            Moment::ComfortChanged => cx.update(|cx| self.redress(cx)),
            Moment::SessionEnding => log::info!("the session is about to end"),
            Moment::SessionStays => log::info!("the session goes on"),
            #[cfg(target_os = "macos")]
            Moment::SpaceChanged => self.space_changed(cx),
            #[cfg(not(target_os = "macos"))]
            Moment::SpaceChanged => {}
            Moment::Activated | Moment::Deactivated => drop(self.island().update(cx, |island, _, _| island.keyboard_moved(moment == Moment::Activated))),
            Moment::AskedToClose | Moment::SessionOver => {}
        }
    }
}

pub(super) fn look_above(island: WindowHandle<Island>, begun: Instant, cx: &mut AsyncApp) -> gpui::Result<()> {
    island.update(cx, |island, window, cx| island.look_above(begun.elapsed(), window, cx))
}
