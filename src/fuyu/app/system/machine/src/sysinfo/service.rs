use std::{sync::Arc, time::Duration};

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::within_time,
};
use fuyu_system_machine::sysinfo::{
    BaseReading, BaseRequest, BatteryInfo, DiskInfo, GpuRequest, GpuSource, ProgramUse,
    Sysinfo as Contract, TopProgramsRequest,
};

use super::Sysinfo;

const PATIENCE: Duration = Duration::from_secs(10);

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

pub struct SysinfoService(pub Arc<Sysinfo>);

impl Contract for SysinfoService {
    fn base(&self, _: Caller, request: BaseRequest) -> Answer<'_, BaseReading> {
        let sysinfo = Arc::clone(&self.0);
        within_time(PATIENCE, move || sysinfo.base(request))
    }

    fn gpu(&self, _: Caller, request: GpuRequest) -> Answer<'_, GpuSource> {
        let sysinfo = Arc::clone(&self.0);
        within_time(PATIENCE, move || sysinfo.gpu(request))
    }

    fn top_programs(&self, _: Caller, request: TopProgramsRequest) -> Answer<'_, Vec<ProgramUse>> {
        let sysinfo = Arc::clone(&self.0);
        within_time(PATIENCE, move || sysinfo.top_programs(request.limit))
    }

    fn disk(&self, _: Caller, _: ()) -> Answer<'_, Option<DiskInfo>> {
        let sysinfo = Arc::clone(&self.0);
        within_time(PATIENCE, move || sysinfo.disk())
    }

    fn battery(&self, _: Caller, _: ()) -> Answer<'_, Option<BatteryInfo>> {
        let sysinfo = Arc::clone(&self.0);
        within_time(PATIENCE, move || sysinfo.battery())
    }
}
