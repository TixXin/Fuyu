use std::cell::RefCell;

use app_shell_native::haptic::{HapticStrength, perform_on};
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol},
};

use super::main_thread;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FuyuFakeHapticPerformer"]
    #[ivars = RefCell<Vec<(isize, usize)>>]
    struct FakePerformer;

    unsafe impl NSObjectProtocol for FakePerformer {}

    impl FakePerformer {
        #[unsafe(method(performFeedbackPattern:performanceTime:))]
        fn perform(&self, pattern: isize, time: usize) {
            self.ivars().borrow_mut().push((pattern, time));
        }
    }
);

pub(super) fn perform_on_sends_appkit_patterns_and_ignores_plain_objects() {
    let fake = FakePerformer::alloc(main_thread()).set_ivars(RefCell::default());
    let fake: Retained<FakePerformer> = unsafe { msg_send![super(fake), init] };
    for strength in [
        HapticStrength::Light,
        HapticStrength::Medium,
        HapticStrength::Strong,
    ] {
        assert!(perform_on(&fake, strength));
    }
    assert_eq!(*fake.ivars().borrow(), [(1, 1), (0, 1), (2, 1)]);

    let plain = NSObject::new();
    assert!(!perform_on(&plain, HapticStrength::Light));
}
