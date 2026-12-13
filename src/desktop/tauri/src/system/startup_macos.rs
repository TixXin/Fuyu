use fuyu_kernel::system::startup;
pub(crate) use fuyu_kernel::system::startup::repair_in_background;

#[tauri::command]
pub fn get_launch_at_startup() -> Result<bool, String> {
    startup::enabled()
}

#[tauri::command]
pub fn set_launch_at_startup(enabled: bool) -> Result<(), String> {
    startup::set_enabled(enabled)
}
