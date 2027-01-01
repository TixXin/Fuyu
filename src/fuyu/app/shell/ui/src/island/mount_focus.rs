use app_shell_native::Reason;
use gpui::{Context, SharedString, Window};

use super::Island;

#[derive(Default)]
pub(super) enum MountFocus {
    #[default]
    Waiting,
    Requested(Option<(SharedString, SharedString)>),
    Ready,
}

impl Island {
    pub(super) fn waiting_for_mount(&self) -> bool {
        self.relay.is_some() && !matches!(self.mount_focus, MountFocus::Ready)
    }

    pub(super) fn focus_opening(
        &mut self,
        page: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.waiting_for_mount() {
            self.move_keyboard(Reason::Asked, window, cx);
            return;
        }
        if self.is_open() && page.is_none_or(|key| self.active.as_deref() == Some(key)) {
            self.mount_focus = MountFocus::Requested(self.mount_target());
        }
    }

    pub fn keyboard_moved(&mut self, here: bool) {
        self.keyboard.moved(self.seat().map_or(here, |seat| seat.panel.in_front()));
    }

    fn mount_target(&self) -> Option<(SharedString, SharedString)> {
        self.active_entry().map(|page| (page.plugin.clone(), page.key.clone()))
    }

    pub(super) fn check_mount_focus(&mut self) {
        if let MountFocus::Requested(target) = &self.mount_focus
            && (!self.is_open() || *target != self.mount_target())
        {
            self.cancel_mount_focus();
        }
    }

    pub(crate) fn cancel_mount_focus(&mut self) {
        if matches!(self.mount_focus, MountFocus::Requested(_)) {
            self.mount_focus = MountFocus::Waiting;
        }
    }

    pub(crate) fn finish_mount(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.check_mount_focus();
        let request = std::mem::replace(&mut self.mount_focus, MountFocus::Ready);
        if matches!(request, MountFocus::Requested(_))
            && !self.is_hidden()
            && self.window.get() == Some(window.window_handle())
            && self.relay != self.window.get()
        {
            self.move_keyboard(Reason::Asked, window, cx);
        }
    }

    pub(super) fn disconnect_window(&mut self) {
        self.mount_focus = MountFocus::Waiting;
        self.retry.stop();
        self.keyboard.release();
        if let Some(signals) = self.seat.take().and_then(|seat| seat.signals) {
            signals.follow_presses(false);
        }
        self.window.set(self.relay);
    }
}
