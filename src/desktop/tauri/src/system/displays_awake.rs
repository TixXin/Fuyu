use fuyu_kernel::system::displays_awake::{self, DISPLAYS_AWAKE_EVENT};
use tauri::{AppHandle, Emitter};

pub(crate) fn init(app: &AppHandle) {
    let app = app.clone();
    displays_awake::init_with(move |payload| {
        let _ = app.emit(DISPLAYS_AWAKE_EVENT, payload);
    });
}

#[tauri::command]
pub fn get_displays_awake() -> bool {
    displays_awake::displays_awake()
}
