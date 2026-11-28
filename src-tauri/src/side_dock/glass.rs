use serde::Deserialize;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::AppHandle;

use super::geometry::SideDockEdge;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SideDockGlassFrame {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub radius: f64,
    pub attached: Option<SideDockEdge>,
    pub squircle: bool,
    pub light: bool,
    pub tint: [u8; 3],
    pub intensity: f64,
}

#[tauri::command]
pub fn sync_side_dock_glass(app: AppHandle, edge: SideDockEdge, frame: Option<SideDockGlassFrame>) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        super::glass_macos::sync(&app, edge, frame)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, edge);
        Ok(if frame.is_some() { "css-fallback" } else { "disabled" }.to_string())
    }
}

#[cfg(windows)]
fn slot(edge: SideDockEdge) -> usize {
    match edge {
        SideDockEdge::Left => 0,
        SideDockEdge::Right => 1,
    }
}

#[cfg(windows)]
fn capture_options(window: &tauri::WebviewWindow, blur: f32, saturation: f32) -> crate::island::glass_capture::BlurOptions {
    let scale = window.scale_factor().map(|scale| scale as f32).unwrap_or(1.0);
    crate::island::glass_capture::BlurOptions { blur, scale, saturation }
}

#[cfg(windows)]
#[tauri::command]
pub fn start_side_dock_glass_capture(
    app: AppHandle,
    edge: SideDockEdge,
    on_frame: Channel<InvokeResponseBody>,
    blur: f32,
    saturation: f32,
) -> Result<crate::island::glass_capture::GlassCaptureStart, String> {
    use tauri::Manager;
    let window = app.get_webview_window(edge.label()).ok_or_else(|| format!("{} is not open", edge.label()))?;
    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    let options = capture_options(&window, blur, saturation);
    Ok(crate::island::glass_capture::start_side(slot(edge), hwnd, on_frame, options))
}

#[cfg(not(windows))]
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SideDockCaptureStart {
    started: bool,
    reason: Option<&'static str>,
}

#[cfg(not(windows))]
#[tauri::command]
pub fn start_side_dock_glass_capture(
    _edge: SideDockEdge,
    _on_frame: Channel<InvokeResponseBody>,
    _blur: f32,
    _saturation: f32,
) -> SideDockCaptureStart {
    SideDockCaptureStart { started: false, reason: Some("unsupported") }
}

#[tauri::command]
pub fn set_side_dock_glass_capture_options(app: AppHandle, edge: SideDockEdge, blur: f32, saturation: f32) {
    #[cfg(windows)]
    {
        use tauri::Manager;
        if let Some(window) = app.get_webview_window(edge.label()) {
            crate::island::glass_capture::set_side_options(slot(edge), capture_options(&window, blur, saturation));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app, edge, blur, saturation);
    }
}

#[tauri::command]
pub fn stop_side_dock_glass_capture(app: AppHandle, edge: SideDockEdge) {
    #[cfg(windows)]
    {
        use tauri::Manager;
        let fallback = app.get_webview_window(edge.label()).and_then(|window| window.hwnd().ok());
        crate::island::glass_capture::stop_side(slot(edge), fallback);
    }
    #[cfg(not(windows))]
    {
        let _ = (app, edge);
    }
}
