use std::{
    ffi::{CStr, c_int, c_void},
    sync::OnceLock,
};

use app_system_base::{Error, Result, subscription::Subscription};
use fuyu_system_machine::sysinfo::{
    BatteryInfo, CpuTemperature, DiskInfo, GpuRequest, GpuSource,
};

use super::{About, Card, Core, Memory, Meter, Report, Task};

mod displays;
mod graphics;
mod programs;
#[cfg(test)]
mod tests;

const CARDS: [&str; 3] = ["en", "awdl", "llw"];
const ONE_CARD: c_int = 2;
const ITS_COUNTERS: c_int = 1;
const TICKS: usize = 4;
const IDLE: usize = 2;

unsafe extern "C" {
    static mach_task_self_: libc::mach_port_t;
    fn mach_host_self() -> libc::mach_port_t;
    fn mach_continuous_time() -> u64;
    fn mach_timebase_info(info: *mut [u32; 2]) -> c_int;
}

fn host() -> libc::mach_port_t {
    static HOST: OnceLock<libc::mach_port_t> = OnceLock::new();
    *HOST.get_or_init(|| unsafe { mach_host_self() })
}

fn nanoseconds(ticks: u64) -> u64 {
    static BASE: OnceLock<[u32; 2]> = OnceLock::new();
    let [above, below] = *BASE.get_or_init(|| {
        let mut base = [1, 1];
        let read = unsafe { mach_timebase_info(&mut base) };
        if read == 0 && base[1] != 0 { base } else { [1, 1] }
    });
    let whole = u128::from(ticks) * u128::from(above) / u128::from(below);
    u64::try_from(whole).unwrap_or(u64::MAX)
}

fn cores() -> Vec<Core> {
    let mut count = 0;
    let mut told: libc::processor_info_array_t = std::ptr::null_mut();
    let mut length = 0;
    let status = unsafe {
        libc::host_processor_info(
            host(),
            libc::PROCESSOR_CPU_LOAD_INFO,
            &mut count,
            &mut told,
            &mut length,
        )
    };
    if status != libc::KERN_SUCCESS || told.is_null() {
        return Vec::new();
    }
    let length = length as usize;
    let ticks = unsafe { std::slice::from_raw_parts(told, length) };
    let cores = ticks.as_chunks::<TICKS>().0.iter().map(|core| {
        let core = core.map(|ticks| u64::from(ticks.cast_unsigned()));
        let all: u64 = core.iter().sum();
        Core { busy: all - core[IDLE], total: all }
    });
    let cores = cores.collect();
    unsafe { libc::vm_deallocate(mach_task_self_, told as usize, length * size_of::<c_int>()) };
    cores
}

fn system_number(name: &CStr) -> Option<u64> {
    let mut number = 0u64;
    let mut size = size_of::<u64>();
    let into = (&raw mut number).cast::<c_void>();
    let status =
        unsafe { libc::sysctlbyname(name.as_ptr(), into, &mut size, std::ptr::null_mut(), 0) };
    (status == 0 && size == size_of::<u64>()).then_some(number)
}

fn system_text(name: &CStr) -> Option<String> {
    let mut text = vec![0u8; 256];
    let mut size = text.len();
    let into = text.as_mut_ptr().cast::<c_void>();
    let status =
        unsafe { libc::sysctlbyname(name.as_ptr(), into, &mut size, std::ptr::null_mut(), 0) };
    if status != 0 {
        return None;
    }
    let text = CStr::from_bytes_until_nul(&text).ok()?.to_string_lossy();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn memory_total() -> u64 {
    system_number(c"hw.memsize").unwrap_or(0)
}

fn in_use(stats: &libc::vm_statistics64) -> u64 {
    let apps = stats.internal_page_count.saturating_sub(stats.purgeable_count);
    u64::from(apps) + u64::from(stats.wire_count) + u64::from(stats.compressor_page_count)
}

fn memory_used() -> Option<u64> {
    let mut stats: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
    let mut count = libc::HOST_VM_INFO64_COUNT;
    let into = (&raw mut stats).cast::<c_int>();
    let status =
        unsafe { libc::host_statistics64(host(), libc::HOST_VM_INFO64, into, &mut count) };
    if status != libc::KERN_SUCCESS {
        return None;
    }
    let page = unsafe { libc::vm_page_size } as u64;
    Some((in_use(&stats) * page).min(memory_total()))
}

fn is_card(name: &str) -> bool {
    CARDS.iter().any(|kind| {
        name.strip_prefix(kind)
            .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()))
    })
}

