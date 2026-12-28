use block2::RcBlock;
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, ffi, msg_send, sel,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool, Imp, NSObject, NSObjectProtocol, Sel},
};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSBezierPath, NSColor, NSGlassEffectContainerView, NSGlassEffectView, NSGlassEffectViewStyle, NSImage, NSImageResizingMode, NSPanel, NSResponder, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindow,
    NSWindowOrderingMode, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::CACornerMask;

use crate::{panel::Glazing, rules::mac::{GlassBox, glass_frame}, shape::Outline};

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

fn blur(marker: MainThreadMarker) -> Retained<NSVisualEffectView> {
    let blur = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(marker), rect(0.0, 0.0, 0.0, 0.0));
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

const PAD: f64 = 48.0;
const FAR: f64 = 400.0;

fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

struct Blur {
    host: Retained<GlassHostView>,
    body: Retained<NSVisualEffectView>,
    ears: [Retained<NSVisualEffectView>; 2],
}

impl Blur {
    fn made(root: &NSView, marker: MainThreadMarker) -> Option<Self> {
        let host: Option<Retained<GlassHostView>> = unsafe { msg_send![GlassHostView::alloc(marker), initWithFrame: rect(0.0, 0.0, 0.0, 0.0)] };
        let host = host?;
        host.setWantsLayer(true);
        let body = blur(marker);
        body.setWantsLayer(true);
        host.addSubview(&body);
        let ears = [false, true].map(|is_right| {
            let made = blur(marker);
            made.setMaskImage(Some(&ear(is_right)));
            root.addSubview(&made);
            made
        });
        root.addSubview(&host);
        Some(Self { host, body, ears })
    }

    fn follow(&self, frame: &GlassBox, shoulder: f64) {
        self.host.setFrame(rect(PAD, PAD, frame.width, frame.height));
        round_layer(&self.host, frame.radius, frame.all_corners);
        let above = if frame.all_corners { 0.0 } else { frame.radius * 2.0 };
        self.body.setFrame(rect(0.0, 0.0, frame.width, frame.height + above));
        round_layer(&self.body, frame.radius, true);
        for (ear, left) in self.ears.iter().zip([PAD - shoulder, PAD + frame.width]) {
            ear.setHidden(shoulder <= 0.0);
            ear.setFrame(rect(left, PAD + frame.height - shoulder, shoulder, shoulder));
        }
    }
}

unsafe extern "C-unwind" fn always(_: &AnyObject, _: Sel) -> Bool {
    Bool::YES
}

fn look_active(window: &NSWindow) {
    let asked = sel!(_hasActiveAppearance);
    let class = std::ptr::from_ref(AnyObject::class(window)).cast_mut();
    let Some(usual) = AnyClass::get(c"NSWindow").and_then(|class| class.instance_method(asked)) else { return };
    let answer = always as unsafe extern "C-unwind" fn(&AnyObject, Sel) -> Bool;
    unsafe {
        let types = ffi::method_getTypeEncoding(usual);
        ffi::class_addMethod(class, asked, std::mem::transmute::<unsafe extern "C-unwind" fn(&AnyObject, Sel) -> Bool, Imp>(answer), types);
    }
}

struct Liquid {
    pool: Retained<NSGlassEffectContainerView>,
    holder: Retained<NSView>,
    body: Retained<NSGlassEffectView>,
    ceiling: Retained<NSGlassEffectView>,
}

