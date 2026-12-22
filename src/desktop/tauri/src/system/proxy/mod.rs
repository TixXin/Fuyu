use tauri::{AppHandle, Manager};

use crate::user_error::UserError;

pub(crate) use fuyu_kernel::system::proxy::{apply_reqwest, effective_proxy_url, host_payload, proxy_url, reqwest_proxy};
pub use fuyu_kernel::system::proxy::{NetworkProxyTestResult, NetworkProxyView, SaveNetworkProxyInput};

#[cfg(windows)]
const INTERNET_SETTINGS_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

#[cfg(windows)]
fn registry_config() -> fuyu_kernel::system::proxy::system_detect::OsProxyConfig {
    use fuyu_kernel::system::proxy::config::{parse_bypass_list, ProxyTarget};
    use fuyu_kernel::system::proxy::system_detect::{normalize_proxy_entry, OsProxyConfig};
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;

    let read_string = |name: &str| {
        crate::win32::registry::read_string(HKEY_CURRENT_USER, INTERNET_SETTINGS_SUBKEY, name)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    };
    let enabled = crate::win32::registry::read_u32(HKEY_CURRENT_USER, INTERNET_SETTINGS_SUBKEY, "ProxyEnable")
        .is_some_and(|value| value != 0);
    let manual = enabled
        .then(|| read_string("ProxyServer"))
        .flatten()
        .map(|server| ProxyTarget {
            url: normalize_proxy_entry(&server),
            bypass: read_string("ProxyOverride")
                .map(|raw| parse_bypass_list(&raw))
                .unwrap_or_default(),
        });
    OsProxyConfig {
        auto_detect: false,
        script_url: read_string("AutoConfigURL"),
        manual,
    }
}

#[cfg(windows)]
fn watch_network_changes(on_change: fn()) {
    use windows::Networking::Connectivity::{NetworkInformation, NetworkStatusChangedEventHandler};
    let handler = NetworkStatusChangedEventHandler::new(move |_| {
        on_change();
        Ok(())
    });
    if let Err(error) = NetworkInformation::NetworkStatusChanged(&handler) {
        eprintln!("[proxy] could not watch network changes: {error}");
    }
}

#[cfg(not(windows))]
fn watch_network_changes(_on_change: fn()) {}

#[cfg(windows)]
fn next_change<T: PartialEq>(watch: &mut crate::win32::registry_watch::RegistryWatch, current: &T, read: impl Fn() -> T) -> T {
    loop {
        watch.wait(std::time::Duration::MAX);
        let next = read();
        if next != *current {
            return next;
        }
    }
}

#[cfg(windows)]
fn follow_system_proxy_at(subkey: &str, warm: fn(), on_change: fn()) {
    use crate::win32::registry_watch::RegistryWatch;
    use fuyu_kernel::system::proxy::system_detect::detect_os_config;
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;

    let Some(mut watch) = RegistryWatch::open(HKEY_CURRENT_USER, &[subkey]) else {
        eprintln!("[proxy] could not watch the system proxy settings");
        warm();
        return;
    };
    let mut current = detect_os_config();
    warm();
    loop {
        current = next_change(&mut watch, &current, detect_os_config);
        on_change();
    }
}

#[cfg(windows)]
fn follow_system_proxy(on_change: fn()) {
    follow_system_proxy_at(INTERNET_SETTINGS_SUBKEY, fuyu_kernel::system::proxy::warm_samples, on_change);
}

#[cfg(not(windows))]
fn follow_system_proxy(_on_change: fn()) {
    fuyu_kernel::system::proxy::warm_samples();
}

