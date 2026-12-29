use std::sync::PoisonError;

use fuyu_system_desktop::permission::State;

use super::Desk;
use crate::{Standing, permissions};

const ARE_SLOW: bool = cfg!(target_os = "macos");

impl Desk {
    pub(super) fn granted(&self) -> Vec<(&'static str, State)> {
        self.grants()
            .map(|grants| permissions::asked(grants.as_ref()))
            .unwrap_or_default()
    }

    pub(super) fn granted_so_far(&self) -> Vec<Standing> {
        if !ARE_SLOW {
            return permissions::heard(self.granted());
        }
        if self.grants().is_none() {
            return Vec::new();
        }
        let seen = self.granted_seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.clone().map_or_else(permissions::unasked, permissions::heard)
    }

    pub(super) fn granted_again(&self) -> Option<Vec<(&'static str, State)>> {
        if !ARE_SLOW || self.grants().is_none() {
            return None;
        }
        let now = self.granted();
        *self.granted_seen.lock().unwrap_or_else(PoisonError::into_inner) = Some(now.clone());
        Some(now)
    }
}
