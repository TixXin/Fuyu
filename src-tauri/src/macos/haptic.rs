use objc2::runtime::{AnyClass, AnyObject};
use objc2::{msg_send, sel};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HapticStrength {
    Light,
    Medium,
    Strong,
}

impl HapticStrength {
    pub(crate) fn pattern_id(self) -> isize {
        match self {
            Self::Light => 1,
            Self::Medium => 0,
            Self::Strong => 2,
        }
    }
}

pub(crate) fn perform(strength: HapticStrength) {
    let Some(manager) = AnyClass::get(c"NSHapticFeedbackManager") else {
        return;
    };
    let performer: *mut AnyObject = unsafe { msg_send![manager, defaultPerformer] };
    if performer.is_null() {
        return;
    }
    let responds: bool = unsafe {
        msg_send![performer, respondsToSelector: sel!(performFeedbackPattern:performanceTime:)]
    };
    if !responds {
        return;
    }
    let pattern: isize = strength.pattern_id();
    let performance_time: usize = 1;
    let _: () = unsafe {
        msg_send![performer, performFeedbackPattern: pattern, performanceTime: performance_time]
    };
}
