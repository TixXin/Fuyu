use app_system_base::{Error, Result, subscription::Subscription};
use fuyu_system_machine::sysinfo::{BatteryInfo, CpuTemperature, DiskInfo, GpuRequest, GpuSource};

use super::{About, Card, Core, Memory, Meter, Report, Task};

#[derive(Default)]
pub struct System;

fn missing<T>() -> Result<T> {
    Err(Error::unsupported("macOS does not measure this yet"))
}

impl Meter for System {
    fn about(&self) -> About {
        About::default()
    }

    fn uptime_sec(&self) -> u64 {
        0
    }

    fn cores(&self) -> Result<Vec<Core>> {
        missing()
    }

    fn memory(&self, _used: bool) -> Result<Memory> {
        missing()
    }

    fn cards(&self) -> Result<Vec<Card>> {
        missing()
    }

    fn cpu_temperature(&self) -> CpuTemperature {
        CpuTemperature::default()
    }

    fn gpu(&self, _request: GpuRequest) -> Result<GpuSource> {
        missing()
    }

    fn tasks(&self) -> Result<Vec<Task>> {
        missing()
    }

    fn path_of(&self, _pid: u32) -> Option<String> {
        None
    }

    fn disk(&self) -> Result<Option<DiskInfo>> {
        missing()
    }

    fn battery(&self) -> Result<Option<BatteryInfo>> {
        missing()
    }

    fn watch_displays(&self, _report: Report) -> Result<Subscription> {
        missing()
    }
}
