use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    panic::{self, AssertUnwindSafe},
    ptr,
};

use objc2::{
    define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool, NSObject, Sel},
    sel, DeclaredClass, MainThreadOnly,
};
use objc2_foundation::{MainThreadMarker, NSObjectProtocol};

struct DelegateIvars {
    original: Option<Retained<AnyObject>>,
    on_terminate: Box<dyn Fn() -> bool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FuyuWebViewCrashDelegate"]
    #[ivars = DelegateIvars]
    struct WebViewCrashDelegate;

    unsafe impl NSObjectProtocol for WebViewCrashDelegate {}

    impl WebViewCrashDelegate {
        #[unsafe(method(respondsToSelector:))]
        fn responds_to_selector(&self, selector: Sel) -> Bool {
            if selector == sel!(webViewWebContentProcessDidTerminate:) {
                return Bool::YES;
            }
            if let Some(original) = self.ivars().original.as_deref() {
                return unsafe { msg_send![original, respondsToSelector: selector] };
            }
            unsafe { msg_send![super(self), respondsToSelector: selector] }
        }

        #[unsafe(method(forwardingTargetForSelector:))]
        fn forwarding_target(&self, selector: Sel) -> *const AnyObject {
            if selector == sel!(webViewWebContentProcessDidTerminate:) {
                return ptr::null();
            }
            match self.ivars().original.as_deref() {
                Some(original) => original as *const AnyObject,
                None => ptr::null(),
            }
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn web_content_process_did_terminate(&self, webview: &AnyObject) {
            if let Some(original) = self.ivars().original.as_deref() {
                let handles: bool = unsafe { msg_send![original, respondsToSelector: sel!(webViewWebContentProcessDidTerminate:)] };
                if handles {
                    let _: () = unsafe { msg_send![original, webViewWebContentProcessDidTerminate: webview] };
                }
            }
            let should_reload = panic::catch_unwind(AssertUnwindSafe(|| (self.ivars().on_terminate)())).unwrap_or(false);
            if should_reload {
                let _: Option<Retained<AnyObject>> = unsafe { msg_send![webview, reload] };
            }
        }
    }
);

thread_local! {
    static DELEGATES: RefCell<HashMap<usize, Retained<WebViewCrashDelegate>>> = RefCell::new(HashMap::new());
}

pub(crate) fn watch(webview: *mut c_void, on_terminate: impl Fn() -> bool + 'static) -> Result<usize, &'static str> {
    let mtm = MainThreadMarker::new().ok_or("not on main thread")?;
    let id = webview as usize;
    if id == 0 {
        return Err("no WKWebView");
    }
    if DELEGATES.with(|slot| slot.borrow().contains_key(&id)) {
        return Ok(id);
    }
    let view = unsafe { webview.cast::<AnyObject>().as_ref() }.ok_or("no WKWebView")?;
    let original: Option<Retained<AnyObject>> = unsafe { msg_send![view, navigationDelegate] };
    let allocated = mtm.alloc::<WebViewCrashDelegate>().set_ivars(DelegateIvars {
        original,
        on_terminate: Box::new(on_terminate),
    });
    let delegate: Retained<WebViewCrashDelegate> = unsafe { msg_send![super(allocated), init] };
    let _: () = unsafe { msg_send![view, setNavigationDelegate: &*delegate] };
    DELEGATES.with(|slot| {
        slot.borrow_mut().insert(id, delegate);
    });
    Ok(id)
}

pub(crate) fn forget(id: usize) {
    DELEGATES.with(|slot| {
        slot.borrow_mut().remove(&id);
    });
}
