mod picture;
mod slide;

use std::{cell::RefCell, rc::Rc, time::Duration};

use objc2::{MainThreadMarker, MainThreadOnly, rc::{Retained, Weak}, runtime::AnyObject};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSView, NSWindow, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_foundation::{NSNumber, NSPoint, NSRect, NSSize, NSString, NSValue, ns_string};
use objc2_quartz_core::{CABasicAnimation, CALayer, CAMediaTiming, CAMediaTimingFunction, CATransaction, kCAFillModeBackwards};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::{Edges, Pace, Still};
use picture::Picture;
use slide::Slide;

const GONE_BY: f64 = 0.4;
const EVEN: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

#[derive(Clone)]
pub struct Glider(Rc<Inner>);

struct Inner {
    window: Weak<NSWindow>,
    stage: RefCell<Option<Stage>>,
}

struct Stage {
    window: Weak<NSWindow>,
    cover: Retained<NSWindow>,
    ground: Retained<CALayer>,
    ruler: Retained<CALayer>,
    slides: Vec<Slide>,
    to: NSRect,
    had_shadow: bool,
    leaves: bool,
}

impl Glider {
    pub fn of(window: &impl HasWindowHandle) -> Option<Self> {
        let _ = MainThreadMarker::new()?;
        let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else { return None };
        let window = unsafe { handle.ns_view.cast::<NSView>().as_ref() }.window()?;
        Some(Self(Rc::new(Inner { window: Weak::from_retained(&window), stage: RefCell::new(None) })))
    }

    #[must_use]
    pub fn place(&self, by: Edges) -> Option<NSRect> {
        Some(moved(self.0.window.load()?.frame(), by))
    }

    #[must_use]
    pub fn cover(&self, still: Still) -> bool {
        let mut held = self.0.stage.borrow_mut();
        if held.as_ref().is_some_and(|stage| !stage.leaves) {
            return true;
        }
        *held = None;
        let (Some(marker), Some(window)) = (MainThreadMarker::new(), self.0.window.load()) else { return false };
        *held = Stage::over(&window, still, marker);
        held.is_some()
    }

    #[must_use]
    pub fn go(&self, to: NSRect, pace: Pace, still: Still) -> bool {
        let mut held = self.0.stage.borrow_mut();
        let Some((stage, window)) = held.as_mut().zip(self.0.window.load()) else { return false };
        let goes = stage.go(&window, to, pace, still);
        if !goes {
            *held = None;
        }
        goes
    }

    pub fn land(&self) {
        if let Some((stage, window)) = self.0.stage.borrow().as_ref().zip(self.0.window.load()) && window.frame() != stage.to {
            window.setFrame_display(stage.to, true);
        }
    }

    pub fn fade(&self, length: Duration) {
        if let Some(stage) = self.0.stage.borrow_mut().as_mut() {
            stage.leaves = true;
            stage.give_shadow_back();
            quietly(|| vanish(&stage.ground, length.as_secs_f64()));
        }
    }

    pub fn clear(&self) {
        self.0.stage.borrow_mut().take();
    }
}

impl Stage {
    fn over(window: &NSWindow, still: Still, marker: MainThreadMarker) -> Option<Self> {
        let (frame, screen) = (window.frame(), window.screen()?.frame());
        let picture = Picture::of(window)?;
        let cover = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(marker), screen, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false,
            )
        };
        unsafe { cover.setReleasedWhenClosed(false) };
        cover.setOpaque(false);
        cover.setBackgroundColor(Some(&NSColor::clearColor()));
        cover.setHasShadow(false);
        cover.setIgnoresMouseEvents(true);
        cover.setExcludedFromWindowsMenu(true);
        cover.setAnimationBehavior(NSWindowAnimationBehavior::None);
        cover.setCollectionBehavior(NSWindowCollectionBehavior::Transient | NSWindowCollectionBehavior::IgnoresCycle);
        cover.setLevel(window.level() + 1);
        let view = cover.contentView()?;
        let (ground, ruler) = (CALayer::new(), CALayer::new());
        ground.addSublayer(&ruler);
        view.setLayer(Some(&ground));
        view.setWantsLayer(true);
        let mut stage = Self {
            window: Weak::new(window), cover, ground, ruler, slides: Vec::new(), to: frame, had_shadow: window.hasShadow(), leaves: false,
        };
        quietly(|| {
            stage.ruler.setFrame(stage.inside(frame));
            stage.lay(Slide::cut(&picture, still), frame);
        });
        stage.cover.orderWindow_relativeTo(NSWindowOrderingMode::Above, window.windowNumber());
        CATransaction::flush();
        Some(stage)
    }

    fn lay(&mut self, slide: Slide, at: NSRect) {
        let at = self.inside(at);
        slide.each(|layer, place| layer.setFrame(place(at)));
        self.ground.insertSublayer_atIndex(&slide.group, 0);
        self.slides.push(slide);
    }

    fn inside(&self, frame: NSRect) -> NSRect {
        let ground = self.cover.frame().origin;
        NSRect::new(NSPoint::new(frame.origin.x - ground.x, frame.origin.y - ground.y), frame.size)
    }

    fn now(&self) -> NSRect {
        let shown = unsafe { self.ruler.presentationLayer() }.map_or_else(|| self.ruler.frame(), |layer| layer.frame());
        let ground = self.cover.frame().origin;
        NSRect::new(NSPoint::new(shown.origin.x + ground.x, shown.origin.y + ground.y), shown.size)
    }

    fn go(&mut self, window: &NSWindow, to: NSRect, pace: Pace, still: Still) -> bool {
        let (now, frame) = (self.now(), window.frame());
        let both = shared(frame, to);
        let least = window.minSize();
        if both.size.width < least.width || both.size.height < least.height {
            return false;
        }
        let older = self.slides.len();
        if both != frame {
            window.setHasShadow(self.had_shadow);
            window.setFrame_display(both, true);
            CATransaction::flush();
            let Some(picture) = Picture::of(window) else { return false };
            quietly(|| self.lay(Slide::cut(&picture, still), now));
        }
        window.setHasShadow(false);
        self.to = to;
        let (from, there, length) = (self.inside(now), self.inside(to), pace.length.as_secs_f64());
        quietly(|| {
            move_layer(&self.ruler, from, there, pace);
            for (at, slide) in self.slides.iter().enumerate() {
                slide.each(|layer, place| move_layer(layer, place(from), place(there), pace));
                if at < older && self.slides.len() > older {
                    vanish(&slide.group, length * GONE_BY);
                }
            }
        });
        CATransaction::flush();
        true
    }

    fn give_shadow_back(&self) {
        if let Some(window) = self.window.load() {
            window.setHasShadow(self.had_shadow);
        }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.give_shadow_back();
        self.cover.orderOut(None);
        self.cover.close();
    }
}

