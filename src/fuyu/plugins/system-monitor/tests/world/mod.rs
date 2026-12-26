#![allow(dead_code)]

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::api::{
    BoxFuture, Caller, Frame, Inbound, Outbound, Start, Surface, UserAct, raw,
};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Node, check};
use fuyu_plugin::{Failure, Point, Runtime};
use fuyu_system_base::blob;
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_desktop::apps::Launch;
use fuyu_system_image::image::{Format, IconOf, Made};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::power::{FakePower, PowerV1};
use serde_json::{Value, json};
use fuyu_system_machine::sysinfo::{BaseReading, BaseRequest, BatteryInfo, CpuTemperature, DedicatedGpu, DiskInfo, GpuAdapter, GpuEngine as RawEngine, GpuRequest, GpuSource, NetworkRate, ProgramUse, SharedGpu, Sysinfo, SysinfoV1, TopProgramsRequest};
use system_monitor::services::{Apps, AppsV1, Held, HeldV1, Pictures, PicturesV1};
use system_monitor::{
    BAR_ID, NETWORK_WIDGET_ID, PAGE_ID, SAMPLE_TIMER, SETTLE_TIMER, STATUS_WIDGET_ID, SystemMonitor,
};

pub const MANIFEST: &str = include_str!("../../Cargo.toml");
pub const FIXED_NOW_MS: u64 = 1_800_000_000_000;

#[derive(Default)]
struct SysinfoState {
    fail_code: Option<(String, String)>,
    base: BaseReading,
    gpu: GpuSource,
    programs: Vec<ProgramUse>,
    disk: Option<DiskInfo>,
    battery: Option<BatteryInfo>,
    base_calls: Vec<BaseRequest>,
    gpu_calls: Vec<GpuRequest>,
    program_calls: Vec<TopProgramsRequest>,
    disk_calls: usize,
    battery_calls: usize,
}

pub struct FakeSysinfo {
    state: Mutex<SysinfoState>,
}

impl Default for FakeSysinfo {
    fn default() -> Self {
        Self::windows()
    }
}

impl FakeSysinfo {
    pub fn windows() -> Self {
        let state = SysinfoState {
            fail_code: None,
            base: BaseReading::new()
                .with_cpu_percent(34.6)
                .with_cores(vec![42.0, 28.0, 35.0, 33.0])
                .with_cpu_model("Ryzen 7 7840HS".to_owned())
                .with_memory_used_bytes(Some(12 * 1024 * 1024 * 1024))
                .with_memory_total_bytes(32 * 1024 * 1024 * 1024)
                .with_uptime_sec(93_780)
                .with_hostname("workstation".to_owned())
                .with_arch("x86_64".to_owned())
                .with_network(Some(NetworkRate::new().with_down_bytes_per_sec(2_400_000).with_up_bytes_per_sec(320_000)))
                .with_cpu_temperature(Some(CpuTemperature::new().with_sensor_c(Some(61.4)).with_zone_c(Some(27.8)))),
            gpu: GpuSource::new()
                .with_nvidia(Some(DedicatedGpu::new()
                    .with_name(Some("NVIDIA GeForce RTX 4070".to_owned()))
                    .with_percent(Some(48.0))
                    .with_temperature_c(Some(64.0))
                    .with_memory_used_bytes(Some(4 * 1024 * 1024 * 1024))
                    .with_memory_total_bytes(Some(12 * 1024 * 1024 * 1024))
                    .with_power_w(Some(115.0))))
                .with_adapters(vec![GpuAdapter::new()
                    .with_id("luid-0".to_owned())
                    .with_name(Some("NVIDIA GeForce RTX 4070".to_owned()))
                    .with_memory_used_bytes(Some(4 * 1024 * 1024 * 1024))
                    .with_engines(vec![
                        RawEngine::new().with_kind("3D".to_owned()).with_percent(52.0),
                        RawEngine::new().with_kind("Copy".to_owned()).with_percent(8.0),
                        RawEngine::new().with_kind("VideoDecode".to_owned()).with_percent(14.0),
                        RawEngine::new().with_kind("VideoEncode".to_owned()).with_percent(3.0),
                    ])])
                .with_shared(None)
                .with_pending(false),
            programs: vec![
                ProgramUse::new()
                    .with_name("C:/Program Files/Code/Code.exe".to_owned())
                    .with_count(3)
                    .with_cpu_percent(18.4)
                    .with_memory_bytes(1_500 * 1024 * 1024)
                    .with_path(Some("C:/Program Files/Code/Code.exe".to_owned()))
                    .with_is_self(false),
                ProgramUse::new()
                    .with_name("C:/Apps/Fuyu/fuyu.exe".to_owned())
                    .with_count(2)
                    .with_cpu_percent(2.1)
                    .with_memory_bytes(140 * 1024 * 1024)
                    .with_path(Some("C:/Apps/Fuyu/fuyu.exe".to_owned()))
                    .with_is_self(true),
                ProgramUse::new()
                    .with_name("Browser.exe".to_owned())
                    .with_count(5)
                    .with_cpu_percent(9.5)
                    .with_memory_bytes(2_400 * 1024 * 1024)
                    .with_path(Some("C:/Program Files/Browser/Browser.exe".to_owned()))
                    .with_is_self(false),
            ],
            disk: Some(DiskInfo::new()
                .with_mount("C:".to_owned())
                .with_free_bytes(180 * 1024 * 1024 * 1024)
                .with_total_bytes(512 * 1024 * 1024 * 1024)),
            battery: Some(BatteryInfo::new().with_percent(78.0).with_charging(true).with_plugged_in(true)),
            base_calls: Vec::new(),
            gpu_calls: Vec::new(),
            program_calls: Vec::new(),
            disk_calls: 0,
            battery_calls: 0,
        };
        Self { state: Mutex::new(state) }
    }

