mod picture;
mod slide;

use std::{cell::RefCell, rc::Rc, time::Duration};

use objc2::{MainThreadMarker, MainThreadOnly, rc::{Retained, Weak}, runtime::AnyObject};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSView, NSWindow, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowLevel,
    NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_foundation::{NSNumber, NSPoint, NSRect, NSSize, NSString, NSValue, ns_string};
use objc2_quartz_core::{CABasicAnimation, CALayer, CAMediaTiming, CAMediaTimingFunction, CACurrentMediaTime, CATransaction, kCAFillModeBackwards};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::{Edges, Pace, Still};
use picture::Picture;
use slide::{Ring, Slide};

const ROUND: f64 = 30.0;
const TRIES: usize = 15;
const BETWEEN_TRIES: Duration = Duration::from_millis(3);
const SHADOW_LATE_BY: f64 = 1.08;
const BEHIND_THE_WALLPAPER: NSWindowLevel = -2_147_483_640;
const AT_ONCE: [f64; 2] = [0.0, 0.4];
const ON_THE_WAY: [f64; 2] = [0.45, 0.4];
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
    content: Retained<CALayer>,
    mask: Retained<CALayer>,
    ring: Ring,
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
            stage.wear_shadow(false);
            quietly(|| vanish(&stage.content, CACurrentMediaTime(), length.as_secs_f64()));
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
        let [ground, content, mask, ruler] = std::array::from_fn(|_| CALayer::new());
        view.setLayer(Some(&ground));
        view.setWantsLayer(true);
        let mut stage = Self {
            window: Weak::new(window), cover, content, mask, ring: Ring::around(&picture), ruler, slides: Vec::new(), to: frame,
            had_shadow: window.hasShadow(), leaves: false,
        };
        let at = stage.inside(frame);
        quietly(|| {
            for layer in [&stage.ruler, &stage.ring.layer, &stage.content] {
                ground.addSublayer(layer);
            }
            stage.ring.layer.setFrame(stage.ring.place(at));
            stage.ring.layer.setOpacity(0.0);
            stage.mask.setBackgroundColor(Some(&NSColor::blackColor().CGColor()));
            stage.mask.setCornerRadius(ROUND);
            unsafe { stage.content.setMask(Some(&stage.mask)) };
            stage.mask.setFrame(at);
            stage.ruler.setFrame(at);
            let slide = Slide::cut(&picture, still);
            slide.each(|layer, place| layer.setFrame(place(at)));
            stage.lay(slide);
        });
        stage.cover.orderWindow_relativeTo(NSWindowOrderingMode::Above, window.windowNumber());
        CATransaction::flush();
        Some(stage)
    }

    fn lay(&mut self, slide: Slide) {
        self.content.insertSublayer_atIndex(&slide.group, 0);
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
        self.wear_shadow(true);
        let older = self.slides.len();
        if both != frame {
            window.setFrame_display(both, true);
            CATransaction::flush();
            if both == to {
                let Some(picture) = fresh(window) else { return false };
                quietly(|| self.lay(Slide::cut(&picture, still)));
            }
        }
        self.to = to;
        let way = Way { from: self.inside(now), to: self.inside(to), began: CACurrentMediaTime(), pace };
        quietly(|| {
            way.take(&self.ruler, |window| window);
            way.take(&self.mask, |window| window);
            way.take(&self.ring.layer, |window| self.ring.place(window));
            for slide in &self.slides {
                slide.each(|layer, place| way.take(layer, place));
            }
            if self.slides.len() > older {
                self.leave_behind(older, &way, AT_ONCE);
            }
        });
        CATransaction::flush();
        if both != to && let Some(picture) = unseen(window, to) {
            let slide = Slide::cut(&picture, still);
            quietly(|| {
                slide.each(|layer, place| way.take(layer, place));
                self.lay(slide);
                self.leave_behind(older, &way, ON_THE_WAY);
            });
            CATransaction::flush();
        }
        true
    }

    fn leave_behind(&self, older: usize, way: &Way, [after, length]: [f64; 2]) {
        let whole = way.pace.length.as_secs_f64();
        for slide in self.slides.iter().take(older) {
            vanish(&slide.group, way.began + whole * after, whole * length);
        }
    }

    fn wear_shadow(&self, on: bool) {
        let (layer, there) = (&self.ring.layer, if on { 1.0 } else { 0.0 });
        if layer.opacity() == there {
            return;
        }
        if let Some(window) = self.window.load() {
            window.setHasShadow(!on && self.had_shadow);
        }
        let frames = self.cover.screen().map_or(60, |screen| screen.maximumFramesPerSecond()).max(30);
        let late = SHADOW_LATE_BY / frames as f64;
        quietly(|| {
            let from = NSNumber::new_f32(layer.opacity());
            layer.setOpacity(there);
            change(layer, ns_string!("opacity"), &from, CACurrentMediaTime() + late, Pace { length: Duration::from_millis(1), curve: EVEN });
        });
        CATransaction::flush();
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if let Some(window) = self.window.load() {
            window.setHasShadow(self.had_shadow);
        }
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

fn fresh(window: &NSWindow) -> Option<Picture> {
    (0..TRIES).find_map(|at| {
        if at > 0 {
            std::thread::sleep(BETWEEN_TRIES);
        }
        Picture::of(window)
    })
}

fn unseen(window: &NSWindow, to: NSRect) -> Option<Picture> {
    let (frame, level) = (window.frame(), window.level());
    window.setLevel(BEHIND_THE_WALLPAPER);
    CATransaction::flush();
    window.setFrame_display(to, true);
    CATransaction::flush();
    let picture = fresh(window);
    window.setFrame_display(frame, true);
    CATransaction::flush();
    window.setLevel(level);
    picture
}

struct Way {
    from: NSRect,
    to: NSRect,
    began: f64,
    pace: Pace,
}

impl Way {
    fn take(&self, layer: &CALayer, place: impl Fn(NSRect) -> NSRect) {
        layer.setFrame(place(self.from));
        let (bounds, position) = unsafe { (NSValue::valueWithRect(layer.bounds()), NSValue::valueWithPoint(layer.position())) };
        layer.setFrame(place(self.to));
        change(layer, ns_string!("bounds"), &bounds, self.began, self.pace);
        change(layer, ns_string!("position"), &position, self.began, self.pace);
    }
}

fn change(layer: &CALayer, path: &'static NSString, from: &AnyObject, began: f64, pace: Pace) {
    let [first_x, first_y, second_x, second_y] = pace.curve;
    let made = CABasicAnimation::animationWithKeyPath(Some(path));
    unsafe { made.setFromValue(Some(from)) };
    made.setBeginTime(began);
    made.setDuration(pace.length.as_secs_f64());
    made.setFillMode(unsafe { kCAFillModeBackwards });
    made.setTimingFunction(Some(&CAMediaTimingFunction::functionWithControlPoints(first_x, first_y, second_x, second_y)));
    layer.addAnimation_forKey(&made, Some(path));
}

fn vanish(layer: &CALayer, began: f64, length: f64) {
    if layer.opacity() == 0.0 {
        return;
    }
    let from = NSNumber::new_f32(layer.opacity());
    layer.setOpacity(0.0);
    change(layer, ns_string!("opacity"), &from, began, Pace { length: Duration::from_secs_f64(length), curve: EVEN });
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
