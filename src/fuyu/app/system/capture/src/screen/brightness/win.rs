use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Devices::Display::{
            DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
            GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR, SetMonitorBrightness,
        },
        Foundation::{E_FAIL, HANDLE},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoSetProxyBlanket, CoUninitialize, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
            },
            Variant::VARIANT,
            Wmi::{
                IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
                WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE, WbemLocator,
            },
        },
    },
    core::{BSTR, Result, w},
};

use super::{
    monitors,
    rule::{percent_of_range, value_in_range},
};

const AUTHN_WINNT: u32 = 10;
const AUTHZ_NONE: u32 = 0;
const READ_TIMEOUT_MS: i32 = 1000;
const EXTERNAL_POLL: Duration = Duration::from_secs(5);

struct Apartment(bool);

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

struct Internal {
    services: IWbemServices,
    _apartment: Apartment,
}

impl Internal {
    fn open() -> Result<Self> {
        let apartment = Apartment(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok());
        unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let empty = BSTR::new();
            let services = locator.ConnectServer(
                &BSTR::from(r"ROOT\WMI"),
                &empty,
                &empty,
                &empty,
                0,
                &empty,
                None,
            )?;
            CoSetProxyBlanket(
                &services,
                AUTHN_WINNT,
                AUTHZ_NONE,
                None,
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            Ok(Self {
                services,
                _apartment: apartment,
            })
        }
    }

    fn first(&self, query: &str) -> Option<IWbemClassObject> {
        let flags =
            WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0);
        unsafe {
            let found = self
                .services
                .ExecQuery(&BSTR::from("WQL"), &BSTR::from(query), flags, None)
                .ok()?;
            let mut rows: [Option<IWbemClassObject>; 1] = [None];
            let mut returned = 0u32;
            let _ = found.Next(READ_TIMEOUT_MS, &mut rows, &mut returned);
            rows[0].take().filter(|_| returned == 1)
        }
    }

    fn percent(&self) -> Option<u32> {
        let row =
            self.first("SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active = TRUE")?;
        let mut value = VARIANT::default();
        unsafe { row.Get(w!("CurrentBrightness"), 0, &mut value, None, None) }.ok()?;
        u32::try_from(&value).ok().map(|percent| percent.min(100))
    }

    fn methods_path(&self) -> Option<BSTR> {
        let row =
            self.first("SELECT __PATH FROM WmiMonitorBrightnessMethods WHERE Active = TRUE")?;
        let mut value = VARIANT::default();
        unsafe { row.Get(w!("__PATH"), 0, &mut value, None, None) }.ok()?;
        BSTR::try_from(&value).ok().filter(|path| !path.is_empty())
    }

    fn set_percent(&self, percent: u32) -> Result<()> {
        let missing = || windows::core::Error::from(E_FAIL);
        let path = self.methods_path().ok_or_else(missing)?;
        unsafe {
            let mut class = None;
            self.services.GetObject(
                &BSTR::from("WmiMonitorBrightnessMethods"),
                WBEM_GENERIC_FLAG_TYPE(0),
                None,
                Some(&mut class),
                None,
            )?;
            let class: IWbemClassObject = class.ok_or_else(missing)?;
            let mut signature = None;
            class.GetMethod(
                w!("WmiSetBrightness"),
                0,
                &mut signature,
                std::ptr::null_mut(),
            )?;
            let input = signature.ok_or_else(missing)?.SpawnInstance(0)?;
            input.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
            input.Put(
                w!("Brightness"),
                0,
                &VARIANT::from(percent.min(100) as i32),
                0,
            )?;
            self.services.ExecMethod(
                &path,
                &BSTR::from("WmiSetBrightness"),
                WBEM_GENERIC_FLAG_TYPE(0),
                None,
                &input,
                None,
                None,
            )
        }
    }
}

struct External(Vec<PHYSICAL_MONITOR>);

impl External {
    fn open() -> Self {
        let mut all = Vec::new();
        for screen in monitors::handles() {
            let mut count = 0u32;
            if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(screen, &mut count) }.is_err()
                || count == 0
            {
                continue;
            }
            let mut found = vec![PHYSICAL_MONITOR::default(); count as usize];
            if unsafe { GetPhysicalMonitorsFromHMONITOR(screen, &mut found) }.is_ok() {
                all.extend(found);
            }
        }
        Self(all)
    }

    fn handles(&self) -> impl Iterator<Item = HANDLE> + '_ {
        self.0.iter().map(|monitor| monitor.hPhysicalMonitor)
    }
}

impl Drop for External {
    fn drop(&mut self) {
        if !self.0.is_empty() {
            let _ = unsafe { DestroyPhysicalMonitors(&self.0) };
        }
    }
}

fn range(monitor: HANDLE) -> Option<(u32, u32, u32)> {
    let (mut low, mut current, mut high) = (0u32, 0u32, 0u32);
    let ok = unsafe { GetMonitorBrightness(monitor, &mut low, &mut current, &mut high) } != 0;
    (ok && high > low).then_some((low, current, high))
}

