use objc2_app_kit::{NSColor, NSColorSpace, NSWorkspace};

use crate::comfort::Comfort;

fn accent() -> Option<u32> {
    let color = NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    let part = |share: f64| (share.clamp(0.0, 1.0) * 255.0).round() as u32;
    Some((part(color.redComponent()) << 16) | (part(color.greenComponent()) << 8) | part(color.blueComponent()))
}

#[must_use]
pub fn comfort() -> Comfort {
    let shared = NSWorkspace::sharedWorkspace();
    Comfort {
        less_motion: shared.accessibilityDisplayShouldReduceMotion(),
        less_see_through: shared.accessibilityDisplayShouldReduceTransparency(),
        more_contrast: shared.accessibilityDisplayShouldIncreaseContrast(),
        accent: accent(),
    }
}
