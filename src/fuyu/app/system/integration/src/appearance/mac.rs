use std::time::Duration;

use app_system_base::{
    Result,
    main_thread::{MainThread, on_main},
};
use fuyu_system_integration::appearance::{Look, Theme};
use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSColor, NSColorSpace, NSWorkspace};
use objc2_foundation::{NSArray, NSString};

pub(super) fn read(main: &MainThread) -> Result<Look> {
    on_main(main, Duration::from_secs(2), || {
        let shared = NSWorkspace::sharedWorkspace();
        let accent = NSColor::controlAccentColor()
            .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
            .map(|color| {
                let part = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
                (part(color.redComponent()) << 16)
                    | (part(color.greenComponent()) << 8)
                    | part(color.blueComponent())
            });
        let names = NSArray::from_retained_slice(&[
            NSString::from_str("NSAppearanceNameAqua"),
            NSString::from_str("NSAppearanceNameDarkAqua"),
        ]);
        let app: Retained<AnyObject> =
            unsafe { msg_send![class!(NSApplication), sharedApplication] };
        let look: Retained<AnyObject> = unsafe { msg_send![&*app, effectiveAppearance] };
        let name: Option<Retained<NSString>> =
            unsafe { msg_send![&*look, bestMatchFromAppearancesWithNames: &*names] };
        let dark = name.is_some_and(|v| v.to_string() == "NSAppearanceNameDarkAqua");
        let locale: Retained<AnyObject> =
            unsafe { msg_send![class!(NSLocale), autoupdatingCurrentLocale] };
        let id: Retained<NSString> = unsafe { msg_send![&*locale, localeIdentifier] };
        Look {
            theme: if dark { Theme::Dark } else { Theme::Light },
            accent,
            reduce_motion: shared.accessibilityDisplayShouldReduceMotion(),
            high_contrast: shared.accessibilityDisplayShouldIncreaseContrast(),
            locale: id.to_string().replace('_', "-"),
        }
    })
}
