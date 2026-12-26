#[cfg(target_os = "macos")]
mod notice {
    use std::{
        ffi::c_void,
        ptr,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::{Duration, Instant},
    };

    use app_system_input::hotkey::Notice;
    use objc2::{
        msg_send,
        rc::{Retained, autoreleasepool},
        runtime::{AnyClass, AnyObject},
    };
    use objc2_foundation::NSString;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFRunLoopDefaultMode: *const c_void;
        fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, after_source: u8) -> i32;
    }

    fn pump_until(limit: Duration, done: impl Fn() -> bool) {
        let deadline = Instant::now() + limit;
        while !done() && Instant::now() < deadline {
            unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.02, 0) };
        }
    }

    pub fn is_heard_while_another_app_is_in_front() {
        autoreleasepool(|_| {
            let name = format!("com.fuyu.test.layout.{}", std::process::id());
            let heard = Arc::new(AtomicBool::new(false));
            let flag = Arc::clone(&heard);
            let _notice = Notice::watch(
                &name,
                Arc::new(move || flag.store(true, Ordering::SeqCst)),
            );
            let class = AnyClass::get(c"NSDistributedNotificationCenter").unwrap();
            let center: Retained<AnyObject> = unsafe { msg_send![class, defaultCenter] };
            let _: () = unsafe { msg_send![&*center, setSuspended: true] };
            let _: () = unsafe {
                msg_send![
                    &*center,
                    postNotificationName: &*NSString::from_str(&name),
                    object: ptr::null::<AnyObject>(),
                    userInfo: ptr::null::<AnyObject>(),
                    options: 0usize
                ]
            };
            pump_until(Duration::from_secs(5), || heard.load(Ordering::SeqCst));
            assert!(
                heard.load(Ordering::SeqCst),
                "the change was held back until Fuyu is in front"
            );
        });
        println!("test a_layout_change_is_heard_while_another_app_is_in_front ... ok");
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    notice::is_heard_while_another_app_is_in_front();
}
