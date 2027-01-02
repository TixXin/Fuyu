use std::{
    ffi::{CString, c_char, c_void},
    sync::{
        Arc, Mutex, PoisonError, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use app_system_base::{Error, Result, subscription::Subscription};
use block2::{DynBlock, RcBlock};

use super::{OsProxy, PacSource};
use crate::network::Changed;

type CfType = *const c_void;
type CfIndex = isize;

const UTF8: u32 = 0x0800_0100;
const NUMBER_SINT32: CfIndex = 3;
const RUN_FINISHED: i32 = 1;
const SLICE_SECONDS: f64 = 0.25;
const MODE_NAME: &[u8] = b"com.tixxin.fuyu.pac\0";
const WPAD: &str = "http://wpad/wpad.dat";
const SCRIPT_TIMEOUT: Duration = Duration::from_secs(5);
const DISCOVER_TIMEOUT: Duration = Duration::from_secs(3);

#[repr(C)]
struct StreamClientContext {
    version: CfIndex,
    info: *mut c_void,
    retain: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    release: Option<unsafe extern "C" fn(*mut c_void)>,
    copy_description: Option<unsafe extern "C" fn(*mut c_void) -> CfType>,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(allocator: CfType, text: *const c_char, encoding: u32) -> CfType;
    fn CFURLCreateWithString(allocator: CfType, text: CfType, base: CfType) -> CfType;
    fn CFRelease(value: CfType);
    fn CFEqual(left: CfType, right: CfType) -> u8;
    fn CFGetTypeID(value: CfType) -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFRunLoopGetCurrent() -> CfType;
    fn CFRunLoopAddSource(run_loop: CfType, source: CfType, mode: CfType);
    fn CFRunLoopRemoveSource(run_loop: CfType, source: CfType, mode: CfType);
    fn CFRunLoopSourceInvalidate(source: CfType);
    fn CFRunLoopRunInMode(mode: CfType, seconds: f64, return_after_source_handled: u8) -> i32;
    fn CFArrayGetCount(array: CfType) -> CfIndex;
    fn CFArrayGetValueAtIndex(array: CfType, index: CfIndex) -> CfType;
    fn CFDictionaryGetValue(dictionary: CfType, key: CfType) -> CfType;
    fn CFStringGetCString(text: CfType, buffer: *mut c_char, size: CfIndex, encoding: u32) -> u8;
    fn CFNumberGetValue(number: CfType, kind: CfIndex, value: *mut c_void) -> u8;
}

#[link(name = "CFNetwork", kind = "framework")]
unsafe extern "C" {
    static kCFProxyTypeKey: CfType;
    static kCFProxyHostNameKey: CfType;
    static kCFProxyPortNumberKey: CfType;
    static kCFProxyTypeNone: CfType;
    static kCFProxyTypeHTTP: CfType;
    static kCFProxyTypeHTTPS: CfType;
    static kCFProxyTypeSOCKS: CfType;
    fn CFNetworkExecuteProxyAutoConfigurationURL(
        script_url: CfType,
        target_url: CfType,
        callback: unsafe extern "C" fn(*mut c_void, CfType, CfType),
        context: *mut StreamClientContext,
    ) -> CfType;
}

#[link(name = "SystemConfiguration", kind = "framework")]
unsafe extern "C" {
    fn SCDynamicStoreCopyProxies(store: CfType) -> CfType;
}

unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, attributes: *mut c_void) -> *mut c_void;
    fn dispatch_release(queue: *mut c_void);
}

#[link(name = "Network", kind = "framework")]
unsafe extern "C" {
    fn nw_path_monitor_create() -> *mut c_void;
    fn nw_path_monitor_set_queue(monitor: *mut c_void, queue: *mut c_void);
    fn nw_path_monitor_set_update_handler(
        monitor: *mut c_void,
        handler: &DynBlock<dyn Fn(*mut c_void)>,
    );
    fn nw_path_monitor_start(monitor: *mut c_void);
    fn nw_path_monitor_cancel(monitor: *mut c_void);
    fn nw_release(object: *mut c_void);
}

pub fn watch(changed: Changed) -> Result<Subscription> {
    let seen = AtomicBool::new(false);
    let handler = RcBlock::new(move |path: *mut c_void| {
        if path.is_null() {
            return;
        }
        if seen.swap(true, Ordering::AcqRel) {
            changed();
        }
    });
    let monitor = unsafe { nw_path_monitor_create() };
    if monitor.is_null() {
        return Err(Error::failed("cannot create a network monitor"));
    }
    let queue =
        unsafe { dispatch_queue_create(c"com.tixxin.fuyu.proxy".as_ptr(), std::ptr::null_mut()) };
    if queue.is_null() {
        unsafe { nw_release(monitor) };
        return Err(Error::failed("cannot create a network queue"));
    }
    unsafe {
        nw_path_monitor_set_queue(monitor, queue);
        nw_path_monitor_set_update_handler(monitor, &handler);
        nw_path_monitor_start(monitor);
        dispatch_release(queue);
    }
    let monitor = monitor as usize;
    Ok(Subscription::new(move || unsafe {
        nw_path_monitor_cancel(monitor as *mut c_void);
        nw_release(monitor as *mut c_void);
    }))
}

