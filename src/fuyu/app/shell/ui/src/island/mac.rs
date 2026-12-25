use std::rc::Rc;

use app_shell_core::open::haptic::{Haptic, Strength};

use super::{Face, Island};

pub(super) struct Mac {
    chosen_haptic: Option<Strength>,
    haptic: Haptic,
    tap: Rc<dyn Fn(Strength)>,
}

impl Default for Mac {
    fn default() -> Self {
        Self {
            chosen_haptic: None,
            haptic: Haptic::default(),
            tap: Rc::new(|_| {}),
        }
    }
}

fn native_tap(strength: Strength) {
    use app_shell_native::haptic::{HapticStrength, perform};
    let mapped = match strength {
        Strength::Light => HapticStrength::Light,
        Strength::Medium => HapticStrength::Medium,
        Strength::Strong => HapticStrength::Strong,
    };
    perform(mapped);
}

impl Island {
    pub fn set_hover_haptic(&mut self, chosen: Option<Strength>) {
        self.mac.chosen_haptic = chosen;
    }

    pub(crate) fn arm_mac_haptic(&mut self) {
        self.mac.tap = Rc::new(native_tap);
    }

    pub(crate) fn forget_mac_hover(&mut self) {
        self.mac.haptic.forget_inside();
    }

    pub(super) fn look_haptic(&mut self, inside: bool, at: f64) {
        let is_quiet_bar = self.face == Face::Bar
            && self.wanted_face() == Face::Bar
            && !self.is_open()
            && !self.is_tucked()
            && !self.put.is_dragging()
            && !self.is_hidden();
        if let Some(strength) =
            self.mac
                .haptic
                .looked(self.mac.chosen_haptic, is_quiet_bar, inside, at)
        {
            (self.mac.tap)(strength);
        }
    }

    #[cfg(test)]
    pub(crate) fn on_hover_haptic(&mut self, tap: Rc<dyn Fn(Strength)>) {
        self.mac.tap = tap;
    }
}
