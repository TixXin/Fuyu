use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::Duration,
};

use app_system_base::{Error, OsResultExt, Result, os_error, subscription::Subscription};
use fuyu_system_sound::audio::Output;
use windows::{
    Win32::{
        Devices::FunctionDiscovery::{PKEY_Device_EnumeratorName, PKEY_Device_FriendlyName},
        Foundation::{E_NOINTERFACE, ERROR_NOT_FOUND, PROPERTYKEY},
        Media::Audio::{
            DEVICE_STATE, DEVICE_STATE_ACTIVE, EDataFlow, ERole, IMMDevice, IMMDeviceEnumerator,
            IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator,
            PKEY_AudioEndpoint_FormFactor, eCommunications, eConsole, eMultimedia, eRender,
        },
        System::Com::{
            CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance,
            CoInitializeEx, CoTaskMemFree, CoUninitialize, STGM_READ,
            StructuredStorage::{
                PROPVARIANT, PropVariantClear, PropVariantToStringAlloc, PropVariantToUInt32,
            },
        },
        UI::Shell::PropertiesSystem::IPropertyStore,
    },
    core::{GUID, HRESULT, IUnknown, Interface, PCWSTR, PWSTR},
};
use windows_core::implement;

use super::{classify_windows, sort_outputs, super::OutputsReport};

const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const IID_POLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
const IID_POLICY_CONFIG_VISTA: GUID = GUID::from_u128(0x568b9108_44bf_40b4_9006_86afe5b5a620);
const CLASS_NOT_REGISTERED: HRESULT = HRESULT(0x8004_0154u32 as i32);
const POLL_WITHOUT_EVENTS: Duration = Duration::from_secs(5);

struct Apartment(bool);

impl Apartment {
    fn enter() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

#[repr(C)]
struct PolicyConfigVtbl {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_mix_format: usize,
    get_device_format: usize,
    reset_device_format: usize,
    set_device_format: usize,
    get_processing_period: usize,
    set_processing_period: usize,
    get_share_mode: usize,
    set_share_mode: usize,
    get_property_value: usize,
    set_property_value: usize,
    set_default_endpoint: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT,
}

#[repr(C)]
struct PolicyConfigVistaVtbl {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_mix_format: usize,
    get_device_format: usize,
    set_device_format: usize,
    get_processing_period: usize,
    set_processing_period: usize,
    get_share_mode: usize,
    set_share_mode: usize,
    get_property_value: usize,
    set_property_value: usize,
    set_default_endpoint: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT,
}

#[repr(C)]
struct PolicyConfigRaw {
    vtbl: *const PolicyConfigVtbl,
}

#[repr(C)]
struct PolicyConfigVistaRaw {
    vtbl: *const PolicyConfigVistaVtbl,
}

enum PolicyConfig {
    Current(NonNull<PolicyConfigRaw>),
    Vista(NonNull<PolicyConfigVistaRaw>),
}

impl PolicyConfig {
    fn open() -> windows::core::Result<Self> {
        unsafe {
            let unknown: IUnknown = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL)?;
            let mut raw: *mut c_void = std::ptr::null_mut();
            if unknown.query(&IID_POLICY_CONFIG, &mut raw).is_ok() {
                let ptr = NonNull::new(raw.cast::<PolicyConfigRaw>())
                    .ok_or_else(windows::core::Error::empty)?;
                return Ok(Self::Current(ptr));
            }
            let mut vista: *mut c_void = std::ptr::null_mut();
            unknown.query(&IID_POLICY_CONFIG_VISTA, &mut vista).ok()?;
            let ptr = NonNull::new(vista.cast::<PolicyConfigVistaRaw>())
                .ok_or_else(windows::core::Error::empty)?;
            Ok(Self::Vista(ptr))
        }
    }

    fn set_default_endpoint(&self, wide_id: &[u16], role: ERole) -> windows::core::Result<()> {
        unsafe {
            match self {
                Self::Current(ptr) => {
                    let vtbl = (*ptr.as_ptr()).vtbl;
                    ((*vtbl).set_default_endpoint)(
                        ptr.as_ptr().cast::<c_void>(),
                        PCWSTR(wide_id.as_ptr()),
                        role,
                    )
                    .ok()
                }
                Self::Vista(ptr) => {
                    let vtbl = (*ptr.as_ptr()).vtbl;
                    ((*vtbl).set_default_endpoint)(
                        ptr.as_ptr().cast::<c_void>(),
                        PCWSTR(wide_id.as_ptr()),
                        role,
                    )
                    .ok()
                }
            }
        }
    }
}

