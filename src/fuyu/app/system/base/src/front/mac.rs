use std::{
    ptr::NonNull,
    sync::{
        Arc,
        atomic::{AtomicI32, Ordering},
    },
};

use block2::RcBlock;
use objc2::{rc::{Retained, autoreleasepool}, runtime::ProtocolObject};
use objc2_app_kit::{
    NSRunningApplication, NSWorkspace, NSWorkspaceApplicationKey,
    NSWorkspaceDidActivateApplicationNotification, NSWorkspaceDidDeactivateApplicationNotification,
};
use objc2_foundation::{NSNotification, NSNotificationName, NSObjectProtocol};

const NOT_KNOWN: i32 = 0;

struct Front(AtomicI32);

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

struct Token(Retained<ProtocolObject<dyn NSObjectProtocol>>);

unsafe impl Send for Token {}

impl Drop for Token {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            let center = NSWorkspace::sharedWorkspace().notificationCenter();
            unsafe { center.removeObserver((*self.0).as_ref()) };
        });
    }
}

fn hear(front: Arc<Front>, name: &NSNotificationName, heard: fn(&Front, i32)) -> Token {
    let block = RcBlock::new(move |told: NonNull<NSNotification>| {
        let info = unsafe { told.as_ref() }.userInfo();
        let app = info.and_then(|info| info.objectForKey(unsafe { NSWorkspaceApplicationKey }));
        if let Some(app) = app.and_then(|app| app.downcast::<NSRunningApplication>().ok()) {
            heard(&front, app.processIdentifier());
        }
    });
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let token = unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
    };
    Token(token)
}

pub struct Watch {
    front: Arc<Front>,
    _tokens: [Token; 2],
}

impl Watch {
    pub fn process(&self) -> Option<i32> {
        self.front.process(process)
    }
}

pub fn follow() -> Watch {
    let front = Arc::new(Front(AtomicI32::new(NOT_KNOWN)));
    let tokens = autoreleasepool(|_| {
        let came = unsafe { NSWorkspaceDidActivateApplicationNotification };
        let went = unsafe { NSWorkspaceDidDeactivateApplicationNotification };
        [
            hear(front.clone(), came, Front::came),
            hear(front.clone(), went, Front::went),
        ]
    });
    Watch { front, _tokens: tokens }
}

fn ask_everyone() -> Option<i32> {
    let running = NSWorkspace::sharedWorkspace().runningApplications();
    let active = running.iter().find(|app| app.isActive());
    active
        .map(|app| app.processIdentifier())
        .filter(|process| *process > NOT_KNOWN)
}

pub fn process() -> Option<i32> {
    autoreleasepool(|_| ask_everyone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nobody_is_asked() -> Option<i32> {
        panic!("the answer is known")
    }

    #[test]
    fn the_last_user_releases_both_workspace_callbacks() {
        let front = autoreleasepool(|_| {
            let watch = follow();
            let front = Arc::downgrade(&watch.front);
            assert!(front.strong_count() >= 3);
            drop(watch);
            front
        });
        assert!(front.upgrade().is_none());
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
