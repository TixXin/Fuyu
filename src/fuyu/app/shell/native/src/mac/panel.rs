use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};

use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSApplicationActivationOptions, NSEventMask, NSMainMenuWindowLevel, NSPanel, NSRunningApplication, NSView, NSWindow, NSWindowAnimationBehavior,
    NSWindowCollectionBehavior, NSWindowDidBecomeKeyNotification, NSWindowDidChangeBackingPropertiesNotification, NSWindowDidResignKeyNotification,
    NSWindowStyleMask, NSWindowWillCloseNotification, NSWorkspace,
};
use objc2_foundation::{NSNotificationCenter, NSPoint, NSRect, NSSize};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::{
    glass::Glass,
    screens::{cursor, from_system, ground, left_button_down},
    signals::{Ears, Watch},
    space::TopSpace,
};
use crate::{
    panel::{Kind, Moment, Tint, Told},
    rules::{
        focus::{Borrowed, Reason},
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

pub struct Panel {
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
        let level = NSMainMenuWindowLevel + ABOVE_THE_MENU_BAR + isize::from(kind == Kind::Popup);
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
            panel.setBecomesKeyOnlyIfNeeded(true);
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
        Ok(Self { inner, level, _watches: watches, _ears: ears, space })
    }

    #[must_use]
    pub fn alive(&self) -> bool {
        self.inner.alive.get()
    }

    #[must_use]
    pub fn scale(&self) -> f32 {
        1.0
    }

    #[must_use]
    pub fn frame(&self) -> Pixels {
        self.inner.frame()
    }

    #[must_use]
    pub fn visible(&self) -> bool {
        self.inner.window.isVisible()
    }

    #[must_use]
    pub fn in_front(&self) -> bool {
        self.inner.window.isKeyWindow()
    }

    pub fn show(&self, on: bool) {
        if on {
            self.inner.window.orderFrontRegardless();
            if let Some(space) = &self.space {
                space.hold(self.inner.window.windowNumber());
            }
        } else {
            self.inner.window.orderOut(None);
        }
    }

    pub fn cloak(&self, on: bool) {
        self.inner.window.setAlphaValue(if on { 0.0 } else { 1.0 });
    }

    pub fn place(&self, area: Pixels) {
        let from = NSPoint::new(f64::from(area.left), ground(self.inner.marker) - f64::from(area.bottom));
        let size = NSSize::new(f64::from(area.width()), f64::from(area.height()));
        self.inner.window.setFrame_display(NSRect::new(from, size), true);
        self.inner.follow_pointer();
    }

    pub fn move_to(&self, at: Point) {
        self.inner.window.setFrameTopLeftPoint(NSPoint::new(f64::from(at.x), ground(self.inner.marker) - f64::from(at.y)));
        self.inner.follow_pointer();
    }

    pub fn outline(&self, outlines: &[Outline]) {
        self.inner.outlines.replace(outlines.to_vec());
        if let Some(glass) = self.inner.glass.borrow().as_ref() {
            glass.follow(outlines.first());
        }
        self.inner.follow_pointer();
    }

    pub fn pass_through(&self, on: bool) {
        self.inner.through.set(on);
        self.inner.follow_pointer();
    }

    pub fn topmost(&self, on: bool) -> bool {
        self.inner.window.setLevel(if on { self.level } else { 0 });
        true
    }

    pub fn hold_top(&self, _rest: bool, _over_top_bar: bool, _at: Duration) -> Option<Note> {
        None
    }

    pub fn glass(&self, tint: Option<Tint>) -> bool {
        let Some(tint) = tint else {
            self.inner.glass.replace(None);
            return true;
        };
        if let Some(glass) = self.inner.glass.borrow().as_ref() {
            glass.paint(tint);
            return true;
        }
        let Some(glass) = Glass::under(&self.inner.window, tint, self.inner.marker) else { return false };
        glass.follow(self.inner.outlines.borrow().first());
        self.inner.glass.replace(Some(glass));
        true
    }

    pub fn take_keyboard(&self, why: Reason) -> bool {
        if why == Reason::Hover && left_button_down() {
            return false;
        }
        self.inner.borrowed.borrow_mut().note(why, front().filter(|_| !self.in_front()));
        self.inner.window.makeKeyAndOrderFront(None);
        self.in_front()
    }

    pub fn give_back_keyboard(&self, why: Reason) {
        let previous = self.inner.borrowed.borrow_mut().take(why);
        if why == Reason::Hover && self.inner.borrowed.borrow().holds() || !self.in_front() {
            return;
        }
        self.inner.window.resignKeyWindow();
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
