use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};

use block2::RcBlock;
use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSApplicationActivationOptions, NSEventMask, NSFloatingWindowLevel, NSMainMenuWindowLevel, NSPanel, NSRunningApplication, NSView, NSWindow, NSWindowAnimationBehavior,
    NSWindowCollectionBehavior, NSWindowDidBecomeKeyNotification, NSWindowDidChangeBackingPropertiesNotification, NSWindowDidResignKeyNotification,
    NSWindowStyleMask, NSWindowWillCloseNotification, NSWorkspace,
};
use objc2_foundation::{NSNotificationCenter, NSOperationQueue, NSPoint, NSRect, NSSize};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::{
    front as program_in_front, fullscreen,
    glass::Glass,
    screens::{cursor, from_system, ground, left_button_down},
    signals::{Ears, Watch},
    space::TopSpace,
};
use crate::{
    panel::{Kind, Moment, Tint, Told},
    rules::{
        focus::{Borrowed, Reason},
        front::FrontApp,
        fullscreen::Fullscreen,
        topmost::Note,
    },
    screen::{Pixels, Point},
    shape::{Outline, covers},
};

const ABOVE_THE_MENU_BAR: isize = 3;

struct Inner {
    window: Retained<NSWindow>,
    marker: MainThreadMarker,
    told: Told,
    alive: Cell<bool>,
    through: Cell<bool>,
    ignoring: Cell<Option<bool>>,
    outlines: RefCell<Vec<Outline>>,
    glass: RefCell<Option<Glass>>,
    borrowed: RefCell<Borrowed>,
}

#[derive(Clone)]
pub struct Panel(Rc<Held>);

struct Held {
    inner: Rc<Inner>,
    level: isize,
    _watches: Vec<Watch>,
    _ears: Ears,
    space: Option<TopSpace>,
}

impl Inner {
    fn frame(&self) -> Pixels {
        from_system(self.window.frame(), ground(self.marker))
    }

    fn follow_pointer(&self) {
        if !self.alive.get() {
            return;
        }
        let outlines = self.outlines.borrow();
        let frame = self.frame();
        let on_shape = |at: Point| {
            if outlines.is_empty() { frame.contains(at) } else { covers(&outlines, Point { x: at.x - frame.left, y: at.y - frame.top }) }
        };
        let ignore = self.through.get() || !cursor().is_some_and(on_shape);
        let dragging_out = ignore && self.ignoring.get() == Some(false) && !self.through.get() && left_button_down();
        if self.ignoring.get() != Some(ignore) && !dragging_out {
            self.ignoring.set(Some(ignore));
            self.window.setIgnoresMouseEvents(ignore);
        }
    }
}

fn front() -> Option<isize> {
    NSWorkspace::sharedWorkspace().frontmostApplication().map(|front| front.processIdentifier() as isize)
}