    pub fn macos() -> Self {
        let sys = Self::windows();
        {
            let mut s = sys.lock();
            s.base.cpu_model = "Apple M3 Pro".to_owned();
            s.base.arch = "aarch64".to_owned();
            s.base.cpu_temperature = None;
            s.gpu = GpuSource::new()
                .with_nvidia(None)
                .with_adapters(Vec::new())
                .with_shared(Some(SharedGpu::new()
                    .with_name(Some("Apple M3 Pro".to_owned()))
                    .with_percent(29.0)
                    .with_memory_used_bytes(Some(3 * 1024 * 1024 * 1024))))
                .with_pending(false);
            s.programs = vec![
                ProgramUse::new()
                    .with_name("/Applications/Code.app/Contents/MacOS/Electron".to_owned())
                    .with_count(2)
                    .with_cpu_percent(14.2)
                    .with_memory_bytes(1_200 * 1024 * 1024)
                    .with_path(Some("/Applications/Code.app".to_owned()))
                    .with_is_self(false),
                ProgramUse::new()
                    .with_name("/Applications/Fuyu.app/Contents/MacOS/Fuyu".to_owned())
                    .with_count(1)
                    .with_cpu_percent(1.5)
                    .with_memory_bytes(96 * 1024 * 1024)
                    .with_path(Some("/Applications/Fuyu.app".to_owned()))
                    .with_is_self(true),
            ];
            s.disk = Some(DiskInfo::new()
                .with_mount("/".to_owned())
                .with_free_bytes(220_000_000_000)
                .with_total_bytes(500_000_000_000));
            s.battery = Some(BatteryInfo::new().with_percent(84.0).with_charging(false).with_plugged_in(true));
        }
        sys
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, SysinfoState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn fail_with(&self, code: &str, message: &str) {
        self.lock().fail_code = Some((code.to_owned(), message.to_owned()));
    }

    pub fn clear_failure(&self) {
        self.lock().fail_code = None;
    }

    pub fn set_cpu(&self, percent: f64) {
        self.lock().base.cpu_percent = percent;
    }

    pub fn set_memory(&self, used_bytes: u64, total_bytes: u64) {
        let mut s = self.lock();
        s.base.memory_used_bytes = Some(used_bytes);
        s.base.memory_total_bytes = total_bytes;
    }

    pub fn set_cpu_temp(&self, temp: Option<CpuTemperature>) {
        self.lock().base.cpu_temperature = temp;
    }

    pub fn set_network(&self, down_bytes_per_sec: u64, up_bytes_per_sec: u64) {
        self.lock().base.network = Some(NetworkRate::new().with_down_bytes_per_sec(down_bytes_per_sec).with_up_bytes_per_sec(up_bytes_per_sec));
    }

    pub fn set_gpu(&self, gpu: GpuSource) {
        self.lock().gpu = gpu;
    }

    pub fn set_programs(&self, programs: Vec<ProgramUse>) {
        self.lock().programs = programs;
    }

    pub fn set_disk(&self, disk: Option<DiskInfo>) {
        self.lock().disk = disk;
    }

    pub fn set_battery(&self, battery: Option<BatteryInfo>) {
        self.lock().battery = battery;
    }

    pub fn base_calls(&self) -> Vec<BaseRequest> {
        self.lock().base_calls.clone()
    }

    pub fn gpu_calls(&self) -> Vec<GpuRequest> {
        self.lock().gpu_calls.clone()
    }

    pub fn program_calls(&self) -> usize {
        self.lock().program_calls.len()
    }

    pub fn disk_calls(&self) -> usize {
        self.lock().disk_calls
    }

    pub fn battery_calls(&self) -> usize {
        self.lock().battery_calls
    }
}

impl Sysinfo for FakeSysinfo {
    fn base(&self, _: Caller, req: BaseRequest) -> BoxFuture<'_, Result<BaseReading, Failure>> {
        let mut s = self.lock();
        s.base_calls.push(req);
        if let Some((code, msg)) = s.fail_code.clone() {
            return Box::pin(std::future::ready(Err(Failure::new(&code, msg))));
        }
        let mut out = s.base.clone();
        if !req.memory {
            out.memory_used_bytes = None;
        }
        if !req.network {
            out.network = None;
        }
        if !req.cpu_temperature {
            out.cpu_temperature = None;
        }
        Box::pin(std::future::ready(Ok(out)))
    }

