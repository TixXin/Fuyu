use fuyu_api::UserAct;

use super::{Arc, Bridge, ViewSlot};

impl Bridge {
    pub(super) fn settings_action(&self, slot: &ViewSlot, act: UserAct, seal: String) {
        if !self.settings_views.host().is_some_and(|host| Arc::ptr_eq(host.kernel(), slot.kernel())) {
            return;
        }
        let Some(owner) = slot.render_owner() else { return };
        slot.kernel().press_settings(&slot.plugin, &owner, slot.surface.clone(), act, seal);
    }
}
