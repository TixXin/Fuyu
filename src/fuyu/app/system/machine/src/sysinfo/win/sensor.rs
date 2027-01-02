use std::time::{Duration, Instant};

use windows::{
    Win32::System::{
        Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoSetProxyBlanket, CoUninitialize, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
        },
        Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE},
        Variant::VARIANT,
        Wmi::{
            IWbemClassObject, IWbemLocator, WBEM_FLAG_CONNECT_USE_MAX_WAIT, WBEM_FLAG_FORWARD_ONLY,
            WBEM_FLAG_RETURN_IMMEDIATELY, WbemLocator,
        },
    },
    core::{BSTR, PCWSTR, w},
};

use super::counters::{Counters, ZONES};

const LOOK_AGAIN: Duration = Duration::from_secs(5 * 60);
const PATIENCE_MS: i32 = 2_000;
const NAMESPACES: [&str; 2] = [r"ROOT\LibreHardwareMonitor", r"ROOT\OpenHardwareMonitor"];
const QUERY: &str = "SELECT Identifier, Name, Value FROM Sensor WHERE SensorType='Temperature'";
const ZERO_C: f64 = 273.15;

#[derive(Default)]
pub(super) struct Sensor {
    missing_since: Option<Instant>,
}

struct Com;

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

impl Sensor {
    pub(super) fn read(&mut self) -> Option<f64> {
        if self
            .missing_since
            .is_some_and(|since| since.elapsed() < LOOK_AGAIN)
        {
            return None;
        }
        let _com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .is_ok()
            .then_some(Com);
        let found = NAMESPACES
            .iter()
            .find_map(|namespace| pick(&sensors(namespace).ok()?));
        self.missing_since = found.is_none().then(Instant::now);
        found
    }
}

pub(super) fn pick(sensors: &[(String, String, f64)]) -> Option<f64> {
    let of_cpu = |id: &str| id.contains("/intelcpu/") || id.contains("/amdcpu/");
    let cpu: Vec<_> = sensors.iter().filter(|(id, _, _)| of_cpu(id)).collect();
    let whole = |name: &str| {
        ["Package", "Tctl", "Tdie"]
            .iter()
            .any(|part| name.contains(part))
    };
    let whole = cpu
        .iter()
        .find(|(_, name, _)| whole(name))
        .map(|(_, _, value)| *value);
    whole.or_else(|| {
        cpu.iter()
            .map(|(_, _, value)| *value)
            .max_by(f64::total_cmp)
    })
}

fn sensors(namespace: &str) -> windows::core::Result<Vec<(String, String, f64)>> {
    let mut all = Vec::new();
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let none = BSTR::new();
        let server = locator.ConnectServer(
            &BSTR::from(namespace),
            &none,
            &none,
            &none,
            WBEM_FLAG_CONNECT_USE_MAX_WAIT.0,
            &none,
            None,
        )?;
        CoSetProxyBlanket(
            &server,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        let rows = server.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from(QUERY),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?;
        loop {
            let mut row = [None];
            let mut count = 0u32;
            let status = rows.Next(PATIENCE_MS, &mut row, &mut count);
            let Some(row) = row[0].take().filter(|_| status.is_ok() && count == 1) else {
                break;
            };
            let text = |name| {
                let text = value(&row, name).and_then(|value| BSTR::try_from(&value).ok());
                text.unwrap_or_default().to_string()
            };
            let degrees = value(&row, w!("Value")).and_then(|value| f64::try_from(&value).ok());
            if let Some(degrees) = degrees {
                all.push((text(w!("Identifier")), text(w!("Name")), degrees));
            }
        }
    }
    Ok(all)
}

fn value(row: &IWbemClassObject, name: PCWSTR) -> Option<VARIANT> {
    let mut value = VARIANT::default();
    unsafe { row.Get(name, 0, &mut value, None, None) }.ok()?;
    Some(value)
}

#[derive(Default)]
pub(super) struct Zones {
    tried: bool,
    counters: Option<Counters>,
}

impl Zones {
    pub(super) fn read(&mut self) -> Option<f64> {
        if !self.tried {
            self.tried = true;
            self.counters = Counters::open(&[ZONES]).ok();
        }
        let counters = self.counters.as_ref()?;
        counters.collect().ok()?;
        warmest(&counters.values(0))
    }
}

pub(super) fn warmest(zones: &[(String, f64)]) -> Option<f64> {
    let warmest = zones
        .iter()
        .map(|(_, tenths)| *tenths)
        .filter(|tenths| *tenths > 0.0);
    let warmest = warmest.max_by(f64::total_cmp)?;
    Some(((warmest / 10.0 - ZERO_C) * 10.0).round() / 10.0)
}
