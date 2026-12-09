use tauri::{AppHandle, Runtime, Webview, WebviewWindow};

pub(crate) fn hidden<R: Runtime>(_window: &WebviewWindow<R>) {}

pub(crate) fn hidden_auxiliary(_window: &WebviewWindow) {}

pub(crate) fn hidden_island(_window: &WebviewWindow) {}

pub(crate) fn showing<R: Runtime>(_window: &WebviewWindow<R>) {}

pub(crate) fn wake(_app: &AppHandle, _label: &str) {}

pub(crate) fn wake_window(_window: &WebviewWindow) {}

pub(crate) fn forget(_label: &str) {}

pub(crate) fn page_loaded<R: Runtime>(_webview: &Webview<R>) {}
