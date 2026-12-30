mod blocks;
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
use blocks::{Move, Spot, moves};
use picture::Picture;
use slide::{Ring, Slide};

const ROUND: f64 = 30.0;
const EDGE: f64 = 2.0;
const DRAWS_TO_SETTLE: usize = 3;
const TRIES: usize = 15;
const BETWEEN_TRIES: Duration = Duration::from_millis(3);
const SHADOW_LATE_BY: f64 = 1.08;
const BEHIND_THE_WALLPAPER: NSWindowLevel = -2_147_483_640;
const SOON: [f64; 2] = [0.0, 0.3];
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
    pub fn is_free(&self) -> bool {
        self.0.window.load().is_some_and(|window| is_free(&window))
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
        if let Some((stage, window)) = self.0.stage.borrow().as_ref().zip(self.0.window.load()) && is_free(&window) && window.frame() != stage.to {
            window.setFrame_display(stage.to, true);
            settle(&window);
        }
    }

    pub fn fade(&self, length: Duration) {
        if let Some(stage) = self.0.stage.borrow_mut().as_mut() {
            stage.leaves = true;
            stage.wear_shadow(false);
            quietly(|| fade(&stage.content, 0.0, CACurrentMediaTime(), length.as_secs_f64()));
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
        let [ground, content, ruler] = std::array::from_fn(|_| CALayer::new());
        view.setLayer(Some(&ground));
        view.setWantsLayer(true);
        let mut stage = Self {
            window: Weak::new(window), cover, content, ring: Ring::around(&picture), ruler, slides: Vec::new(), to: frame,
            had_shadow: window.hasShadow(), leaves: false,
        };
        let at = stage.inside(frame);
        quietly(|| {
            for layer in [&stage.ruler, &stage.ring.layer, &stage.content] {
                ground.addSublayer(layer);
            }
            stage.ring.layer.setFrame(stage.ring.place(at));
            stage.ring.layer.setOpacity(0.0);
            stage.content.setMasksToBounds(true);
            stage.content.setCornerRadius(ROUND - EDGE);
            clip(&stage.content, within(at));
            stage.ruler.setFrame(at);
            let slide = Slide::cut(&picture, still);
            slide.each(|layer, place| layer.setFrame(place(at)));
            clip(&slide.pane, slide.view(at));
            for block in &slide.blocks {
                block.layer.setFrame(block.spot.inside(at));
            }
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
        let shown = shown(&self.ruler);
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
        if both != frame {
            window.setFrame_display(both, true);
            CATransaction::flush();
        }
        let picture = if frame == to { None } else if both == to { fresh(window) } else { unseen(window, to) };
        if picture.is_none() && frame != to {
            return false;
        }
        self.to = to;
        let next = picture.map(|picture| Slide::cut(&picture, still));
        let (from, there) = (self.inside(now), self.inside(to));
        let steps = next.as_ref().map(|next| self.steps(next, from, there));
        let way = Way { began: CACurrentMediaTime(), pace };
        let whole = pace.length.as_secs_f64();
        let fades = |layer: &CALayer, [after, length]: [f64; 2], to: f32| fade(layer, to, way.began + whole * after, whole * length);
        quietly(|| {
            way.take(&self.ruler, from, there);
            way.clip(&self.content, within(from), within(there));
            way.take(&self.ring.layer, self.ring.place(from), self.ring.place(there));
            for slide in self.slides.iter().chain(&next) {
                slide.each(|layer, place| way.take(layer, place(from), place(there)));
                way.clip(&slide.pane, slide.view(from), slide.view(there));
            }
            let Some((next, (leaving, coming))) = next.zip(steps) else { return };
            if let Some((last, older)) = self.slides.split_last() {
                for slide in older {
                    fades(&slide.group, SOON, 0.0);
                }
                for (layer, is_sheet) in last.backs() {
                    if is_sheet { layer.setOpacity(0.0) } else { fades(layer, SOON, 0.0) }
                }
                for (block, Move { from: start, to: end, fade }) in last.blocks.iter().zip(leaving) {
                    way.take(&block.layer, start.inside(from), end.inside(there));
                    if let Some(fade) = fade {
                        fades(&block.layer, fade, 0.0);
                    }
                }
            }
            for (block, Move { from: start, to: end, fade }) in next.blocks.iter().zip(coming) {
                way.take(&block.layer, start.inside(from), end.inside(there));
                if let Some(fade) = fade {
                    block.layer.setOpacity(0.0);
                    fades(&block.layer, fade, 1.0);
                }
            }
            self.lay(next);
        });
        CATransaction::flush();
        true
    }

    fn steps(&self, next: &Slide, from: NSRect, there: NSRect) -> (Vec<Move>, Vec<Move>) {
        let old = self.slides.last().map_or(&[][..], |slide| &slide.blocks);
        let now: Vec<_> = old.iter().map(|block| Spot::of(shown(&block.layer), from)).collect();
        moves(old, &now, &next.blocks, [from, there].map(Slide::floor))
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

fn is_free(window: &NSWindow) -> bool {
    !window.isMiniaturized() && !window.styleMask().contains(NSWindowStyleMask::FullScreen)
}

fn quietly(work: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    work();
    CATransaction::commit();
}

fn settle(window: &NSWindow) {
    let Some(content) = window.contentView() else { return };
    let layers: Vec<_> = content.subviews().iter().filter_map(|view| view.layer()).chain(content.layer()).collect();
    for _ in 0..DRAWS_TO_SETTLE {
        CATransaction::flush();
        for layer in &layers {
            layer.setNeedsDisplay();
            layer.displayIfNeeded();
        }
    }
    CATransaction::flush();
}

fn fresh(window: &NSWindow) -> Option<Picture> {
    settle(window);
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

fn shown(layer: &CALayer) -> NSRect {
    unsafe { layer.presentationLayer() }.map_or_else(|| layer.frame(), |layer| layer.frame())
}

fn clip(layer: &CALayer, at: NSRect) {
    layer.setBounds(at);
    layer.setPosition(NSPoint::new(at.origin.x + at.size.width / 2.0, at.origin.y + at.size.height / 2.0));
}

fn within(window: NSRect) -> NSRect {
    moved(window, Edges { left: EDGE, top: EDGE, right: -EDGE, bottom: -EDGE })
}

struct Way {
    began: f64,
    pace: Pace,
}

impl Way {
    fn take(&self, layer: &CALayer, from: NSRect, to: NSRect) {
        self.change(layer, |at| layer.setFrame(at), from, to);
    }

    fn clip(&self, layer: &CALayer, from: NSRect, to: NSRect) {
        self.change(layer, |at| clip(layer, at), from, to);
    }

    fn change(&self, layer: &CALayer, put: impl Fn(NSRect), from: NSRect, to: NSRect) {
        put(from);
        let (bounds, position) = unsafe { (NSValue::valueWithRect(layer.bounds()), NSValue::valueWithPoint(layer.position())) };
        put(to);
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

fn fade(layer: &CALayer, to: f32, began: f64, length: f64) {
    if layer.opacity() == to {
        return;
    }
    let from = NSNumber::new_f32(layer.opacity());
    layer.setOpacity(to);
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