impl Drop for PolicyConfig {
    fn drop(&mut self) {
        unsafe {
            match self {
                Self::Current(ptr) => {
                    let vtbl = (*ptr.as_ptr()).vtbl;
                    ((*vtbl).release)(ptr.as_ptr().cast::<c_void>());
                }
                Self::Vista(ptr) => {
                    let vtbl = (*ptr.as_ptr()).vtbl;
                    ((*vtbl).release)(ptr.as_ptr().cast::<c_void>());
                }
            }
        }
    }
}

fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER) }
}

fn device_id(device: &IMMDevice) -> windows::core::Result<String> {
    unsafe {
        let raw = device.GetId()?;
        let id = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        id.map_err(|_| windows::core::Error::empty())
    }
}

fn default_output_id(devices: &IMMDeviceEnumerator) -> Option<String> {
    let device = unsafe { devices.GetDefaultAudioEndpoint(eRender, eMultimedia) }
        .or_else(|_| unsafe { devices.GetDefaultAudioEndpoint(eRender, eConsole) })
        .ok()?;
    device_id(&device).ok()
}

fn read_prop<T>(
    store: &IPropertyStore,
    key: &PROPERTYKEY,
    convert: impl FnOnce(&PROPVARIANT) -> Option<T>,
) -> Option<T> {
    unsafe {
        let mut value = store.GetValue(key).ok()?;
        let out = convert(&value);
        let _ = PropVariantClear(&mut value);
        out
    }
}

fn read_string(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    read_prop(store, key, |value| unsafe {
        let text: PWSTR = PropVariantToStringAlloc(value).ok()?;
        let copy = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        copy
    })
}

fn read_u32(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<u32> {
    read_prop(store, key, |value| unsafe { PropVariantToUInt32(value) }.ok())
}

fn describe(device: &IMMDevice, default_id: Option<&str>) -> Option<Output> {
    let id = device_id(device).ok().filter(|id| !id.is_empty())?;
    let (raw_name, form_factor, enumerator) = match unsafe { device.OpenPropertyStore(STGM_READ) } {
        Ok(store) => (
            read_string(&store, &PKEY_Device_FriendlyName).unwrap_or_default(),
            read_u32(&store, &PKEY_AudioEndpoint_FormFactor).unwrap_or(0),
            read_string(&store, &PKEY_Device_EnumeratorName).unwrap_or_default(),
        ),
        Err(_) => (String::new(), 0, String::new()),
    };
    let name = if raw_name.trim().is_empty() {
        id.clone()
    } else {
        raw_name
    };
    let kind = classify_windows(form_factor, &enumerator, &name);
    let is_default = default_id == Some(id.as_str());
    Some(Output::new(id, name, kind, is_default))
}

fn list_from(devices: &IMMDeviceEnumerator) -> windows::core::Result<Vec<Output>> {
    let default_id = default_output_id(devices);
    let collection = unsafe { devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }?;
    let count = unsafe { collection.GetCount() }?;
    let mut outputs = Vec::with_capacity(count as usize);
    for index in 0..count {
        if let Ok(device) = unsafe { collection.Item(index) }
            && let Some(output) = describe(&device, default_id.as_deref())
        {
            outputs.push(output);
        }
    }
    sort_outputs(&mut outputs);
    Ok(outputs)
}

pub(in crate::audio) fn outputs() -> Result<Vec<Output>> {
    let _apartment = Apartment::enter();
    let devices = enumerator().os()?;
    list_from(&devices).os()
}

fn policy_error(error: windows::core::Error) -> Error {
    if error.code() == E_NOINTERFACE || error.code() == CLASS_NOT_REGISTERED {
        Error::unsupported("switching audio output is unavailable")
    } else if error.code() == HRESULT::from_win32(ERROR_NOT_FOUND.0) {
        Error::not_found("no such output device")
    } else {
        os_error(error)
    }
}

pub(in crate::audio) fn set_output(id: &str) -> Result<()> {
    let _apartment = Apartment::enter();
    let devices = enumerator().os()?;
    let active = list_from(&devices).os()?;
    if !active.iter().any(|output| output.id == id) {
        return Err(Error::not_found("no such output device"));
    }
    let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
    let policy = PolicyConfig::open().map_err(policy_error)?;
    policy.set_default_endpoint(&wide, eConsole).map_err(policy_error)?;
    policy.set_default_endpoint(&wide, eMultimedia).map_err(policy_error)?;
    let _ = policy.set_default_endpoint(&wide, eCommunications);
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Event {
    Changed,
    Stop,
}

#[implement(IMMNotificationClient)]
struct OutputsListener(Sender<Event>);

impl OutputsListener_Impl {
    fn changed(&self) -> windows::core::Result<()> {
        let _ = self.0.send(Event::Changed);
        Ok(())
    }
}

impl IMMNotificationClient_Impl for OutputsListener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
        self.changed()
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        self.changed()
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        self.changed()
    }

    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        _: ERole,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        if flow == eRender {
            self.changed()
        } else {
            Ok(())
        }
    }

    fn OnPropertyValueChanged(
        &self,
        _: &PCWSTR,
        key: &PROPERTYKEY,
    ) -> windows::core::Result<()> {
        if *key == PKEY_Device_FriendlyName
            || *key == PKEY_AudioEndpoint_FormFactor
            || *key == PKEY_Device_EnumeratorName
        {
            self.changed()
        } else {
            Ok(())
        }
    }
}

