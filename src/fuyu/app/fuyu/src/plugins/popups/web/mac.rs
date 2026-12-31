use objc2::{msg_send, rc::Retained, runtime::AnyObject};
use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, WindowHandle};
use wry::{WebView, WebViewExtMacOS};

pub struct Parent(RawWindowHandle);

impl Parent {
    pub fn of(window: &gpui::Window) -> Option<Self> {
        HasWindowHandle::window_handle(window).ok().map(|handle| Self(handle.as_raw()))
    }
}

impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        Ok(unsafe { WindowHandle::borrow_raw(self.0) })
    }
}

pub fn hide_from_readers(view: &WebView) {
    let page = view.webview();
    unsafe {
        let window: Option<Retained<AnyObject>> = msg_send![&*page, window];
        let Some(window) = window else { return };
        let () = msg_send![&*window, setAccessibilityChildren: None::<&AnyObject>];
        let () = msg_send![&*page, setAccessibilityParent: None::<&AnyObject>];
    }
}

pub fn show_to_readers(view: &WebView) {
    let page = view.webview();
    unsafe {
        let window: Option<Retained<AnyObject>> = msg_send![&*page, window];
        let Some(window) = window else { return };
        let there: Option<Retained<AnyObject>> = msg_send![&*window, accessibilityChildren];
        let Some(there) = there else { return };
        let all: Retained<AnyObject> = msg_send![&*there, arrayByAddingObject: &*page];
        let () = msg_send![&*page, setAccessibilityParent: &*window];
        let () = msg_send![&*window, setAccessibilityChildren: &*all];
    }
}
