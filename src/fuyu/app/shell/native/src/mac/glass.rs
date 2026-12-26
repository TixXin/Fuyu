use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol},
};
use objc2_app_kit::{
    NSColor, NSPanel, NSResponder, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindow,
    NSWindowOrderingMode, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::CACornerMask;

use crate::{panel::Tint, rules::mac::glass_frame, shape::Outline};

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FuyuShellGlassHostView"]
    struct GlassHostView;

    unsafe impl NSObjectProtocol for GlassHostView {}

    impl GlassHostView {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> *mut NSView {
            std::ptr::null_mut()
        }
    }
);

pub(super) struct Glass {
    host: Retained<GlassHostView>,
    blur: Retained<NSVisualEffectView>,
    paint: Retained<NSView>,
}

pub(super) fn reduce_transparency() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
}

fn round_layer(view: &NSView, radius: f64, all_corners: bool) {
    if let Some(layer) = view.layer() {
        let bottom = if view.isFlipped() {
            CACornerMask::LayerMinXMaxYCorner | CACornerMask::LayerMaxXMaxYCorner
        } else {
            CACornerMask::LayerMinXMinYCorner | CACornerMask::LayerMaxXMinYCorner
        };
        let every = CACornerMask::LayerMinXMinYCorner
            | CACornerMask::LayerMaxXMinYCorner
            | CACornerMask::LayerMinXMaxYCorner
            | CACornerMask::LayerMaxXMaxYCorner;
        layer.setCornerRadius(radius);
        layer.setMaskedCorners(if all_corners { every } else { bottom });
        layer.setMasksToBounds(true);
    }
}

impl Glass {
    pub(super) fn under(window: &NSWindow, tint: Tint, marker: MainThreadMarker) -> Option<Self> {
        if reduce_transparency() || window.downcast_ref::<NSPanel>().is_none() {
            return None;
        }
        let content = window.contentView()?;
        let nothing = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
        let host: Option<Retained<GlassHostView>> = unsafe { msg_send![GlassHostView::alloc(marker), initWithFrame: nothing] };
        let host = host?;
        let blur = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(marker), nothing);
        blur.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        blur.setState(NSVisualEffectState::Active);
        blur.setMaterial(NSVisualEffectMaterial::HUDWindow);
        let paint = NSView::initWithFrame(NSView::alloc(marker), nothing);
        let views: [&NSView; 3] = [&host, &blur, &paint];
        for view in views {
            view.setWantsLayer(true);
        }
        blur.addSubview(&paint);
        host.addSubview(&blur);
        content.addSubview_positioned_relativeTo(&host, NSWindowOrderingMode::Below, content.subviews().firstObject().as_deref());
        let glass = Self { host, blur, paint };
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
        let room = unsafe { self.host.superview() };
        let flipped = room.as_ref().is_some_and(|room| room.isFlipped());
        let tall = room.map_or(0.0, |room| room.frame().size.height);
        let Some(frame) = outline.and_then(|outline| glass_frame(outline, tall, flipped)) else {
            self.host.setHidden(true);
            return;
        };
        let size = NSSize::new(frame.width, frame.height);
        let inside = NSRect::new(NSPoint::new(0.0, 0.0), size);
        self.host.setFrame(NSRect::new(NSPoint::new(frame.x, frame.y), size));
        self.blur.setFrame(inside);
        self.paint.setFrame(inside);
        round_layer(&self.host, frame.radius, frame.all_corners);
        round_layer(&self.blur, frame.radius, frame.all_corners);
        self.host.setHidden(false);
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        self.host.removeFromSuperview();
    }
}
