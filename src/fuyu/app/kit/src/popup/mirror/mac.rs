use gpui::{Bounds, Pixels, Window};
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained, runtime::AnyClass};
use objc2_app_kit::{
    NSAccessibility, NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSGlassEffectView, NSGlassEffectViewStyle, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindow,
    NSWindowAnimationBehavior, NSWindowOrderingMode,
};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::theme::Look;

#[derive(Clone)]
enum Pane {
    Liquid(Retained<NSGlassEffectView>),
    Blur(Retained<NSVisualEffectView>),
}

#[derive(Clone)]
pub(super) struct Seat {
    window: Retained<NSWindow>,
    ground: Retained<NSWindow>,
    pane: Pane,
}

pub(super) struct Ground(Retained<NSWindow>);

pub(super) fn can() -> bool {
    MainThreadMarker::new().is_some()
}

fn native(window: &Window) -> Option<Retained<NSWindow>> {
    let RawWindowHandle::AppKit(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw() else { return None };
    unsafe { Retained::retain(handle.ns_view.cast::<NSView>().as_ptr()) }?.window()
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

impl Pane {
    fn made(look: Look, marker: MainThreadMarker) -> Self {
        let name = unsafe { if look == Look::Dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
        let look = NSAppearance::appearanceNamed(name);
        if AnyClass::get(c"NSGlassEffectView").is_some() {
            let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(marker), rect(0.0, 0.0, 0.0, 0.0));
            glass.setStyle(NSGlassEffectViewStyle::Regular);
            glass.setAppearance(look.as_deref());
            return Self::Liquid(glass);
        }
        let blur = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(marker), rect(0.0, 0.0, 0.0, 0.0));
        blur.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        blur.setMaterial(NSVisualEffectMaterial::HUDWindow);
        blur.setState(NSVisualEffectState::Active);
        blur.setAppearance(look.as_deref());
        blur.setWantsLayer(true);
        Self::Blur(blur)
    }

    fn view(&self) -> &NSView {
        match self {
            Self::Liquid(glass) => glass,
            Self::Blur(blur) => blur,
        }
    }

    fn round(&self, radius: f64) {
        match self {
            Self::Liquid(glass) => glass.setCornerRadius(radius),
            Self::Blur(blur) => {
                if let Some(layer) = blur.layer() {
                    layer.setCornerRadius(radius);
                    layer.setMasksToBounds(true);
                }
            }
        }
    }
}

impl Seat {
    pub(super) fn ground(window: &Window) -> Option<Ground> {
        native(window).map(Ground)
    }

    pub(super) fn take(window: &Window, ground: Ground, look: Look) -> Option<Self> {
        let window = native(window)?;
        let pane = Pane::made(look, MainThreadMarker::new()?);
        window.setIgnoresMouseEvents(true);
        window.setHasShadow(false);
        window.setHidesOnDeactivate(false);
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        let content = window.contentView()?;
        window.setAccessibilityElement(false);
        unsafe { window.setAccessibilityChildren(Some(&NSArray::new())) };
        content.addSubview_positioned_relativeTo(pane.view(), NSWindowOrderingMode::Below, content.subviews().firstObject().as_deref());
        Some(Self { window, ground: ground.0, pane })
    }

    pub(super) fn fit(&self, at: Bounds<Pixels>, pad: Pixels, radius: Pixels) {
        let [x, y, width, height, pad] = [at.left(), at.top(), at.size.width, at.size.height, pad].map(|one| f64::from(f32::from(one)));
        let under = self.ground.frame();
        let (left, bottom) = (under.origin.x + x, under.origin.y + under.size.height - y - height);
        self.window.setFrame_display(rect(left - pad, bottom - pad, pad.mul_add(2.0, width), pad.mul_add(2.0, height)), true);
        self.pane.view().setFrame(rect(pad, pad, width, height));
        self.pane.round(f64::from(f32::from(radius)));
        if self.window.parentWindow().is_none() && self.ground.isVisible() {
            self.window.setLevel(self.ground.level());
            self.window.setCollectionBehavior(self.ground.collectionBehavior());
            self.window.setSharingType(self.ground.sharingType());
            unsafe { self.ground.addChildWindow_ordered(&self.window, NSWindowOrderingMode::Above) };
        }
    }

    pub(super) fn leave(&self) {
        self.ground.removeChildWindow(&self.window);
        self.window.orderOut(None);
    }
}
