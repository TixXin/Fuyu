use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSColor, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindow, NSWindowOrderingMode, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::CACornerMask;

use crate::{panel::Tint, shape::Outline};

pub(super) struct Glass {
    blur: Retained<NSVisualEffectView>,
    paint: Retained<NSView>,
}

impl Glass {
    pub(super) fn under(window: &NSWindow, tint: Tint, marker: MainThreadMarker) -> Option<Self> {
        if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency() {
            return None;
        }
        let content = window.contentView()?;
        let nothing = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
        let blur = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(marker), nothing);
        blur.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        blur.setState(NSVisualEffectState::Active);
        blur.setMaterial(NSVisualEffectMaterial::HUDWindow);
        let paint = NSView::initWithFrame(NSView::alloc(marker), nothing);
        for view in [&*blur, &*paint] {
            view.setWantsLayer(true);
        }
        blur.addSubview(&paint);
        content.addSubview_positioned_relativeTo(&blur, NSWindowOrderingMode::Below, content.subviews().firstObject().as_deref());
        let glass = Self { blur, paint };
        glass.paint(tint);
        Some(glass)
    }

    pub(super) fn paint(&self, tint: Tint) {
        let share = |value: u8| f64::from(value) / 255.0;
        let color = NSColor::colorWithSRGBRed_green_blue_alpha(share(tint.red), share(tint.green), share(tint.blue), share(tint.alpha));
        if let Some(layer) = self.paint.layer() {
            layer.setBackgroundColor(Some(&color.CGColor()));
        }
    }

    pub(super) fn follow(&self, outline: Option<&Outline>) {
        let Some(outline) = outline else { return self.blur.setHidden(true) };
        let (width, height) = (f64::from(outline.width), f64::from(outline.height));
        let room = unsafe { self.blur.superview() };
        let flipped = room.as_ref().is_some_and(|room| room.isFlipped());
        let tall = room.map_or(height, |room| room.frame().size.height);
        let top = f64::from(outline.top);
        let from = if flipped { top } else { tall - top - height };
        self.blur.setFrame(NSRect::new(NSPoint::new(f64::from(outline.left), from), NSSize::new(width, height)));
        self.paint.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, height)));
        if let Some(layer) = self.blur.layer() {
            let lower = CACornerMask::LayerMinXMinYCorner | CACornerMask::LayerMaxXMinYCorner;
            let every = lower | CACornerMask::LayerMinXMaxYCorner | CACornerMask::LayerMaxXMaxYCorner;
            layer.setCornerRadius(f64::from(outline.bottom_radius.min(outline.height / 2.0)));
            layer.setMaskedCorners(if outline.top_radius > 0.0 { every } else { lower });
            layer.setMasksToBounds(true);
        }
        self.blur.setHidden(false);
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        self.blur.removeFromSuperview();
    }
}
