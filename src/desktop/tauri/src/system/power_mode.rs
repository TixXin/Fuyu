use tauri::{AppHandle, Emitter};

pub(crate) use fuyu_kernel::system::power_mode::{
    host_payload, on_change, runtime_state, PowerRuntimeState, WakeGuard, SYSTEM_LOW_POWER_EVENT,
};
pub use fuyu_kernel::system::power_mode::PowerMode;

pub(crate) fn init(app: &AppHandle) {
    let app = app.clone();
    fuyu_kernel::system::power_mode::init_with(
        move |payload| {
            let _ = app.emit(SYSTEM_LOW_POWER_EVENT, payload);
        },
        crate::plugin_kernel::notify_power_changed,
    );
}

#[tauri::command]
pub fn get_system_low_power_mode() -> bool {
    fuyu_kernel::system::power_mode::read_system_low_power_mode()
}

#[tauri::command]
pub fn set_power_runtime_state(mode: PowerMode, active: bool) {
    fuyu_kernel::system::power_mode::apply_runtime(mode, active);
}
