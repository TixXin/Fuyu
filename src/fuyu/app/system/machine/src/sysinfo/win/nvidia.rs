use std::ffi::{CStr, c_char, c_void};

use fuyu_system_machine::sysinfo::{DedicatedGpu, GpuRequest};
use windows::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    },
    core::{PCSTR, s, w},
};

const DONE: i32 = 0;
const CORE_SENSOR: u32 = 0;
const NAME_BYTES: usize = 96;

type Device = *mut c_void;
type Plain = unsafe extern "C" fn() -> i32;
type First = unsafe extern "C" fn(u32, *mut Device) -> i32;
type Read<T> = unsafe extern "C" fn(Device, *mut T) -> i32;
type ReadAt<T> = unsafe extern "C" fn(Device, u32, *mut T) -> i32;
type ReadText = unsafe extern "C" fn(Device, *mut c_char, u32) -> i32;

#[repr(C)]
#[derive(Default)]
struct Busy {
    gpu: u32,
    memory: u32,
}

#[repr(C)]
#[derive(Default)]
struct Memory {
    total: u64,
    free: u64,
    used: u64,
}

pub(super) struct Nvidia {
    library: HMODULE,
    device: Device,
    shutdown: Plain,
    busy: Option<Read<Busy>>,
    memory: Option<Read<Memory>>,
    power: Option<Read<u32>>,
    temperature: Option<ReadAt<u32>>,
    name: Option<ReadText>,
}

unsafe impl Send for Nvidia {}

impl Drop for Nvidia {
    fn drop(&mut self) {
        unsafe {
            (self.shutdown)();
            let _ = FreeLibrary(self.library);
        }
    }
}

unsafe fn function<F: Copy>(library: HMODULE, name: PCSTR) -> Option<F> {
    const { assert!(size_of::<F>() == size_of::<usize>()) };
    let found = unsafe { GetProcAddress(library, name) }?;
    Some(unsafe { std::mem::transmute_copy(&found) })
}

impl Nvidia {
    pub(super) fn open() -> Option<Self> {
        unsafe {
            let library =
                LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let found = Self::start(library);
            if found.is_none() {
                let _ = FreeLibrary(library);
            }
            found
        }
    }

    unsafe fn start(library: HMODULE) -> Option<Self> {
        unsafe {
            let init: Plain = function(library, s!("nvmlInit_v2"))?;
            let shutdown: Plain = function(library, s!("nvmlShutdown"))?;
            let first: First = function(library, s!("nvmlDeviceGetHandleByIndex_v2"))?;
            if init() != DONE {
                return None;
            }
            let mut device = std::ptr::null_mut();
            if first(0, &mut device) != DONE {
                shutdown();
                return None;
            }
            Some(Self {
                library,
                device,
                shutdown,
                busy: function(library, s!("nvmlDeviceGetUtilizationRates")),
                memory: function(library, s!("nvmlDeviceGetMemoryInfo")),
                power: function(library, s!("nvmlDeviceGetPowerUsage")),
                temperature: function(library, s!("nvmlDeviceGetTemperature")),
                name: function(library, s!("nvmlDeviceGetName")),
            })
        }
    }

    fn ask<T: Default>(&self, read: Option<Read<T>>) -> Option<T> {
        let mut answer = T::default();
        (unsafe { read?(self.device, &mut answer) } == DONE).then_some(answer)
    }

    pub(super) fn read(&self, request: GpuRequest) -> Option<DedicatedGpu> {
        let temperature_c = self.temperature.and_then(|read| {
            let mut degrees = 0u32;
            let status = unsafe { read(self.device, CORE_SENSOR, &mut degrees) };
            (status == DONE).then(|| f64::from(degrees))
        });
        let memory = if request.memory {
            self.ask(self.memory)
        } else {
            None
        };
        let detail = request.detail;
        let read = DedicatedGpu::new()
            .with_name(if detail { self.card_name() } else { None })
            .with_percent(self.ask(self.busy).map(|busy| f64::from(busy.gpu)))
            .with_temperature_c(temperature_c)
            .with_memory_used_bytes(memory.as_ref().map(|memory| memory.used))
            .with_memory_total_bytes(memory.as_ref().map(|memory| memory.total))
            .with_power_w(self
                .power
                .filter(|_| detail)
                .and_then(|read| self.ask(Some(read)))
                .map(|milliwatts| f64::from(milliwatts) / 1000.0));
        (read != DedicatedGpu::default()).then_some(read)
    }

    fn card_name(&self) -> Option<String> {
        let mut text = [0 as c_char; NAME_BYTES];
        let status = unsafe { self.name?(self.device, text.as_mut_ptr(), NAME_BYTES as u32 - 1) };
        let name = (status == DONE).then(|| unsafe { CStr::from_ptr(text.as_ptr()) })?;
        Some(name.to_string_lossy().into_owned()).filter(|name| !name.is_empty())
    }
}
