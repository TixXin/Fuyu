use tauri::WebviewWindow;

#[derive(Default)]
pub(super) struct CardLayer;

impl CardLayer {
    pub(super) fn keep_above(&mut self, _overlay: &WebviewWindow, _island: &WebviewWindow) {}
}