fn quietly(work: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    work();
    CATransaction::commit();
}

fn change(layer: &CALayer, path: &'static NSString, from: &AnyObject, length: f64, curve: [f32; 4]) {
    let [first_x, first_y, second_x, second_y] = curve;
    let made = CABasicAnimation::animationWithKeyPath(Some(path));
    unsafe { made.setFromValue(Some(from)) };
    made.setDuration(length);
    made.setFillMode(unsafe { kCAFillModeBackwards });
    made.setTimingFunction(Some(&CAMediaTimingFunction::functionWithControlPoints(first_x, first_y, second_x, second_y)));
    layer.addAnimation_forKey(&made, Some(path));
}

fn move_layer(layer: &CALayer, from: NSRect, to: NSRect, pace: Pace) {
    layer.setFrame(from);
    let (bounds, position) = unsafe { (NSValue::valueWithRect(layer.bounds()), NSValue::valueWithPoint(layer.position())) };
    layer.setFrame(to);
    change(layer, ns_string!("bounds"), &bounds, pace.length.as_secs_f64(), pace.curve);
    change(layer, ns_string!("position"), &position, pace.length.as_secs_f64(), pace.curve);
}

fn vanish(layer: &CALayer, length: f64) {
    if layer.opacity() == 0.0 {
        return;
    }
    let from = NSNumber::new_f32(layer.opacity());
    layer.setOpacity(0.0);
    change(layer, ns_string!("opacity"), &from, length, EVEN);
}

fn moved(frame: NSRect, by: Edges) -> NSRect {
    NSRect::new(
        NSPoint::new(frame.origin.x + by.left, frame.origin.y - by.bottom),
        NSSize::new(frame.size.width + by.right - by.left, frame.size.height + by.bottom - by.top),
    )
}

fn shared(one: NSRect, other: NSRect) -> NSRect {
    let (x, y) = (one.origin.x.max(other.origin.x), one.origin.y.max(other.origin.y));
    let right = (one.origin.x + one.size.width).min(other.origin.x + other.size.width);
    let top = (one.origin.y + one.size.height).min(other.origin.y + other.size.height);
    NSRect::new(NSPoint::new(x, y), NSSize::new((right - x).max(0.0), (top - y).max(0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, wide: f64, high: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(wide, high))
    }

    #[test]
    fn every_edge_goes_its_own_way_from_a_ground_at_the_bottom() {
        let by = Edges { left: -240.0, top: 0.0, right: 0.0, bottom: 140.0 };
        assert_eq!(moved(rect(700.0, 300.0, 1120.0, 760.0), by), rect(460.0, 160.0, 1360.0, 900.0));
    }

    #[test]
    fn the_window_under_the_picture_never_sticks_out() {
        let small = rect(700.0, 300.0, 1120.0, 760.0);
        let large = rect(460.0, 160.0, 1360.0, 900.0);
        assert_eq!(shared(small, large), small);
        assert_eq!(shared(large, small), small);
        assert_eq!(shared(rect(0.0, 0.0, 900.0, 400.0), rect(0.0, 0.0, 600.0, 700.0)), rect(0.0, 0.0, 600.0, 400.0));
        assert_eq!(shared(rect(0.0, 0.0, 100.0, 100.0), rect(300.0, 300.0, 100.0, 100.0)).size, NSSize::new(0.0, 0.0));
    }
}
