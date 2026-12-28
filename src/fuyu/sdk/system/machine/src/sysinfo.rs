//! `sysinfo/v1`: how busy the computer is.
//!
//! Nothing is measured unless somebody asks. The busy percentages cover the time since the last
//! time anybody asked; when that is long ago, or never, the call takes a short sample of its own.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "sysinfo/v1";
/// The most programs [`Sysinfo::top_programs`] ranks in each order.
pub const MAX_PROGRAMS: u32 = 50;

/// Which of the readings that take extra work are wanted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct BaseRequest {
    /// The memory in use.
    pub memory: bool,
    /// The network speed.
    pub network: bool,
    /// The temperature of the processor.
    pub cpu_temperature: bool,
}

impl BaseRequest {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(BaseRequest {
    with_memory => memory: bool,
    with_network => network: bool,
    with_cpu_temperature => cpu_temperature: bool,
});

/// How fast data moves through the network cards, loopback and virtual ones left out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct NetworkRate {
    /// Bytes received in a second.
    pub down_bytes_per_sec: u64,
    /// Bytes sent in a second.
    pub up_bytes_per_sec: u64,
}

impl NetworkRate {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(NetworkRate {
    with_down_bytes_per_sec => down_bytes_per_sec: u64,
    with_up_bytes_per_sec => up_bytes_per_sec: u64,
});

/// The temperature of the processor, in degrees Celsius.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct CpuTemperature {
    /// From a sensor in the processor, when a program that reads it is running.
    pub sensor_c: Option<f64>,
    /// The warmest thermal zone of the mainboard. Some boards report one that never changes.
    pub zone_c: Option<f64>,
}

impl CpuTemperature {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(CpuTemperature { with_sensor_c => sensor_c: Option<f64>, with_zone_c => zone_c: Option<f64> });

/// The readings that are cheap to take.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct BaseReading {
    /// How busy the processor is, 0 to 100.
    pub cpu_percent: f64,
    /// How busy each core is, 0 to 100.
    pub cores: Vec<f64>,
    /// The name of the processor.
    pub cpu_model: String,
    /// The memory in use; none when it was not asked for. On macOS counted as Activity Monitor
    /// does.
    pub memory_used_bytes: Option<u64>,
    /// The memory of the computer.
    pub memory_total_bytes: u64,
    /// How long ago the computer started.
    pub uptime_sec: u64,
    /// The name of the computer.
    pub hostname: String,
    /// `x86_64` or `aarch64`.
    pub arch: String,
    /// The network speed; none when it was not asked for or there is nothing to compare with yet.
    pub network: Option<NetworkRate>,
    /// The temperature; none when it was not asked for. Always empty on macOS.
    pub cpu_temperature: Option<CpuTemperature>,
}

impl BaseReading {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(BaseReading {
    with_cpu_percent => cpu_percent: f64,
    with_cores => cores: Vec<f64>,
    with_cpu_model => cpu_model: String,
    with_memory_used_bytes => memory_used_bytes: Option<u64>,
    with_memory_total_bytes => memory_total_bytes: u64,
    with_uptime_sec => uptime_sec: u64,
    with_hostname => hostname: String,
    with_arch => arch: String,
    with_network => network: Option<NetworkRate>,
    with_cpu_temperature => cpu_temperature: Option<CpuTemperature>,
});

/// How much to read of the graphics cards.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct GpuRequest {
    /// The name and the power draw too.
    pub detail: bool,
    /// The memory in use.
    pub memory: bool,
}

impl GpuRequest {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(GpuRequest { with_detail => detail: bool, with_memory => memory: bool });

/// What the driver of an NVIDIA card tells about it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct DedicatedGpu {
    /// The name of the card.
    pub name: Option<String>,
    /// How busy it is, 0 to 100.
    pub percent: Option<f64>,
    /// Its temperature in degrees Celsius.
    pub temperature_c: Option<f64>,
    /// Its memory in use.
    pub memory_used_bytes: Option<u64>,
    /// Its memory.
    pub memory_total_bytes: Option<u64>,
    /// What it draws, in watts.
    pub power_w: Option<f64>,
}

