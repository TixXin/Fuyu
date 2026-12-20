use std::{sync::{Arc, OnceLock}, time::Duration};

use fuyu_kernel::commands::CommandTable;
#[cfg(debug_assertions)]
pub(crate) use fuyu_kernel::device_use::set_dev_override;
pub use fuyu_kernel::device_use::DeviceUse;
use fuyu_kernel::device_use::watch::{PollWaiter, Source};
use fuyu_kernel::device_use::{in_use_by_someone, macos_privacy_page, sorted, UNKNOWN_APP};
use serde_json::Value;

use crate::macos::{apps, audio_devices, camera};

fn microphone_apps() -> Vec<String> {
    let Some(pids) = audio_devices::recording_pids() else {
        return in_use_by_someone(audio_devices::any_input_running());
    };
    let own = i32::try_from(std::process::id()).unwrap_or_default();
    let names = pids
        .into_iter()
        .map(apps::responsible_pid)
        .filter(|&pid| pid != own)
        .map(|pid| apps::display_name(pid).unwrap_or_else(|| UNKNOWN_APP.to_string()))
        .collect();
    sorted(names)
}

fn read_device_use() -> DeviceUse {
    DeviceUse { camera: in_use_by_someone(camera::in_use()), microphone: microphone_apps() }
}

const POLL: Duration = Duration::from_secs(2);

pub(super) fn source() -> Source {
    Source {
        read: Arc::new(|| fuyu_kernel::device_use::current(&|| objc2::rc::autoreleasepool(|_| read_device_use()))),
        make_waiter: Arc::new(|| Box::new(PollWaiter::new())),
        safety_recheck: POLL,
    }
}

fn table() -> &'static CommandTable {
    static TABLE: OnceLock<CommandTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = CommandTable::new();
        if let Err(error) = fuyu_kernel::device_use::register(&mut table, read_device_use) {
            eprintln!("[kernel] {error}");
        }
        table
    })
}

pub(crate) mod watch;
pub(crate) use watch::shutdown;

#[tauri::command]
pub async fn get_device_use() -> Value {
    table()
        .call("get_device_use", Value::Null)
        .unwrap_or_else(|_| serde_json::to_value(DeviceUse::default()).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn open_device_privacy_settings(device: String) -> Result<(), String> {
    let page = macos_privacy_page(&device).ok_or_else(|| format!("Unknown device: {device}"))?;
    tauri_plugin_opener::open_url(page, None::<&str>).map_err(|error| error.to_string())
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::device_use::get_device_use,
            crate::device_use::open_device_privacy_settings,
            crate::device_use::watch::watch_device_use,
            crate::device_use::watch::unwatch_device_use,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_use_has_no_background_of_its_own() {
        let catalog = crate::plugin_kernel::builtins::catalog();
        let plugin = catalog.iter().find(|plugin| plugin.id == "device-use").expect("device-use is a built-in plugin");
        assert_eq!(plugin.background.as_deref(), Some(&[][..]));
    }

    #[test]
    #[ignore = "reads the real devices of the computer it runs on"]
    fn probe_this_computer() {
        println!("recording pids: {:?}", audio_devices::recording_pids());
        println!("any input running: {}", audio_devices::any_input_running());
        println!("{:?}", read_device_use());
    }
}
