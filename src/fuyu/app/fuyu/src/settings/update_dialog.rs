use app_shell_settings::{UpdateDialog, open_update_dialog};
use gpui::{App, WindowHandle, WindowId};

use super::{Settings, to_the_front};

#[derive(Default)]
pub(super) enum Dialog {
    #[default]
    Closed,
    Opening,
    Open(WindowHandle<UpdateDialog>),
}

impl Settings {
    pub fn show_update_dialog(&self, cx: &mut App) {
        let current = match *self.update_dialog.borrow() {
            Dialog::Opening => return,
            Dialog::Open(window) => Some(window),
            Dialog::Closed => None,
        };
        if current.is_some_and(|window| to_the_front(window, |view, _, cx| view.reload(cx), cx)) {
            return;
        }
        self.update_dialog.replace(Dialog::Opening);
        let opening = open_update_dialog(self.desk(), cx);
        let slot = self.update_dialog.clone();
        cx.spawn(async move |cx| match opening.await {
            Ok(window) => {
                slot.replace(Dialog::Open(window));
                cx.update(|cx| to_the_front(window, |_, _, _| {}, cx));
            }
            Err(error) => {
                slot.replace(Dialog::Closed);
                log::error!("could not open update dialog: {error:#}");
            }
        })
        .detach();
    }

    pub(super) fn reload_update_dialog(&self, cx: &mut App) {
        if let Dialog::Open(window) = *self.update_dialog.borrow() {
            let _ = window.update(cx, |view, _, cx| view.reload(cx));
        }
    }

    pub(super) fn close_update_dialog(&self, id: WindowId) -> bool {
        if matches!(*self.update_dialog.borrow(), Dialog::Open(window) if window.window_id() == id) {
            self.update_dialog.replace(Dialog::Closed);
            true
        } else {
            false
        }
    }
}