pub fn detect() -> OsProxy {
    let Some(dict) = owned(unsafe { SCDynamicStoreCopyProxies(std::ptr::null()) }) else {
        return OsProxy::default();
    };
    parse_dict(dict.0)
}

fn cf_string(text: &str) -> Option<Owned> {
    let text = CString::new(text).ok()?;
    owned(unsafe { CFStringCreateWithCString(std::ptr::null(), text.as_ptr(), UTF8) })
}

fn dict_value(dict: CfType, key: &str) -> Option<CfType> {
    let key = cf_string(key)?;
    let value = unsafe { CFDictionaryGetValue(dict, key.0) };
    (!value.is_null()).then_some(value)
}

fn bool_of(dict: CfType, key: &str) -> bool {
    let Some(value) = dict_value(dict, key) else {
        return false;
    };
    if unsafe { CFGetTypeID(value) != CFNumberGetTypeID() } {
        return false;
    }
    let mut flag: i32 = 0;
    let read = unsafe { CFNumberGetValue(value, NUMBER_SINT32, (&raw mut flag).cast::<c_void>()) };
    read != 0 && flag != 0
}

fn dict_string(dict: CfType, key: &str) -> Option<String> {
    string_of(dict_value(dict, key)?)
}

fn dict_port(dict: CfType, key: &str) -> Option<u16> {
    port_of(dict_value(dict, key)?)
}

fn dict_exceptions(dict: CfType) -> Vec<String> {
    let Some(list) = dict_value(dict, "ExceptionsList") else {
        return Vec::new();
    };
    if unsafe { CFGetTypeID(list) != CFArrayGetTypeID() } {
        return Vec::new();
    }
    let count = unsafe { CFArrayGetCount(list) };
    (0..count)
        .filter_map(|index| string_of(unsafe { CFArrayGetValueAtIndex(list, index) }))
        .collect()
}

fn parse_dict(dict: CfType) -> OsProxy {
    if dict.is_null() || unsafe { CFGetTypeID(dict) != CFDictionaryGetTypeID() } {
        return OsProxy::default();
    }
    let server = |prefix: &str, scheme: &str| {
        if !bool_of(dict, &format!("{prefix}Enable")) {
            return None;
        }
        let host = dict_string(dict, &format!("{prefix}Proxy"))?;
        let port = dict_port(dict, &format!("{prefix}Port"))?;
        let host = if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]")
        } else {
            host
        };
        Some(format!("{scheme}://{host}:{port}"))
    };
    let mut bypass = dict_exceptions(dict);
    if bool_of(dict, "ExcludeSimpleHostnames") && !bypass.iter().any(|item| item == "<local>") {
        bypass.push("<local>".to_owned());
    }
    let mut servers = Vec::new();
    if let Some(http) = server("HTTP", "http") {
        servers.push(format!("http={http}"));
    }
    if let Some(https) = server("HTTPS", "http") {
        servers.push(format!("https={https}"));
    }
    if let Some(socks) = server("SOCKS", "socks5h") {
        servers.push(format!("socks={socks}"));
    }
    OsProxy {
        server: (!servers.is_empty()).then(|| servers.join(";")),
        bypass: (!bypass.is_empty()).then(|| bypass.join(",")),
        script: bool_of(dict, "ProxyAutoConfigEnable")
            .then(|| dict_string(dict, "ProxyAutoConfigURLString"))
            .flatten(),
        auto_detect: bool_of(dict, "ProxyAutoDiscoveryEnable"),
    }
}

struct Owned(CfType);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}

fn owned(value: CfType) -> Option<Owned> {
    (!value.is_null()).then(|| Owned(value))
}

fn cf_url(text: &str) -> Option<Owned> {
    let string = cf_string(text)?;
    owned(unsafe { CFURLCreateWithString(std::ptr::null(), string.0, std::ptr::null()) })
}

#[derive(Default)]
struct Outcome {
    done: bool,
    answer: Option<String>,
}

unsafe extern "C" fn retain_outcome(info: *mut c_void) -> *mut c_void {
    if !info.is_null() {
        unsafe { Arc::increment_strong_count(info.cast::<Mutex<Outcome>>()) };
    }
    info
}

unsafe extern "C" fn release_outcome(info: *mut c_void) {
    if !info.is_null() {
        unsafe { Arc::decrement_strong_count(info.cast::<Mutex<Outcome>>()) };
    }
}

unsafe extern "C" fn on_result(client: *mut c_void, list: CfType, error: CfType) {
    if client.is_null() {
        return;
    }
    let state = unsafe { &*client.cast::<Mutex<Outcome>>() };
    let answer = if !error.is_null() {
        None
    } else if list.is_null() {
        Some("DIRECT".to_owned())
    } else {
        Some(describe(list))
    };
    let mut outcome = state.lock().unwrap_or_else(PoisonError::into_inner);
    outcome.done = true;
    outcome.answer = answer;
}

