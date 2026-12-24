use std::collections::HashMap;

use app_system_base::{OsResultExt, Result};
use windows::{
    Win32::{
        Foundation::S_OK,
        Media::Audio::{
            AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE,
            Endpoints::IAudioMeterInformation, IAudioSessionControl2, IAudioSessionManager2,
            IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eRender,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize,
            },
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
        },
    },
    core::{Interface, Owned},
};

use super::{Output, Program};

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

pub(super) fn outputs() -> Result<Vec<Output>> {
    let _apartment = Apartment::enter();
    let mut found = HashMap::new();
    let devices: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER) }.os()?;
    let all = unsafe { devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }.os()?;
    for index in 0..unsafe { all.GetCount() }.os()? {
        if let Ok(device) = unsafe { all.Item(index) } {
            let _ = of_device(&device, &mut found);
        }
    }
    Ok(found.into_values().collect())
}

fn of_device(device: &IMMDevice, found: &mut HashMap<u32, Output>) -> windows::core::Result<()> {
    let manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_INPROC_SERVER, None) }?;
    let sessions = unsafe { manager.GetSessionEnumerator() }?;
    for index in 0..unsafe { sessions.GetCount() }? {
        if let Ok(session) = unsafe { sessions.GetSession(index) }
            && let Ok(session) = session.cast::<IAudioSessionControl2>()
            && let Some(output) = output(&session)
        {
            found
                .entry(output.pid)
                .and_modify(|one| {
                    one.active |= output.active;
                    one.peak = one.peak.max(output.peak);
                })
                .or_insert(output);
        }
    }
    Ok(())
}

fn output(session: &IAudioSessionControl2) -> Option<Output> {
    let state = unsafe { session.GetState() }.ok()?;
    if state == AudioSessionStateExpired || unsafe { session.IsSystemSoundsSession() } == S_OK {
        return None;
    }
    let pid = unsafe { session.GetProcessId() }
        .ok()
        .filter(|pid| *pid != 0)?;
    let peak = session
        .cast::<IAudioMeterInformation>()
        .and_then(|meter| unsafe { meter.GetPeakValue() })
        .unwrap_or(0.0);
    Some(Output {
        pid,
        active: state == AudioSessionStateActive,
        peak,
    })
}

pub(super) fn programs() -> Result<Vec<Program>> {
    let snapshot = unsafe { Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).os()?) };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut all = Vec::new();
    let mut more = unsafe { Process32FirstW(*snapshot, &mut entry) }.is_ok();
    while more {
        let name = &entry.szExeFile;
        let end = name
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(name.len());
        all.push(Program {
            pid: entry.th32ProcessID,
            parent: entry.th32ParentProcessID,
            name: String::from_utf16_lossy(&name[..end]),
        });
        more = unsafe { Process32NextW(*snapshot, &mut entry) }.is_ok();
    }
    Ok(all)
}