    fn gpu(&self, _: Caller, req: GpuRequest) -> BoxFuture<'_, Result<GpuSource, Failure>> {
        let mut s = self.lock();
        s.gpu_calls.push(req);
        if let Some((code, msg)) = s.fail_code.clone() {
            return Box::pin(std::future::ready(Err(Failure::new(&code, msg))));
        }
        let out = s.gpu.clone();
        Box::pin(std::future::ready(Ok(out)))
    }

    fn top_programs(&self, _: Caller, req: TopProgramsRequest) -> BoxFuture<'_, Result<Vec<ProgramUse>, Failure>> {
        let mut s = self.lock();
        s.program_calls.push(req);
        if let Some((code, msg)) = s.fail_code.clone() {
            return Box::pin(std::future::ready(Err(Failure::new(&code, msg))));
        }
        let out = s.programs.clone();
        Box::pin(std::future::ready(Ok(out)))
    }

    fn disk(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Option<DiskInfo>, Failure>> {
        let mut s = self.lock();
        s.disk_calls += 1;
        if let Some((code, msg)) = s.fail_code.clone() {
            return Box::pin(std::future::ready(Err(Failure::new(&code, msg))));
        }
        let out = s.disk.clone();
        Box::pin(std::future::ready(Ok(out)))
    }

    fn battery(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Option<BatteryInfo>, Failure>> {
        let mut s = self.lock();
        s.battery_calls += 1;
        if let Some((code, msg)) = s.fail_code.clone() {
            return Box::pin(std::future::ready(Err(Failure::new(&code, msg))));
        }
        let out = s.battery;
        Box::pin(std::future::ready(Ok(out)))
    }
}

#[derive(Default)]
pub struct FakeDesk {
    launched: Mutex<Vec<String>>,
    refuse: Mutex<Option<String>>,
}

impl FakeDesk {
    pub fn launched(&self) -> Vec<String> {
        self.launched.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn refuse_with(&self, why: &str) {
        *self.refuse.lock().unwrap_or_else(PoisonError::into_inner) = Some(why.to_owned());
    }

    pub fn allow_all(&self) {
        *self.refuse.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl Apps for FakeDesk {
    fn launch(&self, _: Caller, req: Launch) -> BoxFuture<'_, Result<(), Failure>> {
        if let Some(why) = self.refuse.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            return Box::pin(std::future::ready(Err(Failure::new("failed", why))));
        }
        self.launched.lock().unwrap_or_else(PoisonError::into_inner).push(req.path);
        Box::pin(std::future::ready(Ok(())))
    }
}

#[derive(Default)]
struct PainterState {
    next_blob: u64,
    asked: Vec<(String, u32)>,
    released: Vec<u64>,
    missing: BTreeSet<String>,
}

#[derive(Default)]
pub struct FakePainter {
    state: Mutex<PainterState>,
}

impl FakePainter {
    fn lock(&self) -> std::sync::MutexGuard<'_, PainterState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn asked_paths(&self) -> Vec<String> {
        self.lock().asked.iter().map(|(p, _)| p.clone()).collect()
    }

    pub fn released(&self) -> Vec<u64> {
        self.lock().released.clone()
    }

    pub fn mark_missing(&self, path: &str) {
        self.lock().missing.insert(path.to_owned());
    }
}

impl Pictures for FakePainter {
    fn icon_of(&self, _: Caller, req: IconOf) -> BoxFuture<'_, Result<Made, Failure>> {
        let mut s = self.lock();
        s.asked.push((req.path.clone(), req.side));
        if s.missing.contains(&req.path) {
            return Box::pin(std::future::ready(Err(Failure::new(Failure::NOT_FOUND, "no icon"))));
        }
        s.next_blob += 1;
        let id = s.next_blob;
        let made = Made::new(req.side, req.side, Format::Png, 256).with_blob(Some(id)).with_path(None).with_bytes(None);
        Box::pin(std::future::ready(Ok(made)))
    }
}