impl Panel {
    pub fn adopt(window: &impl HasWindowHandle, kind: Kind, told: Told) -> std::io::Result<Self> {
        let marker = MainThreadMarker::new().ok_or_else(|| std::io::Error::other("not on the main thread"))?;
        let handle = window.window_handle().map_err(|error| std::io::Error::other(error.to_string()))?;
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return Err(std::io::Error::other("not a Mac window"));
        };
        let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
        let window = view.window().ok_or_else(|| std::io::Error::other("the view is in no window"))?;
        let level = match kind {
            Kind::Island => NSMainMenuWindowLevel + ABOVE_THE_MENU_BAR,
            Kind::Popup => NSMainMenuWindowLevel + ABOVE_THE_MENU_BAR + 1,
            Kind::Pin | Kind::Taskbar => NSFloatingWindowLevel,
        };
        window.setLevel(level);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        window.setStyleMask(window.styleMask() | NSWindowStyleMask::NonactivatingPanel);
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        window.setHasShadow(false);
        window.setHidesOnDeactivate(false);
        window.setAcceptsMouseMovedEvents(true);
        if let Some(panel) = window.downcast_ref::<NSPanel>() {
            panel.setBecomesKeyOnlyIfNeeded(kind.is_quiet());
        }
        let inner = Rc::new(Inner {
            window,
            marker,
            told,
            alive: Cell::new(true),
            through: Cell::new(false),
            ignoring: Cell::new(None),
            outlines: RefCell::default(),
            glass: RefCell::default(),
            borrowed: RefCell::default(),
        });
        let space = (kind == Kind::Island).then(TopSpace::make).flatten().filter(|space| space.hold(inner.window.windowNumber()));
        let watches = watch(&inner);
        let weak = Rc::downgrade(&inner);
        let moved = Rc::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner.follow_pointer();
            }
        });
        let ears = Ears::open(NSEventMask::MouseMoved | NSEventMask::LeftMouseDragged | NSEventMask::LeftMouseUp, moved);
        inner.follow_pointer();
        Ok(Self(Rc::new(Held { inner, level, _watches: watches, _ears: ears, space })))
    }

    pub fn soon(&self, work: impl FnOnce(&Self) + 'static) {
        let waiting = Cell::new(Some((Rc::downgrade(&self.0), work)));
        let block = RcBlock::new(move || {
            if let Some((held, work)) = waiting.take()
                && let Some(panel) = held.upgrade().map(Self)
                && panel.alive()
            {
                work(&panel);
            }
        });
        unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
    }

    #[must_use]
    pub fn alive(&self) -> bool {
        self.0.inner.alive.get()
    }

    #[must_use]
    pub fn scale(&self) -> f32 {
        1.0
    }

    #[must_use]
    pub fn frame(&self) -> Pixels {
        self.0.inner.frame()
    }

    #[must_use]
    pub fn visible(&self) -> bool {
        self.0.inner.window.isVisible()
    }

    #[must_use]
    pub fn in_front(&self) -> bool {
        self.0.inner.window.isKeyWindow()
    }

    pub fn sit_on(&self, _: Option<isize>) {}

    pub fn show(&self, on: bool) {
        if on {
            self.0.inner.window.orderFrontRegardless();
            if let Some(space) = &self.0.space {
                space.hold(self.0.inner.window.windowNumber());
            }
        } else {
            self.0.inner.window.orderOut(None);
        }
    }

    pub fn cloak(&self, on: bool) {
        self.0.inner.window.setAlphaValue(if on { 0.0 } else { 1.0 });
    }

    pub fn place(&self, area: Pixels) {
        let from = NSPoint::new(f64::from(area.left), ground(self.0.inner.marker) - f64::from(area.bottom));
        let size = NSSize::new(f64::from(area.width()), f64::from(area.height()));
        self.0.inner.window.setFrame_display(NSRect::new(from, size), true);
        self.0.inner.follow_pointer();
    }

    #[must_use]
    pub fn inside(&self) -> Pixels {
        self.frame()
    }

    pub fn fit(&self, area: Pixels) {
        self.place(area);
    }

    pub fn move_to(&self, at: Point) {
        self.0.inner.window.setFrameTopLeftPoint(NSPoint::new(f64::from(at.x), ground(self.0.inner.marker) - f64::from(at.y)));
        self.0.inner.follow_pointer();
    }

    pub fn outline(&self, outlines: &[Outline]) {
        self.0.inner.outlines.replace(outlines.to_vec());
        if let Some(glass) = self.0.inner.glass.borrow().as_ref() {
            glass.follow(outlines.first());
        }
        self.0.inner.follow_pointer();
    }

    pub fn pass_through(&self, on: bool) {
        self.0.inner.through.set(on);
        self.0.inner.follow_pointer();
    }

    pub fn topmost(&self, on: bool) -> bool {
        self.0.inner.window.setLevel(if on { self.0.level } else { 0 });
        true
    }

    #[must_use]
    pub fn fullscreen(&self, _never: &[String], before: Fullscreen) -> Fullscreen {
        if self.alive() { fullscreen::look(self.frame(), before) } else { before }
    }

    #[must_use]
    pub fn front_app(&self, before: Option<FrontApp>) -> Option<FrontApp> {
        if self.alive() { program_in_front::app(self.frame(), before) } else { before }
    }

    pub fn hold_top(&self, _rest: bool, _over_top_bar: bool, _at: Duration) -> Option<Note> {
        None
    }

    pub fn glass(&self, tint: Option<Tint>) -> bool {
        let Some(tint) = tint else {
            self.0.inner.glass.replace(None);
            return true;
        };
        if let Some(glass) = self.0.inner.glass.borrow().as_ref() {
            glass.paint(tint);
            return true;
        }
        let Some(glass) = Glass::under(&self.0.inner.window, tint, self.0.inner.marker) else { return false };
        glass.follow(self.0.inner.outlines.borrow().first());
        self.0.inner.glass.replace(Some(glass));
        true
    }

    pub fn take_keyboard(&self, why: Reason) -> bool {
        if why == Reason::Hover && left_button_down() {
            return false;
        }
        self.0.inner.borrowed.borrow_mut().note(why, front().filter(|_| !self.in_front()));
        self.0.inner.window.makeKeyAndOrderFront(None);
        self.in_front()
    }

    pub fn give_back_keyboard(&self, why: Reason) {
        let previous = self.0.inner.borrowed.borrow_mut().take(why);
        if why == Reason::Hover && self.0.inner.borrowed.borrow().holds() || !self.in_front() {
            return;
        }
        self.0.inner.window.resignKeyWindow();
        let previous = previous.or_else(front).and_then(|previous| i32::try_from(previous).ok());
        if let Some(previous) = previous.and_then(NSRunningApplication::runningApplicationWithProcessIdentifier) {
            previous.activateWithOptions(NSApplicationActivationOptions::empty());
        }
    }
}

fn watch(inner: &Rc<Inner>) -> Vec<Watch> {
    let center = NSNotificationCenter::defaultCenter();
    let window: &AnyObject = inner.window.as_ref();
    let on = |name, heard: fn(&Inner)| {
        let weak: Weak<Inner> = Rc::downgrade(inner);
        Watch::on(&center, name, Some(window), move || {
            if let Some(inner) = weak.upgrade() {
                heard(&inner);
            }
        })
    };
    unsafe {
        vec![
            on(NSWindowDidBecomeKeyNotification, |inner| (inner.told)(Moment::Activated)),
            on(NSWindowDidResignKeyNotification, |inner| (inner.told)(Moment::Deactivated)),
            on(NSWindowDidChangeBackingPropertiesNotification, |inner| (inner.told)(Moment::Rescaled(1.0))),
            on(NSWindowWillCloseNotification, |inner| {
                inner.alive.set(false);
                inner.glass.replace(None);
            }),
        ]
    }
}
