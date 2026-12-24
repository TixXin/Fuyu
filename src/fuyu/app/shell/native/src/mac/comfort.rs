use objc2_app_kit::NSWorkspace;

use crate::comfort::Comfort;

#[must_use]
pub fn comfort() -> Comfort {
    let shared = NSWorkspace::sharedWorkspace();
    Comfort {
        less_motion: shared.accessibilityDisplayShouldReduceMotion(),
        less_see_through: shared.accessibilityDisplayShouldReduceTransparency(),
        more_contrast: shared.accessibilityDisplayShouldIncreaseContrast(),
    }
}
