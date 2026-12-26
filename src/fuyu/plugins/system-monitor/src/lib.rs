pub mod bar;
pub mod format;
pub mod history;
pub mod icons;
pub mod model;
pub mod monitor;
pub mod old;
pub mod page;
pub mod sampler;
pub mod services;
pub mod widgets;

use std::collections::BTreeSet;
use std::sync::Arc;

use fuyu_contracts_island as island;
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts};
use fuyu_system_base::blob;
use fuyu_system_base::timer::{Cancel, Due};
use fuyu_system_desktop::apps::Launch;
use fuyu_system_image::image::{IconOf, Output};
use fuyu_system_machine::power;
use serde::{Deserialize, Serialize};

use crate::history::{History, NetworkTracker, ThermalZoneGuard};
use crate::icons::{Icons, SIDE};
use fuyu_system_machine::sysinfo::{BaseReading, BaseRequest, DisplaysAwake, SysinfoV1};
use crate::monitor::{MonitorService, SharedMonitor, SystemMonitorV1};
use crate::model::{MonitorConfig, MonitorSample, Reading, Readings, SortBy, bar_has_network};
use crate::old::{OldOutcome, import_old};
pub use crate::sampler::SamplePayload;
use crate::services::{AppsV1, FsV1, HeldV1, IslandV1, LegacyV1, PicturesV1, PowerV1, TimerV1};

pub const PAGE_ID: &str = "main";
pub const BAR_ID: &str = "bar";
pub const STATUS_WIDGET_ID: &str = "system-status";
pub const NETWORK_WIDGET_ID: &str = "network";
pub const PROGRAMS_LIST_ID: &str = "programs";
pub const WIDGET_APPS_LIST_ID: &str = "widget-memory-apps";
pub const SAMPLE_TIMER: &str = "sample";
pub const SETTLE_TIMER: &str = "network-settle";

const WINDOWS_TASK_MANAGER: &str = "C:/Windows/System32/Taskmgr.exe";
const MAC_ACTIVITY_MONITOR: &str = "/System/Applications/Utilities/Activity Monitor.app";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageNotice {
    OpenFailed { macos: bool, why: String },
    OldTooLarge,
    OldDamaged,
}

