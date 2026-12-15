use std::sync::Arc;

use fuyu_kernel::device_events::{
    self,
    batteries,
    tracker::DeviceAlert,
    DeviceEventsHost, DEVICE_ALERT_EVENT, PERIPHERAL_BATTERIES_EVENT,
};
pub use fuyu_kernel::device_events::batteries::PeripheralBattery;
use tauri::AppHandle;

struct ShellDeviceEventsHost {
    app: AppHandle,
}

#[cfg(target_os = "macos")]
fn prepare_hid(app: &AppHandle) {
    if !fuyu_platform::logitech::needs_main_thread_warm() {
        return;
    }
    let (done, finished) = std::sync::mpsc::channel();
    let queued = app.run_on_main_thread(move || {
        fuyu_platform::logitech::warm_on_main_thread();
        let _ = done.send(());
    });
    if queued.is_ok() {
        let _ = finished.recv_timeout(fuyu_platform::logitech::MAIN_THREAD_WAIT);
    }
}

#[cfg(not(target_os = "macos"))]
fn prepare_hid(_app: &AppHandle) {}

impl DeviceEventsHost for ShellDeviceEventsHost {
    fn prepare(&self) {
        prepare_hid(&self.app);
    }

    fn emit_alert(&self, alert: DeviceAlert) {
        let _ = crate::island::entry::tell(&self.app, DEVICE_ALERT_EVENT, alert);
    }

    fn emit_batteries(&self, list: Vec<PeripheralBattery>) {
        let _ = crate::island::entry::tell(&self.app, PERIPHERAL_BATTERIES_EVENT, list);
    }
}

#[tauri::command]
pub async fn get_peripheral_batteries(app: AppHandle) -> Vec<PeripheralBattery> {
    if !crate::plugin_kernel::builtins::is_enabled(device_events::PERIPHERAL_BATTERY_PLUGIN_ID) {
        return Vec::new();
    }
    if let Some(list) = batteries::latest() {
        device_events::note_battery_consumer();
        return list;
    }
    let list = tauri::async_runtime::spawn_blocking(move || {
        prepare_hid(&app);
        device_events::read_peripheral_batteries_now()
    })
    .await
    .unwrap_or_default();
    device_events::record_battery_snapshot(&list);
    device_events::note_battery_consumer();
    list
}

pub(crate) fn init(app: &AppHandle) {
    device_events::init(Arc::new(ShellDeviceEventsHost { app: app.clone() }));
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::device_events::get_peripheral_batteries,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