fn describe(list: CfType) -> String {
    if unsafe { CFGetTypeID(list) != CFArrayGetTypeID() } {
        return "DIRECT".to_owned();
    }
    let count = unsafe { CFArrayGetCount(list) };
    let entries: Vec<String> = (0..count)
        .filter_map(|index| describe_entry(unsafe { CFArrayGetValueAtIndex(list, index) }))
        .collect();
    if entries.is_empty() {
        "DIRECT".to_owned()
    } else {
        entries.join("; ")
    }
}

fn describe_entry(entry: CfType) -> Option<String> {
    if entry.is_null() || unsafe { CFGetTypeID(entry) != CFDictionaryGetTypeID() } {
        return None;
    }
    let kind = unsafe { CFDictionaryGetValue(entry, kCFProxyTypeKey) };
    if kind.is_null() {
        return None;
    }
    let is = |other: CfType| unsafe { CFEqual(kind, other) } != 0;
    let keyword = if is(unsafe { kCFProxyTypeNone }) {
        return Some("DIRECT".to_owned());
    } else if is(unsafe { kCFProxyTypeHTTP }) || is(unsafe { kCFProxyTypeHTTPS }) {
        "PROXY"
    } else if is(unsafe { kCFProxyTypeSOCKS }) {
        "SOCKS"
    } else {
        return None;
    };
    let host = string_of(unsafe { CFDictionaryGetValue(entry, kCFProxyHostNameKey) })?;
    let port = port_of(unsafe { CFDictionaryGetValue(entry, kCFProxyPortNumberKey) })?;
    let host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host
    };
    Some(format!("{keyword} {host}:{port}"))
}

fn string_of(value: CfType) -> Option<String> {
    if value.is_null() || unsafe { CFGetTypeID(value) != CFStringGetTypeID() } {
        return None;
    }
    let mut buffer = [0 as c_char; 1024];
    let read =
        unsafe { CFStringGetCString(value, buffer.as_mut_ptr(), buffer.len() as CfIndex, UTF8) };
    if read == 0 {
        return None;
    }
    let bytes: Vec<u8> = buffer
        .iter()
        .take_while(|byte| **byte != 0)
        .map(|byte| *byte as u8)
        .collect();
    String::from_utf8(bytes)
        .ok()
        .filter(|text| !text.is_empty())
}

fn port_of(value: CfType) -> Option<u16> {
    if value.is_null() || unsafe { CFGetTypeID(value) != CFNumberGetTypeID() } {
        return None;
    }
    let mut port: i32 = 0;
    let read = unsafe { CFNumberGetValue(value, NUMBER_SINT32, (&raw mut port).cast::<c_void>()) };
    (read != 0)
        .then_some(port)
        .and_then(|port| u16::try_from(port).ok())
        .filter(|port| *port > 0)
}

pub fn evaluate(source: &PacSource, url: &str) -> Option<String> {
    let (script, timeout) = match source {
        PacSource::Script(script) => (script.as_str(), SCRIPT_TIMEOUT),
        PacSource::Discover => (WPAD, DISCOVER_TIMEOUT),
    };
    evaluate_within(script, url, timeout).0
}

fn evaluate_within(
    script: &str,
    url: &str,
    timeout: Duration,
) -> (Option<String>, Weak<Mutex<Outcome>>) {
    let state = Arc::new(Mutex::new(Outcome::default()));
    let weak = Arc::downgrade(&state);
    let Some(script) = cf_url(script) else {
        return (None, weak);
    };
    let Some(target) = cf_url(url) else {
        return (None, weak);
    };
    let Some(mode) = owned(unsafe {
        CFStringCreateWithCString(std::ptr::null(), MODE_NAME.as_ptr().cast::<c_char>(), UTF8)
    }) else {
        return (None, weak);
    };
    let raw = Arc::into_raw(Arc::clone(&state));
    let mut context = StreamClientContext {
        version: 0,
        info: raw.cast_mut().cast::<c_void>(),
        retain: Some(retain_outcome),
        release: Some(release_outcome),
        copy_description: None,
    };
    let running = owned(unsafe {
        CFNetworkExecuteProxyAutoConfigurationURL(script.0, target.0, on_result, &raw mut context)
    });
    drop(unsafe { Arc::from_raw(raw) });
    let Some(running) = running else {
        return (None, weak);
    };
    let run_loop = unsafe { CFRunLoopGetCurrent() };
    unsafe { CFRunLoopAddSource(run_loop, running.0, mode.0) };
    let started = Instant::now();
    loop {
        if state.lock().unwrap_or_else(PoisonError::into_inner).done {
            break;
        }
        let Some(left) = timeout.checked_sub(started.elapsed()) else {
            break;
        };
        if left.is_zero() {
            break;
        }
        let status = unsafe { CFRunLoopRunInMode(mode.0, left.as_secs_f64().min(SLICE_SECONDS), 1) };
        if status == RUN_FINISHED {
            break;
        }
    }
    unsafe {
        CFRunLoopRemoveSource(run_loop, running.0, mode.0);
        CFRunLoopSourceInvalidate(running.0);
    }
    drop(running);
    let answer = state
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .answer
        .take();
    (answer, weak)
}

#[cfg(test)]
#[path = "mac/tests.rs"]
mod tests;