impl Held for FakePainter {
    fn release(&self, _: Caller, req: blob::Id) -> BoxFuture<'_, Result<bool, Failure>> {
        self.lock().released.push(req.id);
        Box::pin(std::future::ready(Ok(true)))
    }
}

pub struct World {
    pub default_system: &'static str,
    pub timer: Arc<FakeTimer>,
    pub fs: Arc<FakeFs>,
    pub legacy: Arc<FakeLegacy>,
    pub island: Arc<FakeIsland>,
    pub power: Arc<FakePower>,
    pub sysinfo: Arc<FakeSysinfo>,
    pub desk: Arc<FakeDesk>,
    pub painter: Arc<FakePainter>,
}

impl Default for World {
    fn default() -> Self {
        Self::windows()
    }
}

impl World {
    pub fn windows() -> Self {
        Self {
            default_system: "windows",
            timer: Arc::new(FakeTimer::default()),
            fs: Arc::new(FakeFs::default()),
            legacy: Arc::new(FakeLegacy::default()),
            island: Arc::new(FakeIsland::default()),
            power: Arc::new(FakePower::default()),
            sysinfo: Arc::new(FakeSysinfo::windows()),
            desk: Arc::new(FakeDesk::default()),
            painter: Arc::new(FakePainter::default()),
        }
    }

    pub fn macos() -> Self {
        Self {
            default_system: "macos",
            sysinfo: Arc::new(FakeSysinfo::macos()),
            ..Self::windows()
        }
    }