fn watch_loop(
    sender: Sender<Event>,
    inbox: Receiver<Event>,
    started: Sender<Result<()>>,
    mut report: OutputsReport,
) {
    let _apartment = Apartment::enter();
    let devices = match enumerator() {
        Ok(devices) => devices,
        Err(error) => {
            let _ = started.send(Err(os_error(error)));
            return;
        }
    };
    let watcher: IMMNotificationClient = OutputsListener(sender).into();
    let watching = unsafe { devices.RegisterEndpointNotificationCallback(&watcher) }.is_ok();
    let _ = started.send(Ok(()));
    loop {
        let received = if watching {
            inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            inbox.recv_timeout(POLL_WITHOUT_EVENTS)
        };
        match received {
            Ok(Event::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Event::Changed) | Err(RecvTimeoutError::Timeout) => {
                let mut stop = false;
                while let Ok(next) = inbox.try_recv() {
                    if next == Event::Stop {
                        stop = true;
                        break;
                    }
                }
                if stop {
                    break;
                }
                if let Ok(now) = list_from(&devices) {
                    report(now);
                }
            }
        }
    }
    if watching {
        let _ = unsafe { devices.UnregisterEndpointNotificationCallback(&watcher) };
    }
}

pub(in crate::audio) fn watch_outputs(report: OutputsReport) -> Result<Subscription> {
    let (messages, inbox) = mpsc::channel();
    let (started, ready) = mpsc::channel();
    let sender = messages.clone();
    let thread = thread::Builder::new()
        .name("outputs-watch".into())
        .spawn(move || watch_loop(sender, inbox, started, report))
        .map_err(|error| Error::failed(error.to_string()))?;
    let subscription = Subscription::new(move || {
        let _ = messages.send(Event::Stop);
        if thread.thread().id() != thread::current().id() {
            let _ = thread.join();
        }
    });
    match ready.recv() {
        Ok(Ok(())) => Ok(subscription),
        Ok(Err(error)) => Err(error),
        Err(error) => Err(Error::failed(error.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use app_system_base::Code;

    use super::*;

    #[test]
    fn policy_config_vtables_match_win7_and_vista_slots() {
        let slot = size_of::<usize>();
        assert_eq!(std::mem::offset_of!(PolicyConfigVtbl, release), 2 * slot);
        assert_eq!(
            std::mem::offset_of!(PolicyConfigVtbl, set_default_endpoint),
            13 * slot
        );
        assert_eq!(
            std::mem::offset_of!(PolicyConfigVistaVtbl, release),
            2 * slot
        );
        assert_eq!(
            std::mem::offset_of!(PolicyConfigVistaVtbl, set_default_endpoint),
            12 * slot
        );
    }

    #[test]
    fn policy_error_maps_missing_interface_and_unplugged_device() {
        assert_eq!(
            policy_error(windows::core::Error::from_hresult(E_NOINTERFACE)).code,
            Code::Unsupported
        );
        assert_eq!(
            policy_error(windows::core::Error::from_hresult(CLASS_NOT_REGISTERED)).code,
            Code::Unsupported
        );
        assert_eq!(
            policy_error(windows::core::Error::from_hresult(HRESULT::from_win32(
                ERROR_NOT_FOUND.0
            )))
            .code,
            Code::NotFound
        );
    }
}
