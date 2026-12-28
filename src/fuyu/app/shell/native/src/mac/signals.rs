use std::{cell::RefCell, ptr::NonNull, rc::Rc};

use block2::RcBlock;
use objc2::{
    ClassType, MainThreadMarker, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDidBecomeActiveNotification, NSApplicationDidChangeScreenParametersNotification,
    NSApplicationDidResignActiveNotification, NSApplicationWillTerminateNotification, NSEvent, NSEventMask, NSEventType, NSNormalWindowLevel, NSSystemColorsDidChangeNotification, NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification, NSWorkspaceActiveSpaceDidChangeNotification,
    NSWorkspaceDidActivateApplicationNotification, NSWorkspaceDidWakeNotification, NSWorkspaceWillPowerOffNotification,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSNotificationName, NSPoint};

use super::screens::cursor;
use crate::{
    panel::{Moment, Press, Presses, Told},
    rules::mac::LeftButton,
    screen::Point,
};

pub(super) struct Watch {
    center: Retained<NSNotificationCenter>,
    token: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl Watch {
    pub(super) fn on(center: &Retained<NSNotificationCenter>, name: &NSNotificationName, from: Option<&AnyObject>, heard: impl Fn() + 'static) -> Self {
        Self::told(center, name, from, move |_| heard())
    }

    pub(super) fn told(
        center: &Retained<NSNotificationCenter>,
        name: &NSNotificationName,
        from: Option<&AnyObject>,
        heard: impl Fn(&NSNotification) + 'static,
    ) -> Self {
        let block = RcBlock::new(move |told: NonNull<NSNotification>| heard(unsafe { told.as_ref() }));
        let token = unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), from, None, &block) };
        Self { center: center.clone(), token }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let token: &AnyObject = self.token.as_ref();
        unsafe { self.center.removeObserver(token) };
    }
}

pub(super) fn moved_to(at: NSPoint, window: isize) -> Option<Retained<NSEvent>> {
    unsafe {
        msg_send![
            NSEvent::class(),
            mouseEventWithType: NSEventType::MouseMoved,
            location: at,
            modifierFlags: NSEvent::modifierFlags_class(),
            timestamp: 0.0f64,
            windowNumber: window,
            context: None::<&AnyObject>,
            eventNumber: 0isize,
            clickCount: 0isize,
            pressure: 0.0f32
        ]
    }
}

type Heard = Rc<dyn Fn(&NSEvent, bool)>;

fn left_button(kind: NSEventType) -> LeftButton {
    match kind {
        NSEventType::LeftMouseDown => LeftButton::Pressed,
        NSEventType::LeftMouseDragged => LeftButton::Dragged,
        NSEventType::LeftMouseUp | NSEventType::MouseMoved => LeftButton::Up,
        _ => LeftButton::Untold,
    }
}

pub(super) struct Ears(Vec<Retained<AnyObject>>);

impl Ears {
    pub(super) fn open(mask: NSEventMask, heard: Rc<dyn Fn()>) -> Self {
        Self::open_events(mask, Rc::new(move |_, _| heard()))
    }

    pub(super) fn open_pointer(heard: Rc<dyn Fn(LeftButton, Option<isize>)>) -> Self {
        let mask = NSEventMask::MouseMoved
            | NSEventMask::LeftMouseDown
            | NSEventMask::LeftMouseDragged
            | NSEventMask::LeftMouseUp
            | NSEventMask::RightMouseDragged
            | NSEventMask::RightMouseUp;
        Self::open_events(mask, Rc::new(move |event: &NSEvent, local: bool| {
            let window = local.then(|| event.windowNumber());
            heard(left_button(event.r#type()), window);
        }))
    }

    fn open_events(mask: NSEventMask, heard: Heard) -> Self {
        let elsewhere = Rc::clone(&heard);
        let outside = RcBlock::new(move |event: NonNull<NSEvent>| elsewhere(unsafe { event.as_ref() }, false));
        let inside = RcBlock::new(move |event: NonNull<NSEvent>| {
            heard(unsafe { event.as_ref() }, true);
            event.as_ptr()
        });
        let outside = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &outside);
        let inside = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &inside) };
        Self(outside.into_iter().chain(inside).collect())
    }

    pub(super) fn whole(&self) -> bool {
        self.0.len() == 2
    }
}

impl Drop for Ears {
    fn drop(&mut self) {
        for ear in &self.0 {
            unsafe { NSEvent::removeMonitor(ear) };
        }
    }
}

pub struct Signals {
    told: Told,
    presses: Rc<Presses>,
    ears: RefCell<Option<Ears>>,
    _watches: Vec<Watch>,
}

fn came_to_the_front(marker: MainThreadMarker) {
    let key = NSApplication::sharedApplication(marker).keyWindow();
    let by = match key.map(|window| window.level()) {
        None => "no window",
        Some(level) if level == NSNormalWindowLevel => "a plain window",
        Some(_) => "the island or a panel",
    };
    log::info!("in front now, the keyboard is with {by}");
}

impl Signals {
    pub fn listen(told: Told) -> std::io::Result<Self> {
        let marker = MainThreadMarker::new().ok_or_else(|| std::io::Error::other("not on the main thread"))?;
        NSApplication::sharedApplication(marker).setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        let usual = NSNotificationCenter::defaultCenter();
        let shared = NSWorkspace::sharedWorkspace().notificationCenter();
        let watch = |center, name, moment: Moment| {
            let told = Rc::clone(&told);
            Watch::on(center, name, None, move || told(moment))
        };
        let space_told = Rc::clone(&told);
        let watches = unsafe {
            vec![
                Watch::on(&usual, NSApplicationDidBecomeActiveNotification, None, move || came_to_the_front(marker)),
                Watch::on(&usual, NSApplicationDidResignActiveNotification, None, || log::info!("no longer in front")),
                watch(&usual, NSApplicationDidChangeScreenParametersNotification, Moment::ScreensChanged),
                watch(&usual, NSApplicationWillTerminateNotification, Moment::SessionOver),
                watch(&usual, NSSystemColorsDidChangeNotification, Moment::ComfortChanged),
                watch(&shared, NSWorkspaceDidWakeNotification, Moment::Resumed),
                Watch::on(&shared, NSWorkspaceActiveSpaceDidChangeNotification, None, move || {
                    space_told(Moment::FrontChanged);
                    space_told(Moment::SpaceChanged);
                }),
                watch(&shared, NSWorkspaceDidActivateApplicationNotification, Moment::FrontChanged),
                watch(&shared, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification, Moment::ComfortChanged),
                watch(&shared, NSWorkspaceWillPowerOffNotification, Moment::SessionEnding),
            ]
        };
        Ok(Self { told, presses: Rc::new(Presses::new()), ears: RefCell::default(), _watches: watches })
    }

    pub fn follow_presses(&self, on: bool) -> bool {
        self.presses.follow(on, |watch| {
            let Some(watch) = watch else {
                self.ears.take();
                return true;
            };
            let told = Rc::clone(&self.told);
            let presses = Rc::clone(&self.presses);
            let pressed = Rc::new(move || {
                if let Some((current, target)) = presses.current()
                    && current == watch
                    && let Some(at) = cursor()
                {
                    told(watch.pressed(at, target));
                }
            });
            let ears = Ears::open(NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown, pressed);
            if !ears.whole() {
                return false;
            }
            self.ears.replace(Some(ears));
            true
        })
    }

    pub fn retarget_presses(&self) {
        self.presses.retarget();
    }

    pub fn press_position(&self, press: Press) -> Option<Point> {
        self.presses.position(press)
    }
}
