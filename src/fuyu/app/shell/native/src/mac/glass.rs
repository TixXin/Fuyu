use block2::RcBlock;
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyClass, Bool, NSObject, NSObjectProtocol},
};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSBezierPath, NSColor, NSGlassEffectView, NSGlassEffectViewStyle, NSImage, NSImageResizingMode, NSPanel, NSResponder, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindow,
    NSWindowOrderingMode, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::CACornerMask;

use crate::{panel::Glazing, rules::mac::glass_frame, shape::Outline};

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

enum Sheet {
    Blur(Retained<NSVisualEffectView>),
    Liquid(Retained<NSGlassEffectView>),
}

fn blur(marker: MainThreadMarker) -> Retained<NSVisualEffectView> {
    let nothing = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
    let blur = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(marker), nothing);
    blur.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    blur.setState(NSVisualEffectState::Active);
    blur.setMaterial(NSVisualEffectMaterial::HUDWindow);
    blur
}

const EAR: f64 = 48.0;

fn ear(is_right: bool) -> Retained<NSImage> {
    let draw = RcBlock::new(move |_: NSRect| {
        let path = NSBezierPath::bezierPath();
        let (inside, outside) = if is_right { (0.0, EAR) } else { (EAR, 0.0) };
        path.moveToPoint(NSPoint::new(outside, EAR));
        path.lineToPoint(NSPoint::new(inside, EAR));
        path.lineToPoint(NSPoint::new(inside, 0.0));
        let (from, to) = if is_right { (180.0, 90.0) } else { (0.0, 90.0) };
        path.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle_clockwise(NSPoint::new(outside, 0.0), EAR, from, to, is_right);
        path.closePath();
        NSColor::blackColor().setFill();
        path.fill();
        Bool::YES
    });
    let image = NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(EAR, EAR), false, &draw);
    image.setResizingMode(NSImageResizingMode::Stretch);
    image
}

impl Sheet {
    fn made(liquid: bool, marker: MainThreadMarker) -> Self {
        let nothing = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
        if liquid && AnyClass::get(c"NSGlassEffectView").is_some() {
            let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(marker), nothing);
            glass.setStyle(NSGlassEffectViewStyle::Clear);
            return Self::Liquid(glass);
        }
        Self::Blur(blur(marker))
    }

    fn view(&self) -> &NSView {
        match self {
            Self::Blur(view) => view,
            Self::Liquid(view) => view,
        }
    }
}

pub(super) struct Glass {
    host: Retained<GlassHostView>,
    sheet: Sheet,
    beside: Retained<GlassHostView>,
    ears: [Retained<NSVisualEffectView>; 2],
    wanted: Glazing,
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
    pub(super) fn under(window: &NSWindow, wanted: Glazing, marker: MainThreadMarker) -> Option<Self> {
        window.downcast_ref::<NSPanel>()?;
        let content = window.contentView()?;
        let nothing = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
        let empty = || -> Option<Retained<GlassHostView>> { unsafe { msg_send![GlassHostView::alloc(marker), initWithFrame: nothing] } };
        let (host, beside) = (empty()?, empty()?);
        let sheet = Sheet::made(wanted.liquid, marker);
        let name = unsafe { if wanted.dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
        for view in [&host, &beside] {
            view.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
            view.setWantsLayer(true);
            content.addSubview_positioned_relativeTo(view, NSWindowOrderingMode::Below, content.subviews().firstObject().as_deref());
        }
        let ears = [false, true].map(|is_right| {
            let made = blur(marker);
            made.setMaskImage(Some(&ear(is_right)));
            beside.addSubview(&made);
            made
        });
        sheet.view().setWantsLayer(true);
        host.addSubview(sheet.view());
        Some(Self { host, sheet, beside, ears, wanted })
    }

    pub(super) fn is(&self, wanted: Glazing) -> bool {
        self.wanted == wanted
    }

    pub(super) fn follow(&self, outline: Option<&Outline>, opacity: f32) {
        let room = unsafe { self.host.superview() };
        let whole = room.as_ref().map(|room| room.bounds());
        let flipped = room.as_ref().is_some_and(|room| room.isFlipped());
        let tall = room.map_or(0.0, |room| room.frame().size.height);
        let Some(frame) = outline.and_then(|outline| glass_frame(outline, tall, flipped)) else {
            self.host.setHidden(true);
            self.beside.setHidden(true);
            return;
        };
        let size = NSSize::new(frame.width, frame.height);
        self.host.setFrame(NSRect::new(NSPoint::new(frame.x, frame.y), size));
        round_layer(&self.host, frame.radius, frame.all_corners);
        let above = if frame.all_corners { 0.0 } else { frame.radius * 2.0 };
        let start = if self.host.isFlipped() { -above } else { 0.0 };
        self.sheet.view().setFrame(NSRect::new(NSPoint::new(0.0, start), NSSize::new(frame.width, frame.height + above)));
        match &self.sheet {
            Sheet::Blur(view) => round_layer(view, frame.radius, true),
            Sheet::Liquid(view) => view.setCornerRadius(frame.radius),
        }
        let shoulder = outline.map_or(0.0, |outline| f64::from(outline.shoulder));
        if let Some(whole) = whole.filter(|_| shoulder > 0.0) {
            self.beside.setFrame(whole);
            let top = if self.beside.isFlipped() == flipped { frame.y } else { tall - frame.y - frame.height };
            let top = if self.beside.isFlipped() { top } else { top + frame.height - shoulder };
            for (ear, left) in self.ears.iter().zip([frame.x - shoulder, frame.x + frame.width]) {
                ear.setFrame(NSRect::new(NSPoint::new(left, top), NSSize::new(shoulder, shoulder)));
            }
            self.beside.setAlphaValue(f64::from(opacity));
        }
        self.beside.setHidden(shoulder <= 0.0);
        self.host.setAlphaValue(f64::from(opacity));
        self.host.setHidden(false);
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        self.host.removeFromSuperview();
        self.beside.removeFromSuperview();
    }
}
