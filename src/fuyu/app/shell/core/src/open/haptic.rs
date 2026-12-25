use serde::{Deserialize, Serialize};

pub const GAP_MS: f64 = 600.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Strength {
    #[default]
    Light,
    Medium,
    Strong,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Haptic {
    inside: bool,
    last: Option<f64>,
}

impl Haptic {
    pub fn looked(
        &mut self,
        chosen: Option<Strength>,
        is_quiet_bar: bool,
        inside: bool,
        now: f64,
    ) -> Option<Strength> {
        let was_inside = std::mem::replace(&mut self.inside, inside);
        let entered = inside && !was_inside;
        let strength = chosen.filter(|_| entered && is_quiet_bar)?;
        if self
            .last
            .is_some_and(|last| (0.0..GAP_MS).contains(&(now - last)))
        {
            return None;
        }
        self.last = Some(now);
        Some(strength)
    }

    pub fn forget_inside(&mut self) {
        self.inside = false;
    }
}