impl Liquid {
    fn made(root: &NSView, marker: MainThreadMarker) -> Option<Self> {
        AnyClass::get(c"NSGlassEffectContainerView")?;
        let nothing = rect(0.0, 0.0, 0.0, 0.0);
        let pool = NSGlassEffectContainerView::initWithFrame(NSGlassEffectContainerView::alloc(marker), nothing);
        let holder = NSView::initWithFrame(NSView::alloc(marker), nothing);
        let [body, ceiling] = [(); 2].map(|()| {
            let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(marker), nothing);
            glass.setStyle(NSGlassEffectViewStyle::Clear);
            holder.addSubview(&glass);
            glass
        });
        pool.setContentView(Some(&holder));
        root.addSubview(&pool);
        Some(Self { pool, holder, body, ceiling })
    }

    fn follow(&self, frame: &GlassBox, shoulder: f64) {
        let (width, top) = (PAD.mul_add(2.0, frame.width), frame.height + PAD);
        let height = top + PAD;
        self.pool.setFrame(rect(0.0, 0.0, width, height));
        self.holder.setFrame(rect(0.0, 0.0, width, height));
        let above = if frame.all_corners { 0.0 } else { frame.radius * 2.0 };
        self.body.setFrame(rect(PAD, PAD, frame.width, frame.height + above));
        self.body.setCornerRadius(frame.radius);
        self.pool.setSpacing(shoulder * 2.0);
        let away = if shoulder > 0.0 { 0.0 } else { FAR };
        self.ceiling.setFrame(rect(-PAD, top + away, PAD.mul_add(2.0, width), PAD));
    }
}

enum Sheet {
    Blur(Blur),
    Liquid(Liquid),
}

pub(super) struct Glass {
    root: Retained<GlassHostView>,
    sheet: Sheet,
    wanted: Glazing,
}

pub(super) fn reduce_transparency() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
}

fn round_layer(view: &NSView, radius: f64, all_corners: bool) {
    if let Some(layer) = view.layer() {
        let bottom = CACornerMask::LayerMinXMinYCorner | CACornerMask::LayerMaxXMinYCorner;
        let every = bottom | CACornerMask::LayerMinXMaxYCorner | CACornerMask::LayerMaxXMaxYCorner;
        layer.setCornerRadius(radius);
        layer.setMaskedCorners(if all_corners { every } else { bottom });
        layer.setMasksToBounds(true);
    }
}

impl Glass {
    pub(super) fn under(window: &NSWindow, wanted: Glazing, marker: MainThreadMarker) -> Option<Self> {
        window.downcast_ref::<NSPanel>()?;
        let content = window.contentView()?;
        let root: Option<Retained<GlassHostView>> = unsafe { msg_send![GlassHostView::alloc(marker), initWithFrame: rect(0.0, 0.0, 0.0, 0.0)] };
        let root = root?;
        let name = unsafe { if wanted.dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
        root.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
        root.setWantsLayer(true);
        root.setHidden(true);
        content.addSubview_positioned_relativeTo(&root, NSWindowOrderingMode::Below, content.subviews().firstObject().as_deref());
        if wanted.liquid {
            look_active(window);
        }
        let liquid = if wanted.liquid { Liquid::made(&root, marker) } else { None };
        let sheet = match liquid {
            Some(liquid) => Sheet::Liquid(liquid),
            None => Sheet::Blur(Blur::made(&root, marker)?),
        };
        Some(Self { root, sheet, wanted })
    }

    pub(super) fn is(&self, wanted: Glazing) -> bool {
        self.wanted == wanted
    }

    pub(super) fn follow(&self, outline: Option<&Outline>, opacity: f32) {
        let room = unsafe { self.root.superview() };
        let flipped = room.as_ref().is_some_and(|room| room.isFlipped());
        let tall = room.map_or(0.0, |room| room.frame().size.height);
        let Some((outline, frame)) = outline.and_then(|outline| Some((outline, glass_frame(outline, tall, flipped)?))) else {
            self.root.setHidden(true);
            return;
        };
        let above = if frame.all_corners { PAD } else { 0.0 };
        let y = if flipped { frame.y - above } else { frame.y - PAD };
        self.root.setFrame(rect(frame.x - PAD, y, PAD.mul_add(2.0, frame.width), frame.height + PAD + above));
        if let Some(layer) = self.root.layer() {
            layer.setMasksToBounds(true);
        }
        let shoulder = f64::from(outline.shoulder);
        match &self.sheet {
            Sheet::Blur(blur) => blur.follow(&frame, shoulder),
            Sheet::Liquid(liquid) => liquid.follow(&frame, shoulder),
        }
        self.root.setAlphaValue(f64::from(opacity));
        self.root.setHidden(false);
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        self.root.removeFromSuperview();
    }
}
