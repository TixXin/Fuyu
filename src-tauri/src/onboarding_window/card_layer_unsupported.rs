use tauri::WebviewWindow;

pub(super) struct CardLayer;

impl CardLayer {
    pub(super) fn new() -> Self {
        Self
    }

    pub(super) fn keep_above(&mut self, _overlay: &WebviewWindow, _island: &WebviewWindow) {}
}
