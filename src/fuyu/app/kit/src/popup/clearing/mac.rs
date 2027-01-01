use std::ptr::NonNull;

use gpui::{App, NativeView, Window};
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView};

pub(super) fn frost(dark: bool, window: &mut Window, cx: &mut App) -> Option<NativeView> {
    let view = NSVisualEffectView::new(MainThreadMarker::new()?);
    let name = unsafe { if dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
    view.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
    view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    view.setMaterial(NSVisualEffectMaterial::HUDWindow);
    view.setState(NSVisualEffectState::Active);
    let bare = NonNull::new(Retained::as_ptr(&view).cast_mut())?;
    unsafe { NativeView::new(bare.cast(), window, cx) }.ok()
}