#[derive(Debug, Default)]
pub struct ScreenState {
    pub unavailable: bool,
    pub error: Option<String>,
    pub notice: Option<PageNotice>,
    pub widget_memory_top: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SystemMonitor {
    pub imported: bool,
    pub remembered_zone_c: Option<f64>,
    pub sort_by: SortBy,

    #[serde(skip)]
    pub sample: Option<MonitorSample>,
    #[serde(skip)]
    pub readings: Readings,
    #[serde(skip)]
    pub history: History,
    #[serde(skip)]
    pub widget_downs: Vec<u64>,
    #[serde(skip)]
    pub thermal_guard: ThermalZoneGuard,
    #[serde(skip)]
    pub network_tracker: NetworkTracker,
    #[serde(skip)]
    pub icons: Icons,
    #[serde(skip)]
    pub screen: ScreenState,
    #[serde(skip)]
    pub(crate) shared: SharedMonitor,
    #[serde(skip)]
    pub(crate) page_open: bool,
    #[serde(skip)]
    pub(crate) bar_open: bool,
    #[serde(skip)]
    pub(crate) status_widget_open: bool,
    #[serde(skip)]
    pub(crate) network_widget_open: bool,
    #[serde(skip)]
    pub(crate) asleep: bool,
    #[serde(skip)]
    pub(crate) displays_awake: bool,
    #[serde(skip)]
    pub(crate) readings_ready: bool,
    #[serde(skip)]
    pub(crate) timer_period: u64,
    #[serde(skip)]
    pub(crate) settle_armed: bool,
    #[serde(skip)]
    pub(crate) sampling: bool,
    #[serde(skip)]
    pub(crate) importing: bool,
    #[serde(skip)]
    pub(crate) asked_afresh: bool,
    #[serde(skip)]
    pub(crate) memory_used_cache: Option<u64>,
    #[serde(skip)]
    pub(crate) last_gpu_at: Option<u64>,
    #[serde(skip)]
    pub(crate) last_programs_at: Option<u64>,
    #[serde(skip)]
    pub(crate) last_battery_at: Option<u64>,
    #[serde(skip)]
    pub(crate) last_disk_at: Option<u64>,
    #[serde(skip)]
    pub(crate) last_bar_at: Option<u64>,
    #[serde(skip)]
    pub(crate) last_background_at: Option<u64>,
}

impl Default for SystemMonitor {
    fn default() -> Self {
        Self {
            imported: false,
            remembered_zone_c: None,
            sort_by: SortBy::Cpu,
            sample: None,
            readings: Readings::default(),
            history: History::default(),
            widget_downs: Vec::new(),
            thermal_guard: ThermalZoneGuard::default(),
            network_tracker: NetworkTracker::default(),
            icons: Icons::default(),
            screen: ScreenState::default(),
            shared: SharedMonitor::default(),
            page_open: false,
            bar_open: false,
            status_widget_open: false,
            network_widget_open: false,
            asleep: false,
            displays_awake: true,
            readings_ready: false,
            timer_period: 0,
            settle_armed: false,
            sampling: false,
            importing: false,
            asked_afresh: false,
            memory_used_cache: None,
            last_gpu_at: None,
            last_programs_at: None,
            last_battery_at: None,
            last_disk_at: None,
            last_bar_at: None,
            last_background_at: None,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Refresh,
    SetSort,
    OpenTaskManager,
    OpenSettings,
    DismissNotice,
    ShowWidgetMemoryTop(bool),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Sampled(Box<SamplePayload>),
    #[serde(skip)]
    NetworkSettled(u64, Box<Result<BaseReading, Failure>>),
    #[serde(skip)]
    PowerSleep,
    #[serde(skip)]
    PowerWake,
    #[serde(skip)]
    PowerSource(power::Source),
    #[serde(skip)]
    DisplaysChanged(DisplaysAwake),
    #[serde(skip)]
    IconLoaded(u64, String, Option<u64>),
    #[serde(skip)]
    TaskManagerLaunched(bool, Result<(), Failure>),
    #[serde(skip)]
    Imported(Result<OldOutcome, Failure>),
}

impl SystemMonitor {
    pub(crate) fn seen_program_paths(&self) -> Vec<String> {
        let Some(programs) = self.sample.as_ref().and_then(|s| s.programs.value()) else {
            return Vec::new();
        };
        let mut unique = BTreeSet::new();
        let mut out = Vec::new();
        for item in programs.by_cpu.iter().chain(&programs.by_memory) {
            if let Some(path) = item.path.as_ref().filter(|p| !p.trim().is_empty())
                && unique.insert(path.clone())
            {
                out.push(path.clone());
            }
        }
        out
    }

    pub(crate) fn fetch_icons(&mut self, cx: &mut Cx<Act>) {
        if !self.page_open || !self.features(cx).program_icons {
            return;
        }
        let seen = self.seen_program_paths();
        let turn = self.icons.turn();
        for path in self.icons.next(&seen) {
            let pictures = cx.service::<PicturesV1>();
            cx.run(
                async move {
                    let req = IconOf {
                        path: path.clone(),
                        side: SIDE,
                        output: Output::Blob,
                    };
                    let blob = pictures.icon_of(Caller::default(), req).await.ok().and_then(|m| m.blob);
                    (turn, path, blob)
                },
                |(t, p, b)| Act::IconLoaded(t, p, b),
            );
        }
    }

    fn release_blobs(ids: Vec<u64>, cx: &mut Cx<Act>) {
        for id in ids {
            let held = cx.service::<HeldV1>();
            cx.send(async move {
                let _ = held.release(Caller::default(), blob::Id { id }).await;
                Ok(())
            });
        }
    }

    fn start_import(&mut self, cx: &mut Cx<Act>) {
        if self.imported || self.importing {
            return;
        }
        self.importing = true;
        let legacy = cx.service::<LegacyV1>();
        let fs = cx.service::<FsV1>();
        let timer = cx.service::<TimerV1>();
        cx.run(import_old(legacy, fs, timer), Act::Imported);
    }

    fn handle_imported(&mut self, result: Result<OldOutcome, Failure>, cx: &mut Cx<Act>) {
        self.importing = false;
        match result {
            Ok(OldOutcome::Done(imported)) => {
                self.imported = true;
                if let Some(zone) = imported.fixed_zone_c
                    && self.remembered_zone_c.is_none()
                {
                    self.remembered_zone_c = Some(zone);
                    self.thermal_guard.set_remembered(Some(zone));
                }
                if matches!(self.screen.notice, Some(PageNotice::OldDamaged)) {
                    self.screen.notice = None;
                }
                if imported.big && !self.asked_afresh {
                    self.asked_afresh = true;
                    cx.start_afresh(true);
                }
            }
            Ok(OldOutcome::TooLarge) => {
                self.imported = true;
                self.screen.notice = Some(PageNotice::OldTooLarge);
            }
            Ok(OldOutcome::Damaged) => {
                self.screen.notice = Some(PageNotice::OldDamaged);
            }
            Ok(OldOutcome::NotReady) => {}
            Err(failure) => {
                eprintln!("system-monitor legacy import failed: {}", failure.code);
            }
        }
    }
}

impl Plugin for SystemMonitor {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.ensure_readings(cx);
        self.thermal_guard.set_remembered(self.remembered_zone_c);

        cx.provide::<SystemMonitorV1>(Arc::new(MonitorService {
            shared: self.shared.clone(),
        }));

        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(PowerV1::sleep(), (), |()| Act::PowerSleep);
        cx.watch(PowerV1::wake(), (), |()| Act::PowerWake);
        cx.watch(PowerV1::source(), (), Act::PowerSource);
        cx.watch(SysinfoV1::displays_awake(), (), Act::DisplaysChanged);

        self.start_import(cx);
        self.sync_timers(cx);
        if self.wanted_period(cx) > 0 {
            self.request_sample(false, cx);
        }
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        page::view(self, surface, env)
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        self.ensure_readings(cx);
        let config = MonitorConfig::read(cx);
        let features = self.features(cx);
        let kept_net_before = self.keeps_network(&config, &features, cx);

        match (surface.point, surface.id.as_str()) {
            (Point::IslandPage, PAGE_ID) => {
                let was_open = self.page_open;
                self.page_open = visible;
                if !was_open && visible {
                    self.last_gpu_at = None;
                    self.last_programs_at = None;
                    self.last_battery_at = None;
                    if self.network_tracker.is_holding() {
                        self.forget_network(None, cx);
                    }
                    self.sync_timers(cx);
                    self.request_sample(false, cx);
                    self.fetch_icons(cx);
                    return;
                }
                if was_open && !visible {
                    self.sync_timers(cx);
                    self.on_page_closed(cx);
                    return;
                }
            }
            (Point::Collapsed, BAR_ID) => {
                let was_open = self.bar_open;
                self.bar_open = visible;
                if was_open && !visible && kept_net_before && !self.keeps_network(&config, &features, cx) {
                    let hold = self.sample.as_ref().and_then(|s| s.network.value().copied());
                    self.forget_network(hold, cx);
                }
                self.sync_timers(cx);
                if !was_open && visible {
                    if self.bar_displayed(&config, &features) {
                        self.last_bar_at = None;
                        self.request_sample(false, cx);
                    } else {
                        self.sync_trail(cx);
                    }
                }
                return;
            }
            (Point::Widget, STATUS_WIDGET_ID) => {
                let was_open = self.status_widget_open;
                self.status_widget_open = visible;
                if !visible {
                    self.screen.widget_memory_top = false;
                }
                self.sync_timers(cx);
                if !was_open && visible {
                    self.last_programs_at = None;
                    self.request_sample(false, cx);
                }
                return;
            }
            (Point::Widget, NETWORK_WIDGET_ID) => {
                let was_open = self.network_widget_open;
                self.network_widget_open = visible;
                if was_open && !visible && kept_net_before && !self.keeps_network(&config, &features, cx) {
                    self.forget_network(None, cx);
                }
                self.sync_timers(cx);
                if !was_open && visible {
                    self.request_sample(false, cx);
                }
                return;
            }
            _ => {}
        }
        self.sync_timers(cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.ensure_readings(cx);
        let config = MonitorConfig::read(cx);
        let features = self.features(cx);
        if config.bar_disk && matches!(self.readings.disk, Reading::Pending) {
            self.last_disk_at = None;
        }
        if config.bar_battery && matches!(self.readings.battery, Reading::Pending) {
            self.last_battery_at = None;
        }
        if !self.keeps_network(&config, &features, cx) && !self.page_open {
            self.forget_network(None, cx);
        }
        self.sync_timers(cx);
        self.sync_trail(cx);
        if self.wanted_period(cx) > 0 {
            self.last_bar_at = None;
            self.request_sample(false, cx);
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        match command {
            "open" => {
                let island = cx.service::<IslandV1>();
                cx.send(async move {
                    island
                        .open(
                            Caller::default(),
                            island::Open {
                                page: PAGE_ID.to_owned(),
                            },
                        )
                        .await
                });
                self.request_sample(true, cx);
            }
            "refresh" => {
                self.request_sample(true, cx);
            }
            _ => {}
        }
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        self.timer_period = 0;
        self.cancel_settle(cx);
        let timer = cx.service::<TimerV1>();
        cx.send(async move {
            let _ = timer.cancel(Caller::default(), Cancel { id: SAMPLE_TIMER.to_owned() }).await;
            Ok(())
        });
        let gone = self.icons.clear();
        Self::release_blobs(gone, cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Refresh => {
                self.request_sample(true, cx);
            }
            Act::SetSort => {
                let picked: Vec<String> = cx.value().unwrap_or_default();
                if let Some(first) = picked.first() {
                    self.sort_by = match first.as_str() {
                        "memory" => SortBy::Memory,
                        _ => SortBy::Cpu,
                    };
                }
            }
            Act::OpenTaskManager => {
                let macos = cx.system() == "macos";
                let path = if macos {
                    MAC_ACTIVITY_MONITOR.to_owned()
                } else {
                    WINDOWS_TASK_MANAGER.to_owned()
                };
                let apps = cx.service::<AppsV1>();
                cx.run(
                    async move { apps.launch(Caller::default(), Launch { path }).await },
                    move |res| Act::TaskManagerLaunched(macos, res),
                );
            }
            Act::TaskManagerLaunched(macos, result) => match result {
                Ok(()) => {
                    if matches!(self.screen.notice, Some(PageNotice::OpenFailed { .. })) {
                        self.screen.notice = None;
                    }
                }
                Err(failure) => {
                    self.screen.notice = Some(PageNotice::OpenFailed {
                        macos,
                        why: failure.message,
                    });
                }
            },
            Act::OpenSettings => {
                let island = cx.service::<IslandV1>();
                cx.send(async move { island.settings(Caller::default(), island::Settings::default()).await });
            }
            Act::DismissNotice => {
                self.screen.notice = None;
            }
            Act::ShowWidgetMemoryTop(open) => {
                self.screen.widget_memory_top = open;
                if open {
                    self.last_programs_at = None;
                    self.request_sample(true, cx);
                }
            }
            Act::Due(due) => match due.id.as_str() {
                SAMPLE_TIMER => self.request_sample(false, cx),
                SETTLE_TIMER => {
                    self.cancel_settle(cx);
                    let config = MonitorConfig::read(cx);
                    let features = self.features(cx);
                    if self.network_tracker.is_holding() && self.keeps_network(&config, &features, cx) {
                        let now = cx.now_ms();
                        let sysinfo = cx.service::<SysinfoV1>();
                        let req = BaseRequest {
                            memory: false,
                            network: true,
                            cpu_temperature: false,
                        };
                        cx.run(
                            async move { (now, Box::new(sysinfo.base(Caller::default(), req).await)) },
                            |(at, res)| Act::NetworkSettled(at, res),
                        );
                    }
                }
                _ => {}
            },
            Act::Sampled(payload) => self.handle_sampled(*payload, cx),
            Act::NetworkSettled(at, result) => self.handle_network_settled(at, *result, cx),
            Act::PowerSleep => {
                if !self.asleep {
                    let config = MonitorConfig::read(cx);
                    let features = self.features(cx);
                    let hold = bar_has_network(&config, &features)
                        .then(|| self.sample.as_ref().and_then(|s| s.network.value().copied()))
                        .flatten();
                    self.asleep = true;
                    self.forget_network(hold, cx);
                    self.sync_timers(cx);
                }
            }
            Act::PowerWake => {
                if self.asleep {
                    self.asleep = false;
                    self.last_bar_at = None;
                    self.last_background_at = None;
                    self.last_battery_at = None;
                    self.sync_timers(cx);
                    if self.wanted_period(cx) > 0 {
                        self.request_sample(false, cx);
                    }
                }
            }
            Act::PowerSource(_) => {
                let config = MonitorConfig::read(cx);
                let features = self.features(cx);
                if features.battery
                    && (self.page_open || (self.bar_displayed(&config, &features) && config.bar_battery))
                {
                    self.last_battery_at = None;
                    self.last_bar_at = None;
                    self.request_sample(false, cx);
                }
            }
            Act::DisplaysChanged(state) => {
                if self.displays_awake != state.awake {
                    let config = MonitorConfig::read(cx);
                    let features = self.features(cx);
                    if !state.awake {
                        let hold = (!config.background_history && bar_has_network(&config, &features))
                            .then(|| self.sample.as_ref().and_then(|s| s.network.value().copied()))
                            .flatten();
                        self.displays_awake = false;
                        if !config.background_history {
                            self.forget_network(hold, cx);
                        }
                        self.sync_timers(cx);
                    } else {
                        self.displays_awake = true;
                        self.last_bar_at = None;
                        self.sync_timers(cx);
                        if self.wanted_period(cx) > 0 {
                            self.request_sample(false, cx);
                        }
                    }
                }
            }
            Act::IconLoaded(turn, path, blob) => {
                let seen = self.seen_program_paths();
                let gone = self.icons.keep(turn, path, blob, &seen);
                Self::release_blobs(gone, cx);
                self.fetch_icons(cx);
            }
            Act::Imported(result) => self.handle_imported(result, cx),
        }
    }
}

fuyu_plugin::export!(SystemMonitor);
