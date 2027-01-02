use app_shell_native::{Moment, Screen, screens};
use app_shell_ui::Popup;
use gpui::App;

use super::Bridge;

#[cfg(test)]
mod tests;

impl Bridge {
    pub(crate) fn popup_screens(&self, moment: Moment, cx: &mut App) {
        self.refresh_work(moment, screens, cx);
    }

    fn refresh_work(&self, moment: Moment, read: impl FnOnce() -> Vec<Screen>, cx: &mut App) {
        let (changed, desktop) = match moment {
            Moment::ScreensChanged | Moment::Resumed => (true, true),
            Moment::SpaceChanged | Moment::Rescaled(_) => (true, false),
            Moment::FrontChanged if self.desktop.borrow().is_some() => (false, true),
            _ => return,
        };
        let taskbar_screens = matches!(moment, Moment::ScreensChanged | Moment::Resumed);
        let windows: Vec<_> = self.popups.borrow().values()
            .filter(|held| held.host.edge.is_some() && !held.host.hidden.get())
            .filter_map(|held| held.popup())
            .collect();
        Popup::refresh_edge_work(&windows, changed, read, |cx| {
            if desktop {
                self.desktop_looks(cx);
            }
            if taskbar_screens && self.desktop.borrow().is_none() {
                self.taskbar_screens_changed(cx);
            }
        }, cx);
    }
}
