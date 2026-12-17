use std::{sync::{Arc, OnceLock}, time::Duration};

use fuyu_kernel::commands::CommandTable;
#[cfg(debug_assertions)]
pub(crate) use fuyu_kernel::device_use::set_dev_override;
pub use fuyu_kernel::device_use::DeviceUse;
use fuyu_kernel::device_use::watch::{PollWaiter, Source, Wake, Waiter};
use fuyu_kernel::device_use::{app_label, in_use, sorted, windows_privacy_page};
use serde_json::Value;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

use crate::win32::registry::{read_u64, subkey_names};
use crate::win32::registry_watch::RegistryWatch;

const CONSENT_STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
const NON_PACKAGED: &str = "NonPackaged";

fn apps_using(device: &str) -> Vec<String> {
    let base = format!(r"{CONSENT_STORE}\{device}");
    let mut apps = Vec::new();
    let mut visit = |parent: &str, packaged: bool| {
        for key in subkey_names(HKEY_CURRENT_USER, parent) {
            if packaged && key == NON_PACKAGED {
                continue;
            }
            let path = format!(r"{parent}\{key}");
            let start = read_u64(HKEY_CURRENT_USER, &path, "LastUsedTimeStart");
            let stop = read_u64(HKEY_CURRENT_USER, &path, "LastUsedTimeStop");
            if in_use(start, stop) {
                apps.push(app_label(&key, packaged));
            }
        }
    };
    visit(&base, true);
    visit(&format!(r"{base}\{NON_PACKAGED}"), false);
    sorted(apps)
}

fn read_device_use() -> DeviceUse {
    DeviceUse { camera: apps_using("webcam"), microphone: apps_using("microphone") }
}

const SAFETY_RECHECK: Duration = Duration::from_secs(60);
const FALLBACK_POLL: Duration = Duration::from_secs(2);

struct ConsentWaiter {
    registry: Option<RegistryWatch>,
    poll: PollWaiter,
}

impl Waiter for ConsentWaiter {
    fn wait(&mut self, timeout: Duration) {
        match &mut self.registry {
            Some(registry) => registry.wait(timeout),
            None => self.poll.wait(timeout.min(FALLBACK_POLL)),
        }
    }

    fn waker(&self) -> Wake {
        match &self.registry {
            Some(registry) => {
                let wake = registry.waker();
                Arc::new(move || wake.signal())
            }
            None => self.poll.waker(),
        }
    }
}

fn make_waiter() -> Box<dyn Waiter> {
    let subtrees = [format!(r"{CONSENT_STORE}\webcam"), format!(r"{CONSENT_STORE}\microphone")];
    let subtrees: Vec<&str> = subtrees.iter().map(String::as_str).collect();
    Box::new(ConsentWaiter { registry: RegistryWatch::open(HKEY_CURRENT_USER, &subtrees), poll: PollWaiter::new() })
}

pub(super) fn source() -> Source {
    Source {
        read: Arc::new(|| fuyu_kernel::device_use::current(&read_device_use)),
        make_waiter: Arc::new(make_waiter),
        safety_recheck: SAFETY_RECHECK,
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
    let page = windows_privacy_page(&device).ok_or_else(|| format!("Unknown device: {device}"))?;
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
    fn reading_the_consent_store_gives_sorted_lists_without_repeats() {
        let now = read_device_use();
        for list in [&now.camera, &now.microphone] {
            let mut expected = list.clone();
            expected.sort_by_key(|app| app.to_lowercase());
            expected.dedup();
            assert_eq!(&expected, list);
        }
    }
}
