use app_shell_settings::Desk;
use app_shell_ui::desktop::Eyes;

use super::{App, Arc, Bridge, Saved, State};

impl Bridge {
    pub(crate) fn attach_settings_desktop(&self, eyes: Eyes, source: Arc<Desk>, cx: &mut App) {
        self.keeps_desktop_from(eyes, source.clone(), cx);
        if let Some(desk) = self.desktop.borrow().as_ref() {
            source.register_desktop_instances(desk.state.instances.board());
        }
    }
}

impl State {
    pub(super) fn publish(&self, visible: Option<&Saved>) {
        self.instances.publish(self.confirmed.as_ref().zip(visible));
    }
}
