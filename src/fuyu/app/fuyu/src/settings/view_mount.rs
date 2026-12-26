use std::rc::{Rc, Weak};
use std::sync::Arc;

use app_shell_settings::view_mount::ViewHost;
use gpui::App;

use super::{Fresh, Settings};

impl Settings {
    pub(super) fn provide_views(&self, cx: &mut App) {
        let desk = Arc::downgrade(&self.desk);
        let bridge = Rc::downgrade(&self.plugins);
        let fresh = Rc::downgrade(&self.fresh);
        ViewHost::provide(cx, move |id| {
            let fresh = fresh.upgrade()?;
            if !matches!(*fresh.borrow(), Fresh::Open(window) if window.window_id() == id) { return None; }
            let bridge = bridge.upgrade()?.get().and_then(Weak::upgrade)?;
            Some(bridge.settings_host(desk.upgrade()?.plugin_kernel()?))
        });
    }
}
