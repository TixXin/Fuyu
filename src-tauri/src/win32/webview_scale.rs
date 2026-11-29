use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Controller, ICoreWebView2Controller3};
use windows::{core::Interface, Win32::System::Registry::HKEY_CURRENT_USER};

use super::registry;

const ACCESSIBILITY_KEY: &str = r"Software\Microsoft\Accessibility";

pub(crate) fn text_scale_percent() -> Option<u32> {
    registry::read_u32(HKEY_CURRENT_USER, ACCESSIBILITY_KEY, "TextScaleFactor")
}

pub(crate) fn pin(controller: &ICoreWebView2Controller, monitor: f64, text: f64) -> Result<(), String> {
    let zoom = unsafe { controller.SetZoomFactor(1.0 / text) }
        .map_err(|error| format!("Could not offset the system text size with the zoom factor: {error}"));
    let rasterization = if zoom.is_ok() { monitor * text } else { monitor };
    let controller = controller
        .cast::<ICoreWebView2Controller3>()
        .map_err(|error| format!("This WebView2 runtime cannot set the rasterization scale: {error}"))?;
    unsafe { controller.SetShouldDetectMonitorScaleChanges(false) }
        .map_err(|error| format!("Could not stop the WebView following the system scale: {error}"))?;
    unsafe { controller.SetRasterizationScale(rasterization) }
        .map_err(|error| format!("Could not set the WebView scale: {error}"))?;
    zoom
}
