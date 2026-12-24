use std::{
    ffi::{CString, c_char, c_void},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use super::{OsProxy, PacSource};

type CfType = *const c_void;
type CfIndex = isize;

const UTF8: u32 = 0x0800_0100;
const NUMBER_SINT32: CfIndex = 3;
const SLICE_SECONDS: f64 = 0.25;
const MODE_NAME: &[u8] = b"com.tixxin.fuyu.pac\0";
const WPAD: &str = "http://wpad/wpad.dat";
const SCRIPT_TIMEOUT: Duration = Duration::from_secs(5);
const DISCOVER_TIMEOUT: Duration = Duration::from_secs(3);

#[repr(C)]
struct StreamClientContext {
    version: CfIndex,
    info: *mut c_void,
    retain: Option<extern "C" fn(*const c_void) -> *const c_void>,
    release: Option<extern "C" fn(*const c_void)>,
    copy_description: Option<extern "C" fn(*const c_void) -> CfType>,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(allocator: CfType, text: *const c_char, encoding: u32) -> CfType;
    fn CFURLCreateWithString(allocator: CfType, text: CfType, base: CfType) -> CfType;
    fn CFRelease(value: CfType);
    fn CFEqual(left: CfType, right: CfType) -> u8;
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
        callback: extern "C" fn(*mut c_void, CfType, CfType),
        context: *mut StreamClientContext,
    ) -> CfType;
}

pub fn detect() -> OsProxy {
    let output = Command::new("/usr/sbin/scutil")
        .arg("--proxy")
        .stdin(Stdio::null())
        .output();
    let Ok(output) = output else {
        return OsProxy::default();
    };
    if !output.status.success() {
        return OsProxy::default();
    }
    parse(&String::from_utf8_lossy(&output.stdout))
}

fn field(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        (name.trim() == key)
            .then(|| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    })
}

fn parse(text: &str) -> OsProxy {
    let on = |key: &str| field(text, key).as_deref() == Some("1");
    let server = |prefix: &str, scheme: &str| {
        if !on(&format!("{prefix}Enable")) {
            return None;
        }
        let host = field(text, &format!("{prefix}Proxy"))?;
        let port = field(text, &format!("{prefix}Port"))?;
        let host = if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]")
        } else {
            host
        };
        Some(format!("{scheme}://{host}:{port}"))
    };
    let exceptions: Vec<&str> = text
        .lines()
        .skip_while(|line| !line.trim().starts_with("ExceptionsList"))
        .skip(1)
        .take_while(|line| line.trim() != "}")
        .filter_map(|line| Some(line.split_once(':')?.1.trim()))
        .collect();
    OsProxy {
        server: server("HTTPS", "http")
            .or_else(|| server("HTTP", "http"))
            .or_else(|| server("SOCKS", "socks5h")),
        bypass: (!exceptions.is_empty()).then(|| exceptions.join(",")),
        script: on("ProxyAutoConfigEnable")
            .then(|| field(text, "ProxyAutoConfigURLString"))
            .flatten(),
        auto_detect: on("ProxyAutoDiscoveryEnable"),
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
    let text = CString::new(text).ok()?;
    let string =
        owned(unsafe { CFStringCreateWithCString(std::ptr::null(), text.as_ptr(), UTF8) })?;
    owned(unsafe { CFURLCreateWithString(std::ptr::null(), string.0, std::ptr::null()) })
}

struct Outcome {
    done: bool,
    answer: Option<String>,
}

extern "C" fn on_result(client: *mut c_void, list: CfType, error: CfType) {
    let outcome = unsafe { &mut *client.cast::<Outcome>() };
    outcome.done = true;
    if !error.is_null() {
        return;
    }
    outcome.answer = Some(if list.is_null() {
        "DIRECT".to_owned()
    } else {
        describe(list)
    });
}

fn describe(list: CfType) -> String {
    let count = unsafe { CFArrayGetCount(list) };
    let entries: Vec<String> = (0..count)
        .filter_map(|index| describe_entry(unsafe { CFArrayGetValueAtIndex(list, index) }))
        .collect();
    entries.join("; ")
}

fn describe_entry(entry: CfType) -> Option<String> {
    if entry.is_null() {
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
    if value.is_null() {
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
    if value.is_null() {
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
    let script = cf_url(script)?;
    let target = cf_url(url)?;
    let mode = owned(unsafe {
        CFStringCreateWithCString(std::ptr::null(), MODE_NAME.as_ptr().cast::<c_char>(), UTF8)
    })?;
    let mut outcome = Outcome {
        done: false,
        answer: None,
    };
    let mut context = StreamClientContext {
        version: 0,
        info: (&raw mut outcome).cast::<c_void>(),
        retain: None,
        release: None,
        copy_description: None,
    };
    let running = owned(unsafe {
        CFNetworkExecuteProxyAutoConfigurationURL(script.0, target.0, on_result, &raw mut context)
    })?;
    let run_loop = unsafe { CFRunLoopGetCurrent() };
    unsafe { CFRunLoopAddSource(run_loop, running.0, mode.0) };
    let started = Instant::now();
    while !outcome.done && started.elapsed() < timeout {
        unsafe { CFRunLoopRunInMode(mode.0, SLICE_SECONDS, 1) };
    }
    unsafe {
        CFRunLoopRemoveSource(run_loop, running.0, mode.0);
        CFRunLoopSourceInvalidate(running.0);
    }
    outcome.answer
}