pub(crate) fn init(app: &AppHandle) {
    fuyu_kernel::system::proxy::config::set_service_resolver(crate::dev_lane::service);
    fuyu_kernel::system::proxy::pac::set_user_agent(concat!("Fuyu/", env!("CARGO_PKG_VERSION")).to_string());
    #[cfg(windows)]
    fuyu_kernel::system::proxy::system_detect::set_registry_fallback(registry_config);
    let Ok(home) = crate::home_dir::fuyu_home(app.path()) else {
        return;
    };
    fuyu_kernel::system::proxy::init_at(home);
    fuyu_kernel::system::proxy::set_change_listener(crate::plugin_kernel::notify_proxy_changed);
    let _ = std::thread::Builder::new().name("proxy-watch".into()).spawn(|| {
        watch_network_changes(fuyu_kernel::system::proxy::on_network_change);
        follow_system_proxy(fuyu_kernel::system::proxy::on_network_change);
    });
}

#[tauri::command]
pub async fn get_network_proxy() -> Result<NetworkProxyView, UserError> {
    fuyu_kernel::system::proxy::get_network_proxy().await
}

#[tauri::command]
pub async fn save_network_proxy(app: AppHandle, input: SaveNetworkProxyInput) -> Result<NetworkProxyView, UserError> {
    let fallback_home = crate::home_dir::fuyu_home(app.path()).ok();
    let view = fuyu_kernel::system::proxy::save_network_proxy(fallback_home, input).await?;
    crate::plugin_kernel::notify_proxy_changed();
    Ok(view)
}

#[tauri::command]
pub async fn test_network_proxy(input: SaveNetworkProxyInput) -> Result<NetworkProxyTestResult, UserError> {
    fuyu_kernel::system::proxy::test_network_proxy(concat!("Fuyu/", env!("CARGO_PKG_VERSION")), input).await
}

#[cfg(all(test, windows))]
mod tests {
    use std::{os::windows::process::CommandExt, process::Command, time::Duration};

    use windows::Win32::System::Registry::HKEY_CURRENT_USER;

    use super::next_change;
    use crate::win32::{registry::read_string, registry_watch::RegistryWatch};

    fn reg(args: &[&str]) {
        let _ = Command::new("reg").args(args).creation_flags(0x0800_0000).status();
    }

    #[test]
    fn only_a_different_proxy_setting_counts_as_a_change() {
        let subkey = format!(r"Software\FuyuProxyWatchTest-{}", std::process::id());
        let key = format!(r"HKCU\{subkey}");
        let set = |name: &str, value: &str| reg(&["add", &key, "/v", name, "/d", value, "/f"]);
        set("ProxyServer", "127.0.0.1:7890");
        let read = {
            let subkey = subkey.clone();
            move || read_string(HKEY_CURRENT_USER, &subkey, "ProxyServer")
        };
        let (ready, watching) = std::sync::mpsc::channel();
        let (sender, heard) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut watch = RegistryWatch::open(HKEY_CURRENT_USER, &[&subkey]).expect("key exists");
            let before = read();
            let _ = ready.send(());
            let _ = sender.send(next_change(&mut watch, &before, read));
        });
        watching.recv_timeout(Duration::from_secs(10)).expect("the watch opened");
        set("Unrelated", "1");
        let early = heard.recv_timeout(Duration::from_millis(500));
        set("ProxyServer", "127.0.0.1:7891");
        let changed = heard.recv_timeout(Duration::from_secs(10));
        reg(&["delete", &key, "/f"]);
        assert!(early.is_err(), "an unrelated value was taken for a proxy change");
        assert_eq!(changed.expect("the new proxy was never noticed").as_deref(), Some("127.0.0.1:7891"));
    }

    #[test]
    fn warms_proxy_samples_even_when_the_registry_watch_cannot_open() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static WARMED: AtomicBool = AtomicBool::new(false);
        WARMED.store(false, Ordering::SeqCst);
        super::follow_system_proxy_at(r"FuyuNoSuchRoot\Child", || WARMED.store(true, Ordering::SeqCst), || {});
        assert!(WARMED.load(Ordering::SeqCst), "proxy samples were not warmed when the registry watch failed to open");
    }
}
