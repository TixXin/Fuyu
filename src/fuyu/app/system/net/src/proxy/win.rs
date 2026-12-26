use std::ffi::c_void;

use app_system_base::{OsResultExt, Result, subscription::Subscription};
use windows::{
    Networking::Connectivity::{NetworkInformation, NetworkStatusChangedEventHandler},
    Win32::{
        Foundation::{GlobalFree, HGLOBAL},
        Networking::WinHttp::{
            WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_AUTO_DETECT_TYPE_DHCP,
            WINHTTP_AUTO_DETECT_TYPE_DNS_A, WINHTTP_AUTOPROXY_AUTO_DETECT,
            WINHTTP_AUTOPROXY_CONFIG_URL, WINHTTP_AUTOPROXY_OPTIONS,
            WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WINHTTP_PROXY_INFO, WinHttpCloseHandle,
            WinHttpGetIEProxyConfigForCurrentUser, WinHttpGetProxyForUrl, WinHttpOpen,
            WinHttpSetTimeouts,
        },
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

use super::{OsProxy, PacSource};
use crate::network::Changed;

const SCRIPT_TIMEOUT_MS: i32 = 5_000;
const DISCOVER_TIMEOUT_MS: i32 = 3_000;

pub fn watch(changed: Changed) -> Result<Subscription> {
    let told = NetworkStatusChangedEventHandler::new(move |_| {
        changed();
        Ok(())
    });
    let token = NetworkInformation::NetworkStatusChanged(&told).os()?;
    Ok(Subscription::new(move || {
        let _ = NetworkInformation::RemoveNetworkStatusChanged(token);
    }))
}

struct Session(*mut c_void);

impl Drop for Session {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn take(value: PWSTR) -> Option<String> {
    if value.is_null() {
        return None;
    }
    let text = unsafe { value.to_string() }.ok();
    let _ = unsafe { GlobalFree(Some(HGLOBAL(value.0.cast::<c_void>()))) };
    text.map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

pub fn detect() -> OsProxy {
    let mut config = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
    let read = unsafe { WinHttpGetIEProxyConfigForCurrentUser(&mut config) };
    let script = take(config.lpszAutoConfigUrl);
    let server = take(config.lpszProxy);
    let bypass = take(config.lpszProxyBypass);
    if read.is_err() {
        return OsProxy::default();
    }
    OsProxy {
        server,
        bypass,
        script,
        auto_detect: config.fAutoDetect.as_bool(),
    }
}

pub fn evaluate(agent: &str, source: &PacSource, url: &str) -> Option<String> {
    let agent = HSTRING::from(agent);
    let handle = unsafe {
        WinHttpOpen(
            &agent,
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if handle.is_null() {
        return None;
    }
    let session = Session(handle);
    let mut options = WINHTTP_AUTOPROXY_OPTIONS {
        fAutoLogonIfChallenged: true.into(),
        ..Default::default()
    };
    let script;
    let millis = match source {
        PacSource::Script(address) => {
            script = HSTRING::from(address.as_str());
            options.dwFlags = WINHTTP_AUTOPROXY_CONFIG_URL;
            options.lpszAutoConfigUrl = PCWSTR(script.as_ptr());
            SCRIPT_TIMEOUT_MS
        }
        PacSource::Discover => {
            options.dwFlags = WINHTTP_AUTOPROXY_AUTO_DETECT;
            options.dwAutoDetectFlags =
                WINHTTP_AUTO_DETECT_TYPE_DHCP | WINHTTP_AUTO_DETECT_TYPE_DNS_A;
            DISCOVER_TIMEOUT_MS
        }
    };
    let _ = unsafe { WinHttpSetTimeouts(session.0, millis, millis, millis, millis) };
    let target = HSTRING::from(url);
    let mut info = WINHTTP_PROXY_INFO::default();
    let answered = unsafe { WinHttpGetProxyForUrl(session.0, &target, &mut options, &mut info) };
    let proxy = take(info.lpszProxy);
    let _ = take(info.lpszProxyBypass);
    answered.ok()?;
    match proxy {
        Some(proxy) if info.dwAccessType != WINHTTP_ACCESS_TYPE_NO_PROXY => Some(proxy),
        _ => Some("DIRECT".to_owned()),
    }
}
