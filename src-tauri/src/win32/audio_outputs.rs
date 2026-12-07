use std::{ffi::c_void, ptr::NonNull};

use windows::{
    core::{GUID, HRESULT, IUnknown, Interface, Result, PCWSTR, PWSTR},
    Win32::{
        Devices::FunctionDiscovery::{PKEY_Device_EnumeratorName, PKEY_Device_FriendlyName},
        Foundation::{E_INVALIDARG, PROPERTYKEY},
        Media::Audio::{
            eCommunications, eConsole, eMultimedia, eRender, ERole, IMMDevice,
            PKEY_AudioEndpoint_FormFactor, DEVICE_STATE_ACTIVE,
        },
        System::Com::{
            CoCreateInstance, CoTaskMemFree,
            StructuredStorage::{
                PropVariantClear, PropVariantToStringAlloc, PropVariantToUInt32, PROPVARIANT,
            },
            CLSCTX_ALL, STGM_READ,
        },
        UI::Shell::PropertiesSystem::IPropertyStore,
    },
};

use super::audio::AudioDevices;

const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const IID_POLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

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
struct PolicyConfigRaw {
    vtbl: *const PolicyConfigVtbl,
}

struct PolicyConfig(NonNull<PolicyConfigRaw>);

impl PolicyConfig {
    fn open() -> Result<Self> {
        unsafe {
            let unknown: IUnknown = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL)?;
            let mut raw: *mut c_void = std::ptr::null_mut();
            unknown.query(&IID_POLICY_CONFIG, &mut raw).ok()?;
            let ptr = NonNull::new(raw.cast::<PolicyConfigRaw>())
                .ok_or_else(windows::core::Error::empty)?;
            Ok(Self(ptr))
        }
    }

    fn set_default_endpoint(&self, wide_id: &[u16], role: ERole) -> Result<()> {
        unsafe {
            let vtbl = (*self.0.as_ptr()).vtbl;
            ((*vtbl).set_default_endpoint)(
                self.0.as_ptr().cast::<c_void>(),
                PCWSTR(wide_id.as_ptr()),
                role,
            )
            .ok()
        }
    }
}

impl Drop for PolicyConfig {
    fn drop(&mut self) {
        unsafe {
            let vtbl = (*self.0.as_ptr()).vtbl;
            ((*vtbl).release)(self.0.as_ptr().cast::<c_void>());
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AudioOutputInfo {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) form_factor: u32,
    pub(crate) enumerator: String,
}

pub(crate) fn active_outputs() -> Result<Vec<AudioOutputInfo>> {
    let devices = AudioDevices::open()?;
    active_outputs_from(&devices)
}

pub(crate) fn active_outputs_from(devices: &AudioDevices) -> Result<Vec<AudioOutputInfo>> {
    unsafe {
        let collection = devices.0.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let count = collection.GetCount()?;
        let mut outputs = Vec::with_capacity(count as usize);
        for index in 0..count {
            if let Ok(output) = collection.Item(index).and_then(|device| describe(&device)) {
                outputs.push(output);
            }
        }
        Ok(outputs)
    }
}

pub(crate) fn default_output_id(devices: &AudioDevices) -> Option<String> {
    let output = devices.default_render_output().ok()?;
    device_id(&output.0).ok()
}

pub(crate) fn set_default_output(id: &str) -> Result<()> {
    if id.is_empty() {
        return Err(windows::core::Error::from_hresult(E_INVALIDARG));
    }
    let devices = AudioDevices::open()?;
    let active = active_outputs_from(&devices)?;
    if !active.iter().any(|output| output.id == id) {
        return Err(windows::core::Error::from_hresult(E_INVALIDARG));
    }
    let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
    let policy = PolicyConfig::open()?;
    policy.set_default_endpoint(&wide, eConsole)?;
    policy.set_default_endpoint(&wide, eMultimedia)?;
    let _ = policy.set_default_endpoint(&wide, eCommunications);
    Ok(())
}

fn device_id(device: &IMMDevice) -> Result<String> {
    unsafe {
        let raw = device.GetId()?;
        let id = raw.to_string();
        CoTaskMemFree(Some(raw.0 as *const _));
        id.map_err(|_| windows::core::Error::empty())
    }
}

fn describe(device: &IMMDevice) -> Result<AudioOutputInfo> {
    let id = device_id(device)?;
    let store = unsafe { device.OpenPropertyStore(STGM_READ)? };
    Ok(AudioOutputInfo {
        id,
        name: read_string(&store, &PKEY_Device_FriendlyName).unwrap_or_default(),
        form_factor: read_u32(&store, &PKEY_AudioEndpoint_FormFactor).unwrap_or(0),
        enumerator: read_string(&store, &PKEY_Device_EnumeratorName).unwrap_or_default(),
    })
}

fn read<T>(
    store: &IPropertyStore,
    key: &PROPERTYKEY,
    convert: impl FnOnce(&PROPVARIANT) -> Option<T>,
) -> Option<T> {
    unsafe {
        let mut value = store.GetValue(key).ok()?;
        let result = convert(&value);
        let _ = PropVariantClear(&mut value);
        result
    }
}

fn read_string(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    read(store, key, |value| unsafe {
        let text: PWSTR = PropVariantToStringAlloc(value).ok()?;
        let copy = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as *const _));
        copy
    })
}

fn read_u32(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<u32> {
    read(store, key, |value| unsafe { PropVariantToUInt32(value) }.ok())
}
