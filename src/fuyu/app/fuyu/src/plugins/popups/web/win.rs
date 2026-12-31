use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, WindowHandle};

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

pub fn show_to_readers(_: &wry::WebView) {}

pub fn hide_from_readers(_: &wry::WebView) {}
