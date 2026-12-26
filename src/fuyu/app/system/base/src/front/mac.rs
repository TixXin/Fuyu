use std::{
    ptr::NonNull,
    sync::{
        Once,
        atomic::{AtomicI32, Ordering},
    },
};

use block2::RcBlock;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{
    NSRunningApplication, NSWorkspace, NSWorkspaceApplicationKey,
    NSWorkspaceDidActivateApplicationNotification, NSWorkspaceDidDeactivateApplicationNotification,
};
use objc2_foundation::{NSNotification, NSNotificationName};

const NOT_KNOWN: i32 = 0;

struct Front(AtomicI32);

static FRONT: Front = Front(AtomicI32::new(NOT_KNOWN));

impl Front {
    fn came(&self, process: i32) {
        self.0.store(process, Ordering::SeqCst);
    }

    fn went(&self, process: i32) {
        self.keep(process, NOT_KNOWN);
    }

    fn keep(&self, before: i32, after: i32) -> i32 {
        let kept = self
            .0
            .compare_exchange(before, after, Ordering::SeqCst, Ordering::SeqCst);
        kept.map_or_else(|now| now, |_| after)
    }

    fn process(&self, ask: impl FnOnce() -> Option<i32>) -> Option<i32> {
        let known = match self.0.load(Ordering::SeqCst) {
            NOT_KNOWN => self.keep(NOT_KNOWN, ask()?),
            known => known,
        };
        (known > NOT_KNOWN).then_some(known)
    }
}

fn hear(name: &NSNotificationName, heard: fn(&Front, i32)) {
    let block = RcBlock::new(move |told: NonNull<NSNotification>| {
        let info = unsafe { told.as_ref() }.userInfo();
        let app = info.and_then(|info| info.objectForKey(unsafe { NSWorkspaceApplicationKey }));
        if let Some(app) = app.and_then(|app| app.downcast::<NSRunningApplication>().ok()) {
            heard(&FRONT, app.processIdentifier());
        }
    });
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let token = unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
    };
    std::mem::forget(token);
}

fn follow() {
    static FOLLOWED: Once = Once::new();
    FOLLOWED.call_once(|| {
        hear(
            unsafe { NSWorkspaceDidActivateApplicationNotification },
            Front::came,
        );
        hear(
            unsafe { NSWorkspaceDidDeactivateApplicationNotification },
            Front::went,
        );
    });
}

fn ask_everyone() -> Option<i32> {
    let running = NSWorkspace::sharedWorkspace().runningApplications();
    let active = running.iter().find(|app| app.isActive());
    active
        .map(|app| app.processIdentifier())
        .filter(|process| *process > NOT_KNOWN)
}

pub fn process() -> Option<i32> {
    autoreleasepool(|_| {
        follow();
        FRONT.process(ask_everyone)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nobody_is_asked() -> Option<i32> {
        panic!("the answer is known")
    }

    #[test]
    fn everyone_is_asked_once_and_the_system_tells_the_rest() {
        let front = Front(AtomicI32::new(NOT_KNOWN));
        assert_eq!(front.process(|| Some(7)), Some(7));
        assert_eq!(front.process(nobody_is_asked), Some(7));
        front.came(9);
        front.went(7);
        assert_eq!(front.process(nobody_is_asked), Some(9));
    }

    #[test]
    fn when_the_front_one_goes_and_nobody_comes_everyone_is_asked_again() {
        let front = Front(AtomicI32::new(NOT_KNOWN));
        front.came(9);
        front.went(9);
        assert_eq!(front.process(|| None), None);
        assert_eq!(front.process(|| Some(5)), Some(5));
    }

    #[test]
    fn what_the_system_says_while_everyone_is_asked_counts() {
        let front = Front(AtomicI32::new(NOT_KNOWN));
        let asked = || {
            front.came(9);
            Some(7)
        };
        assert_eq!(front.process(asked), Some(9));
        assert_eq!(front.process(nobody_is_asked), Some(9));
    }
}