impl DedicatedGpu {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(DedicatedGpu {
    with_name => name: Option<String>,
    with_percent => percent: Option<f64>,
    with_temperature_c => temperature_c: Option<f64>,
    with_memory_used_bytes => memory_used_bytes: Option<u64>,
    with_memory_total_bytes => memory_total_bytes: Option<u64>,
    with_power_w => power_w: Option<f64>,
});

/// One engine of a graphics card.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct GpuEngine {
    /// What it does, as Windows names it: `3D`, `Copy`, `VideoDecode` and so on.
    pub kind: String,
    /// How busy it is, 0 to 100.
    pub percent: f64,
}

impl GpuEngine {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(GpuEngine { with_kind => kind: String, with_percent => percent: f64 });

/// A graphics card and its engines, on Windows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct GpuAdapter {
    /// Stays the same until the computer restarts.
    pub id: String,
    /// The name of the card.
    pub name: Option<String>,
    /// Its own memory in use, whether or not it was asked for.
    pub memory_used_bytes: Option<u64>,
    /// Its engines.
    pub engines: Vec<GpuEngine>,
}

impl GpuAdapter {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(GpuAdapter {
    with_id => id: String,
    with_name => name: Option<String>,
    with_memory_used_bytes => memory_used_bytes: Option<u64>,
    with_engines => engines: Vec<GpuEngine>,
});

/// The graphics processor of a Mac, which has no memory of its own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct SharedGpu {
    /// Its name.
    pub name: Option<String>,
    /// How busy it is, 0 to 100.
    pub percent: f64,
    /// The part of the computer's memory it uses; none when it was not asked for.
    pub memory_used_bytes: Option<u64>,
}

impl SharedGpu {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(SharedGpu {
    with_name => name: Option<String>,
    with_percent => percent: f64,
    with_memory_used_bytes => memory_used_bytes: Option<u64>,
});

/// Everything known of the graphics cards.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct GpuSource {
    /// The first NVIDIA card, on Windows.
    pub nvidia: Option<DedicatedGpu>,
    /// Every card, on Windows.
    pub adapters: Vec<GpuAdapter>,
    /// The graphics processor, on macOS.
    pub shared: Option<SharedGpu>,
    /// Whether there is nothing to compare with yet; ask again in a second.
    pub pending: bool,
}

impl GpuSource {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(GpuSource {
    with_nvidia => nvidia: Option<DedicatedGpu>,
    with_adapters => adapters: Vec<GpuAdapter>,
    with_shared => shared: Option<SharedGpu>,
    with_pending => pending: bool,
});

/// How many programs to rank.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct TopProgramsRequest {
    /// The programs wanted in each order, at most [`MAX_PROGRAMS`].
    pub limit: u32,
}

impl TopProgramsRequest {
    pub const fn new(limit: u32) -> Self {
        Self { limit }
    }
}

/// A program: all its processes together.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct ProgramUse {
    /// The file name of the program, or on macOS of the app it is part of.
    pub name: String,
    /// The number of its processes.
    pub count: u32,
    /// Its share of the whole processor, 0 to 100.
    pub cpu_percent: f64,
    /// Its memory, what it shares with other programs left out.
    pub memory_bytes: u64,
    /// The full path of the program, with forward slashes.
    pub path: Option<String>,
    /// Whether it is Fuyu.
    pub is_self: bool,
}

impl ProgramUse {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(ProgramUse {
    with_name => name: String,
    with_count => count: u32,
    with_cpu_percent => cpu_percent: f64,
    with_memory_bytes => memory_bytes: u64,
    with_path => path: Option<String>,
    with_is_self => is_self: bool,
});

/// The disk the system is on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct DiskInfo {
    /// `C:` or `/`.
    pub mount: String,
    /// The space the user can still fill.
    pub free_bytes: u64,
    /// Its size.
    pub total_bytes: u64,
}

impl DiskInfo {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(DiskInfo {
    with_mount => mount: String,
    with_free_bytes => free_bytes: u64,
    with_total_bytes => total_bytes: u64,
});

/// The battery of the computer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct BatteryInfo {
    /// How full it is, 0 to 100.
    pub percent: f64,
    /// Whether it is being charged.
    pub charging: bool,
    /// Whether the computer is on mains power; a full battery is not charging then.
    pub plugged_in: bool,
    /// Minutes until it is empty; none on mains power or while the system does not know.
    pub remaining_minutes: Option<u32>,
    /// Minutes until it is full; none when it is not charging or while the system does not know.
    /// On Windows worked out from the charge still missing and the present rate.
    pub time_to_full_minutes: Option<u32>,
    /// The power into the battery in milliwatts, negative while it drains; none when not known.
    pub rate_mw: Option<i32>,
    /// What it can still hold of what it held when new, 0 to 100; none when not known.
    pub health_percent: Option<f64>,
}

