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

pub struct Readers {
    window: Retained<AnyObject>,
    before: Retained<AnyObject>,
}

impl Readers {
    pub fn show(view: &WebView) -> Option<Self> {
        let page = view.webview();
        unsafe {
            let window: Option<Retained<AnyObject>> = msg_send![&*page, window];
            let window = window?;
            let before: Option<Retained<AnyObject>> = msg_send![&*window, accessibilityChildren];
            let before = before?;
            let all: Retained<AnyObject> = msg_send![&*before, arrayByAddingObject: &*page];
            let () = msg_send![&*page, setAccessibilityParent: &*window];
            let () = msg_send![&*window, setAccessibilityChildren: &*all];
            Some(Self { window, before })
        }
    }

    pub fn put_back(&self) {
        unsafe {
            let () = msg_send![&*self.window, setAccessibilityChildren: &*self.before];
        }
    }
}

impl Drop for Readers {
    fn drop(&mut self) {
        unsafe {
            let () = msg_send![&*self.window, setAccessibilityChildren: None::<&AnyObject>];
        }
    }
}
