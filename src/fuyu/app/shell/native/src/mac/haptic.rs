use block2::RcBlock;
use objc2::{
    MainThreadMarker, msg_send,
    runtime::{AnyClass, AnyObject},
    sel,
};
use objc2_foundation::NSOperationQueue;

pub use crate::rules::mac::HapticStrength;

const PERFORMANCE_NOW: usize = 1;

pub fn perform_on(performer: &AnyObject, strength: HapticStrength) -> bool {
    let responds: bool = unsafe {
        msg_send![performer, respondsToSelector: sel!(performFeedbackPattern:performanceTime:)]
    };
    if !responds {
        return false;
    }
    let pattern = strength.pattern_id();
    let _: () = unsafe {
        msg_send![performer, performFeedbackPattern: pattern, performanceTime: PERFORMANCE_NOW]
    };
    true
}

fn perform_now(strength: HapticStrength) {
    let Some(manager) = AnyClass::get(c"NSHapticFeedbackManager") else {
        return;
    };
    let performer: *mut AnyObject = unsafe { msg_send![manager, defaultPerformer] };
    let Some(performer) = (unsafe { performer.as_ref() }) else {
        return;
    };
    let _ = perform_on(performer, strength);
}

pub fn perform(strength: HapticStrength) {
    if MainThreadMarker::new().is_some() {
        perform_now(strength);
        return;
    }
    let block = RcBlock::new(move || perform_now(strength));
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs a live macOS session with the user present"]
    fn default_performer_can_be_asked_for_each_strength() {
        for strength in [
            HapticStrength::Light,
            HapticStrength::Medium,
            HapticStrength::Strong,
        ] {
            perform(strength);
        }
    }
}