fn set_first_external<H: Copy>(
    handles: impl IntoIterator<Item = H>,
    mut read_range: impl FnMut(H) -> Option<(u32, u32, u32)>,
    mut apply: impl FnMut(H, u32) -> bool,
    percent: u32,
) -> bool {
    for monitor in handles {
        if let Some((low, _, high)) = read_range(monitor) {
            let value = value_in_range(low, percent, high);
            return apply(monitor, value);
        }
    }
    false
}

struct ExternalCache {
    reading: Option<(Instant, u64, u32)>,
    interval: Duration,
    writes: Arc<AtomicU64>,
}

impl ExternalCache {
    fn new(interval: Duration, writes: Arc<AtomicU64>) -> Self {
        Self {
            reading: None,
            interval,
            writes,
        }
    }

    fn clear(&mut self) {
        self.reading = None;
    }

    fn read(&mut self, now: Instant, fetch: impl FnOnce() -> Option<u32>) -> Option<u32> {
        let before = self.writes.load(Ordering::Acquire);
        if before & 1 == 0
            && let Some((at, seen, percent)) = self.reading
            && seen == before
            && now.saturating_duration_since(at) < self.interval
        {
            return Some(percent);
        }
        let percent = fetch();
        let after = self.writes.load(Ordering::Acquire);
        self.reading = if before & 1 == 0 && after == before {
            percent.map(|value| (now, before, value))
        } else {
            None
        };
        percent
    }
}

pub struct Panel {
    internal: Option<Internal>,
    external: Option<External>,
    cached_external: ExternalCache,
}

fn read_external_now(slot: &mut Option<External>) -> Option<u32> {
    let external = slot.get_or_insert_with(External::open);
    if let Some((low, current, high)) = external.handles().find_map(range) {
        return Some(percent_of_range(low, current, high));
    }
    *slot = None;
    let fresh = External::open();
    let found = fresh.handles().find_map(range);
    if found.is_some() {
        *slot = Some(fresh);
    }
    found.map(|(low, current, high)| percent_of_range(low, current, high))
}

impl Panel {
    pub fn open() -> Self {
        Self::open_with(Arc::new(AtomicU64::new(0)))
    }

    pub fn open_with(writes: Arc<AtomicU64>) -> Self {
        Self {
            internal: Internal::open().ok(),
            external: None,
            cached_external: ExternalCache::new(EXTERNAL_POLL, writes),
        }
    }

    pub fn read(&mut self) -> Option<(u32, bool)> {
        if let Some(internal) = &self.internal
            && let Some(percent) = internal.percent()
        {
            self.external = None;
            self.cached_external.clear();
            return Some((percent, internal.methods_path().is_some()));
        }
        let external = &mut self.external;
        let percent = self
            .cached_external
            .read(Instant::now(), || read_external_now(external));
        percent.map(|value| (value, true))
    }

    pub fn set_percent(&self, percent: u32) -> std::result::Result<(), String> {
        if let Some(internal) = &self.internal
            && internal.percent().is_some()
        {
            return internal
                .set_percent(percent)
                .map_err(|error| error.to_string());
        }
        let external = External::open();
        let changed = set_first_external(
            external.handles(),
            range,
            |monitor, value| unsafe { SetMonitorBrightness(monitor, value) } != 0,
            percent,
        );
        changed
            .then_some(())
            .ok_or_else(|| "No display accepts a brightness change.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_first_external_changes_only_the_first_adjustable_monitor() {
        let mut applied = Vec::new();
        let ok = set_first_external(
            [10u32, 20, 30],
            |id| (id != 10).then_some((0, 50, 100)),
            |id, value| {
                applied.push((id, value));
                true
            },
            75,
        );
        assert!(ok);
        assert_eq!(applied, [(20, 75)]);
    }

    #[test]
    fn external_cache_reuses_reading_until_interval_elapses_or_brightness_is_written() {
        let writes = Arc::new(AtomicU64::new(0));
        let mut cache = ExternalCache::new(Duration::from_secs(5), Arc::clone(&writes));
        let start = Instant::now();
        let mut calls = 0;
        let first = cache.read(start, || {
            calls += 1;
            Some(40)
        });
        let cached = cache.read(start + Duration::from_secs(4), || {
            calls += 1;
            Some(80)
        });
        let refreshed = cache.read(start + Duration::from_secs(5), || {
            calls += 1;
            Some(80)
        });
        assert_eq!((first, cached, refreshed, calls), (Some(40), Some(40), Some(80), 2));
        writes.store(2, Ordering::Release);
        let after_write = cache.read(start + Duration::from_secs(6), || {
            calls += 1;
            Some(65)
        });
        assert_eq!((after_write, calls), (Some(65), 3));
        let during_write = cache.read(start + Duration::from_secs(11), || {
            calls += 1;
            writes.store(4, Ordering::Release);
            Some(55)
        });
        let after_race = cache.read(start + Duration::from_secs(11), || {
            calls += 1;
            Some(90)
        });
        assert_eq!((during_write, after_race, calls), (Some(55), Some(90), 5));
        cache.clear();
        let after_clear = cache.read(start + Duration::from_secs(12), || {
            calls += 1;
            Some(95)
        });
        assert_eq!((after_clear, calls), (Some(95), 6));
    }
}