    pub fn fake_without_sysinfo(&self) -> Fake<SystemMonitor> {
        Fake::new()
            .manifest(MANIFEST)
            .system(self.default_system)
            .at(FIXED_NOW_MS)
            .utc_offset(480)
            .serve::<TimerV1>(self.timer.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<PowerV1>(self.power.clone())
            .serve::<AppsV1>(self.desk.clone())
            .serve::<PicturesV1>(self.painter.clone())
            .serve::<HeldV1>(self.painter.clone())
    }

    pub fn fake(&self) -> Fake<SystemMonitor> {
        self.fake_without_sysinfo().serve::<SysinfoV1>(self.sysinfo.clone())
    }
}

pub fn page() -> Surface {
    Surface::page(PAGE_ID)
}

pub fn bar() -> Surface {
    Surface::new(Point::Collapsed, BAR_ID)
}

pub fn status_widget() -> Surface {
    Surface::new(Point::Widget, STATUS_WIDGET_ID)
}

pub fn network_widget() -> Surface {
    Surface::new(Point::Widget, NETWORK_WIDGET_ID)
}

pub fn tick(fake: &mut Fake<SystemMonitor>, ms: u64) {
    fake.pass(ms);
    let now = fake.now() as i64;
    let due = Due::new(SAMPLE_TIMER.to_owned(), 1, now, now).with_missed(false);
    fake.emit(TimerV1::due(), &due);
}

pub fn fire_settle(fake: &mut Fake<SystemMonitor>, ms: u64) {
    fake.pass(ms);
    let now = fake.now() as i64;
    let due = Due::new(SETTLE_TIMER.to_owned(), 1, now, now).with_missed(false);
    fake.emit(TimerV1::due(), &due);
}

pub fn shows(fake: &mut Fake<SystemMonitor>, surface: &Surface, words: &str) -> bool {
    serde_json::to_string(&fake.render(surface))
        .expect("tree json")
        .contains(words)
}

fn find_choice_action(node: &Node, name: &str) -> Option<fuyu_plugin::view::Action> {
    match node {
        Node::Choice(c) if c.name == name => Some(c.on.clone()),
        Node::Stack(s) => s.children.iter().find_map(|child| find_choice_action(child, name)),
        _ => None,
    }
}

pub fn choose_option(fake: &mut Fake<SystemMonitor>, surface: &Surface, choice_name: &str, option_id: &str) {
    let tree = fake.render(surface);
    let action = find_choice_action(&tree, choice_name)
        .unwrap_or_else(|| panic!("missing choice {choice_name}"));
    fake.act(
        surface,
        UserAct::new(action).with_list(None).with_row(None).with_value(Some(json!([option_id]))),
    );
}

pub fn render_at_frame(
    system: &str,
    locale: &str,
    layout: &str,
    surface: &Surface,
    frame: Frame,
    populate: bool,
) -> Node {
    let mut runtime = Runtime::<SystemMonitor>::default();
    runtime.set_clock(FIXED_NOW_MS);

    let settings = std::collections::BTreeMap::from([
        ("layout".to_owned(), Value::String(layout.to_owned())),
        ("backgroundHistory".to_owned(), Value::Bool(false)),
        ("showOnBar".to_owned(), Value::Bool(true)),
        ("barCpu".to_owned(), Value::Bool(true)),
        ("barMemory".to_owned(), Value::Bool(true)),
        ("barCpuTemperature".to_owned(), Value::Bool(false)),
        ("barGpuTemperature".to_owned(), Value::Bool(false)),
        ("barVram".to_owned(), Value::Bool(false)),
        ("barNetwork".to_owned(), Value::Bool(false)),
        ("barDisk".to_owned(), Value::Bool(false)),
        ("barBattery".to_owned(), Value::Bool(false)),
        ("intervalMs".to_owned(), json!(2000)),
    ]);

    let state = raw(&json!({ "imported": true })).expect("state");
    let out = runtime.turn(vec![Ok(Inbound::Start(Box::new(Start::new(1)
        .with_settings(settings)
        .with_state(Some(state))
        .with_memory(None)
        .with_locale(locale.to_owned())
        .with_utc_offset_min(480)
        .with_data_dir(String::new())
        .with_system(system.to_owned()))))]);
    let _ = out;

    if populate {
        let calls = runtime.turn(vec![Ok(Inbound::Visible {
            surface: surface.clone(),
            visible: true,
        })]);
        let sys = if system == "macos" {
            FakeSysinfo::macos()
        } else {
            FakeSysinfo::windows()
        };
        let mut pending = calls;
        for _ in 0..8 {
            let mut replies = Vec::new();
            for msg in pending {
                if let Outbound::Call { id, service, method, body, .. } = msg {
                    let answer: Option<Value> = match (service.as_str(), method.as_str()) {
                        ("sysinfo/v1", "base") => {
                            let req: BaseRequest = serde_json::from_str(body.get()).expect("base req");
                            let s = sys.lock();
                            let mut reading = s.base.clone();
                            if !req.memory {
                                reading.memory_used_bytes = None;
                            }
                            if !req.network {
                                reading.network = None;
                            }
                            if !req.cpu_temperature {
                                reading.cpu_temperature = None;
                            }
                            Some(serde_json::to_value(reading).expect("base val"))
                        }
                        ("sysinfo/v1", "gpu") => {
                            let s = sys.lock();
                            Some(serde_json::to_value(s.gpu.clone()).expect("gpu val"))
                        }
                        ("sysinfo/v1", "top_programs" | "topPrograms") => {
                            let mut rows = Vec::new();
                            for idx in 0..10 {
                                rows.push(ProgramUse::new()
                                    .with_name(format!("App{idx:02}"))
                                    .with_count(1)
                                    .with_cpu_percent((20 - idx) as f64)
                                    .with_memory_bytes(((10 - idx) as u64) * 128 * 1024 * 1024)
                                    .with_path(None)
                                    .with_is_self(false));
                            }
                            Some(serde_json::to_value(rows).expect("progs val"))
                        }
                        ("sysinfo/v1", "battery") => {
                            let s = sys.lock();
                            Some(serde_json::to_value(s.battery).expect("bat val"))
                        }
                        ("sysinfo/v1", "disk") => {
                            let s = sys.lock();
                            Some(serde_json::to_value(s.disk.clone()).expect("disk val"))
                        }
                        ("timer/v1", _) => Some(Value::Null),
                        _ => None,
                    };
                    if let Some(val) = answer {
                        replies.push(Ok(Inbound::Done {
                            id,
                            body: raw(&val).expect("reply raw"),
                        }));
                    }
                }
            }
            if replies.is_empty() {
                break;
            }
            pending = runtime.turn(replies);
        }
    }

    let rendered = runtime.turn(vec![Ok(Inbound::Render {
        id: 999,
        surface: surface.clone(),
        frame,
    })]);
    let node: Node = rendered
        .into_iter()
        .find_map(|msg| match msg {
            Outbound::Done { id: 999, body } => Some(serde_json::from_str(body.get()).expect("node json")),
            _ => None,
        })
        .expect("render answer");
    check(&node).expect("valid view tree");
    node
}