impl BatteryInfo {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(BatteryInfo {
    with_percent => percent: f64,
    with_charging => charging: bool,
    with_plugged_in => plugged_in: bool,
    with_remaining_minutes => remaining_minutes: Option<u32>,
    with_time_to_full_minutes => time_to_full_minutes: Option<u32>,
    with_rate_mw => rate_mw: Option<i32>,
    with_health_percent => health_percent: Option<f64>,
});

/// Whether anybody can see the screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct DisplaysAwake {
    /// False while the screens are switched off to save power.
    pub awake: bool,
}

impl DisplaysAwake {
    pub const fn new(awake: bool) -> Self {
        Self { awake }
    }
}

impl Default for DisplaysAwake {
    fn default() -> Self {
        Self { awake: true }
    }
}

service! {
    /// How busy the computer is.
    pub trait Sysinfo as SysinfoV1 = "sysinfo/v1" {
        /// The processor, the memory, the network and what the computer is.
        async fn base(BaseRequest) -> BaseReading;
        /// The graphics cards.
        async fn gpu(GpuRequest) -> GpuSource;
        /// The programs that use the most of the processor and those that use the most memory, in
        /// one list without repeats and in no order.
        async fn top_programs(TopProgramsRequest) -> Vec<ProgramUse>;
        /// The disk the system is on.
        async fn disk(()) -> Option<DiskInfo>;
        /// The battery; none when the computer has none.
        async fn battery(()) -> Option<BatteryInfo>;
        /// Sent again when the screens are switched off to save power, and when they are back.
        state displays_awake -> DisplaysAwake;
    }
}

/// A computer for plugin tests: it answers what the test put in.
#[derive(Default)]
pub struct FakeSysinfo {
    state: Mutex<FakeState>,
}

#[derive(Default)]
struct FakeState {
    base: BaseReading,
    gpu: GpuSource,
    programs: Vec<ProgramUse>,
    disk: Option<DiskInfo>,
    battery: Option<BatteryInfo>,
    asked: usize,
}

impl FakeSysinfo {
    /// What [`Sysinfo::base`] answers from here on.
    pub fn set_base(&self, base: BaseReading) {
        self.lock().base = base;
    }

    /// What [`Sysinfo::gpu`] answers from here on.
    pub fn set_gpu(&self, gpu: GpuSource) {
        self.lock().gpu = gpu;
    }

    /// What [`Sysinfo::top_programs`] answers from here on.
    pub fn set_programs(&self, programs: Vec<ProgramUse>) {
        self.lock().programs = programs;
    }

    /// What [`Sysinfo::disk`] answers from here on.
    pub fn set_disk(&self, disk: Option<DiskInfo>) {
        self.lock().disk = disk;
    }

    /// What [`Sysinfo::battery`] answers from here on.
    pub fn set_battery(&self, battery: Option<BatteryInfo>) {
        self.lock().battery = battery;
    }

    /// How many readings were asked for so far.
    pub fn asked(&self) -> usize {
        self.lock().asked
    }

    fn answer<T: Send + 'static>(
        &self,
        read: impl FnOnce(&FakeState) -> T,
    ) -> BoxFuture<'_, Result<T, Failure>> {
        let mut state = self.lock();
        state.asked += 1;
        let answer = read(&state);
        Box::pin(async move { Ok(answer) })
    }

    fn lock(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Sysinfo for FakeSysinfo {
    fn base(&self, _: Caller, _: BaseRequest) -> BoxFuture<'_, Result<BaseReading, Failure>> {
        self.answer(|state| state.base.clone())
    }

    fn gpu(&self, _: Caller, _: GpuRequest) -> BoxFuture<'_, Result<GpuSource, Failure>> {
        self.answer(|state| state.gpu.clone())
    }

    fn top_programs(
        &self,
        _: Caller,
        _: TopProgramsRequest,
    ) -> BoxFuture<'_, Result<Vec<ProgramUse>, Failure>> {
        self.answer(|state| state.programs.clone())
    }

    fn disk(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Option<DiskInfo>, Failure>> {
        self.answer(|state| state.disk.clone())
    }

    fn battery(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Option<BatteryInfo>, Failure>> {
        self.answer(|state| state.battery)
    }
}