#[repr(C)]
struct Counted {
    name: [u8; libc::IFNAMSIZ],
    state: [u32; 9],
    data: libc::if_data64,
}

fn counted(index: u32) -> Option<Card> {
    let index = c_int::try_from(index).ok()?;
    let mut name = [libc::CTL_NET, libc::PF_LINK, 0, ONE_CARD, index, ITS_COUNTERS];
    let mut counted: Counted = unsafe { std::mem::zeroed() };
    let mut size = size_of::<Counted>();
    let into = (&raw mut counted).cast::<c_void>();
    let status =
        unsafe { libc::sysctl(name.as_mut_ptr(), 6, into, &mut size, std::ptr::null_mut(), 0) };
    if status != 0 || size != size_of::<Counted>() {
        return None;
    }
    Some(Card {
        name: CStr::from_bytes_until_nul(&counted.name).ok()?.to_str().ok()?.to_owned(),
        received: counted.data.ifi_ibytes,
        sent: counted.data.ifi_obytes,
    })
}

fn cards() -> Vec<Card> {
    let list = unsafe { libc::if_nameindex() };
    if list.is_null() {
        return Vec::new();
    }
    let mut cards = Vec::new();
    for at in 0.. {
        let one = unsafe { &*list.add(at) };
        if one.if_index == 0 || one.if_name.is_null() {
            break;
        }
        let name = unsafe { CStr::from_ptr(one.if_name) };
        if name.to_str().is_ok_and(is_card) {
            cards.extend(counted(one.if_index));
        }
    }
    unsafe { libc::if_freenameindex(list) };
    cards
}

fn uptime_seconds() -> u64 {
    nanoseconds(unsafe { mach_continuous_time() }) / 1_000_000_000
}

fn processor() -> String {
    system_text(c"machdep.cpu.brand_string").unwrap_or_default()
}

fn computer() -> String {
    let name = system_text(c"kern.hostname").unwrap_or_default();
    name.strip_suffix(".local").unwrap_or(&name).to_owned()
}

fn disk() -> Option<DiskInfo> {
    let mut stats: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c"/".as_ptr(), &mut stats) } != 0 {
        return None;
    }
    let block = u64::from(stats.f_bsize);
    let total = stats.f_blocks.saturating_mul(block);
    (total > 0).then(|| DiskInfo {
        mount: "/".to_owned(),
        free_bytes: stats.f_bavail.saturating_mul(block),
        total_bytes: total,
    })
}

fn found<T>(all: Vec<T>, what: &str) -> Result<Vec<T>> {
    if all.is_empty() {
        return Err(Error::failed(format!("macOS did not tell about {what}")));
    }
    Ok(all)
}

#[derive(Default)]
pub struct System;

impl Meter for System {
    fn about(&self) -> About {
        About {
            cpu_model: processor(),
            hostname: computer(),
        }
    }

    fn uptime_sec(&self) -> u64 {
        uptime_seconds()
    }

    fn cores(&self) -> Result<Vec<Core>> {
        found(cores(), "the processor")
    }

    fn memory(&self, used: bool) -> Result<Memory> {
        Ok(Memory {
            used: used.then(memory_used).flatten(),
            total: memory_total(),
        })
    }

    fn cards(&self) -> Result<Vec<Card>> {
        Ok(cards())
    }

    fn cpu_temperature(&self) -> CpuTemperature {
        CpuTemperature::default()
    }

    fn gpu(&self, request: GpuRequest) -> Result<GpuSource> {
        Ok(GpuSource {
            shared: graphics::card(request.detail, request.memory),
            ..GpuSource::default()
        })
    }

    fn tasks(&self) -> Result<Vec<Task>> {
        found(programs::running(), "the programs that run")
    }

    fn path_of(&self, pid: u32) -> Option<String> {
        programs::path_of(pid)
    }

    fn disk(&self) -> Result<Option<DiskInfo>> {
        Ok(disk())
    }

    fn battery(&self) -> Result<Option<BatteryInfo>> {
        Ok(graphics::battery())
    }

    fn watch_displays(&self, report: Report) -> Result<Subscription> {
        Ok(displays::watch(report))
    }
}
