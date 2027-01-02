use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use block2::RcBlock;
use objc2::{
    MainThreadMarker,
    rc::{Retained, Weak as WeakObject},
};
use objc2_app_kit::{NSApplication, NSPanel, NSWindow, NSWindowDidBecomeKeyNotification, NSWindowWillCloseNotification};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSOperationQueue};

use super::signals::Watch;
use crate::rules::mac::KeyHolder;

type Leave = Box<dyn FnOnce(KeyHolder)>;

pub(super) struct Keyboard {
    me: Weak<Keyboard>,
    marker: MainThreadMarker,
    typed_in: RefCell<Vec<WeakObject<NSWindow>>>,
    takes: Cell<u64>,
    passed_on: Cell<bool>,
    closed_while_typing: Cell<Option<u64>>,
    leave: RefCell<Option<Leave>>,
    _watches: Vec<Watch>,
}

thread_local! {
    static KEYBOARD: RefCell<Option<Rc<Keyboard>>> = const { RefCell::new(None) };
}

pub(super) fn soon(work: impl FnOnce() + 'static) {
    let waiting = Cell::new(Some(work));
    let block = RcBlock::new(move || {
        if let Some(work) = waiting.take() {
            work();
        }
    });
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

fn is_ordinary(window: &NSWindow) -> bool {
    window.downcast_ref::<NSPanel>().is_none()
}

fn is_only_a_borrower(window: &NSWindow) -> bool {
    window.downcast_ref::<NSPanel>().map_or_else(|| !window.canBecomeMainWindow(), NSPanel::becomesKeyOnlyIfNeeded)
}

fn may_type_again(window: &NSWindow) -> bool {
    window.isVisible() && window.canBecomeKeyWindow() && window.isOnActiveSpace()
}

pub(super) fn key_holder(app: &NSApplication) -> KeyHolder {
    match app.keyWindow() {
        None => KeyHolder::Nobody,
        Some(key) if is_ordinary(&key) => KeyHolder::Window,
        Some(_) => KeyHolder::Panel,
    }
}

impl Keyboard {
    pub(super) fn follow(marker: MainThreadMarker) -> Rc<Self> {
        KEYBOARD.with_borrow_mut(|followed| Rc::clone(followed.get_or_insert_with(|| Self::new(marker))))
    }

    fn new(marker: MainThreadMarker) -> Rc<Self> {
        let center = NSNotificationCenter::defaultCenter();
        let keyboard = Rc::new_cyclic(|me: &Weak<Self>| {
            let on = |name, heard: fn(&Self, &NSWindow)| {
                let me = me.clone();
                Watch::told(&center, name, None, move |told: &NSNotification| {
                    let window = told.object().and_then(|object| object.downcast::<NSWindow>().ok());
                    if let (Some(keyboard), Some(window)) = (me.upgrade(), window) {
                        heard(&keyboard, &window);
                    }
                })
            };
            Self {
                me: me.clone(),
                marker,
                typed_in: RefCell::default(),
                takes: Cell::new(0),
                passed_on: Cell::new(false),
                closed_while_typing: Cell::new(None),
                leave: RefCell::default(),
                _watches: unsafe { vec![on(NSWindowDidBecomeKeyNotification, Self::became_key), on(NSWindowWillCloseNotification, Self::closes)] },
            }
        });
        if let Some(key) = NSApplication::sharedApplication(marker).keyWindow() {
            keyboard.became_key(&key);
        }
        keyboard
    }

    fn became_key(&self, window: &NSWindow) {
        if !window.isKeyWindow() {
            return;
        }
        if !self.passed_on.get() {
            self.taken_by(window);
        } else if is_ordinary(window) {
            self.remember(window);
        }
    }

    fn remember(&self, window: &NSWindow) {
        if !is_only_a_borrower(window) {
            self.forget(window);
            self.typed_in.borrow_mut().push(WeakObject::from(window));
        }
    }

    fn closes(&self, window: &NSWindow) {
        if is_ordinary(window) {
            self.closed_while_typing.set(window.isKeyWindow().then(|| self.takes.get()));
        }
        self.forget(window);
        self.passed_on.set(true);
        self.when_closed(|keyboard| keyboard.passed_on.set(false));
    }

    fn when_closed(&self, first: impl FnOnce(&Self) + 'static) {
        let me = self.me.clone();
        soon(move || {
            if let Some(keyboard) = me.upgrade() {
                first(&keyboard);
                keyboard.leave_if_closed();
            }
        });
    }

    fn windows(&self) -> Vec<Retained<NSWindow>> {
        self.typed_in.borrow().iter().filter_map(WeakObject::load).collect()
    }

    pub(super) fn forget(&self, window: &NSWindow) {
        self.typed_in.borrow_mut().retain(|one| one.load().is_some_and(|one| !std::ptr::eq(&*one, window)));
    }

    pub(super) fn taken_by(&self, window: &NSWindow) {
        self.takes.set(self.takes.get() + 1);
        self.remember(window);
    }

    pub(super) fn passing_it_on(&self, work: impl FnOnce()) {
        let before = self.passed_on.replace(true);
        work();
        self.passed_on.set(before);
    }

    pub(super) fn heir_of(&self, giver: &NSWindow) -> Option<Retained<NSWindow>> {
        let mut windows = self.windows();
        let last = windows.pop()?;
        if !std::ptr::eq(&*last, giver) && may_type_again(&last) {
            return Some(last);
        }
        windows.into_iter().rev().find(|window| is_ordinary(window) && may_type_again(window))
    }

    pub(super) fn hand_to(&self, heir: &NSWindow) {
        let (me, heir, planned) = (self.me.clone(), WeakObject::from(heir), self.takes.get());
        soon(move || {
            let Some((keyboard, heir)) = me.upgrade().zip(heir.load()) else { return };
            let active = NSApplication::sharedApplication(keyboard.marker).isActive();
            if active && keyboard.takes.get() == planned && may_type_again(&heir) {
                heir.makeKeyWindow();
            }
        });
    }

    pub(super) fn stay(&self) {
        self.leave.take();
    }

    pub(super) fn leave_when_closed(&self, leave: impl FnOnce(KeyHolder) + 'static) {
        self.leave.replace(Some(Box::new(leave)));
        self.when_closed(|_| {});
    }

    fn leave_if_closed(&self) {
        if self.windows().iter().any(|window| is_ordinary(window) && window.isVisible()) {
            return;
        }
        if let Some(leave) = self.leave.take() {
            let nobody_chose_since = self.closed_while_typing.take() == Some(self.takes.get());
            leave(if nobody_chose_since { KeyHolder::Window } else { KeyHolder::Panel });
        }
    }
}
