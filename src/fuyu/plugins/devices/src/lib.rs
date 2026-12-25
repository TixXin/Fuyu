pub mod model;
pub mod old;
mod services;
pub mod view;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Closed, Cx, Env, Failure, Node, Plugin, Surface, Texts, Watch};
use fuyu_system_base::timer::{After, Cancel, Due, retry_after};
use fuyu_system_machine::power::Source;
use serde::{Deserialize, Serialize};

use crate::model::laptop::{BatteryPoint, BatterySnapshot};
use crate::model::low_battery::DEFAULT_THRESHOLD;
use crate::model::tracker::PowerTracker;
use crate::model::{BatteryCollapsedMode, PeripheralBattery};
use crate::old::OldData;
use crate::services::{LegacyV1, PowerV1, TimerV1};

pub const PAGE: &str = "main";
pub const ALERT_BANNER: &str = "alert";
pub const DEVICE_ALERT_MS: u64 = 3_000;

const LEGACY_RETRY_TIMER: &str = "legacy-retry";

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Devices {
    pub legacy_done: bool,
    pub show_curve: bool,
    pub collapsed_mode: BatteryCollapsedMode,
    pub low_battery_alert: bool,
    pub low_battery_threshold: u8,
    pub battery_history: Vec<BatteryPoint>,
    #[serde(skip)]
    pub on_battery: Option<bool>,
    #[serde(skip)]
    pub power_error: Option<String>,
    #[serde(skip)]
    pub refreshing: bool,
    #[serde(skip)]
    pub legacy_failures: u32,
    #[serde(skip)]
    pub picked_point: Option<usize>,
    #[serde(skip)]
    pub laptop: Option<BatterySnapshot>,
    #[serde(skip)]
    pub peripherals: Vec<PeripheralBattery>,
    #[serde(skip)]
    pub peripherals_loaded: bool,
    #[serde(skip)]
    page_visible: bool,
    #[serde(skip)]
    legacy_in_flight: bool,
    #[serde(skip)]
    power_watch: Option<Watch>,
    #[serde(skip)]
    wake_watch: Option<Watch>,
    #[serde(skip)]
    due_watch: Option<Watch>,
    #[serde(skip)]
    power_tracker: PowerTracker,
}

impl Default for Devices {
    fn default() -> Self {
        Self {
            legacy_done: false,
            show_curve: true,
            collapsed_mode: BatteryCollapsedMode::Percent,
            low_battery_alert: true,
            low_battery_threshold: DEFAULT_THRESHOLD,
            battery_history: Vec::new(),
            on_battery: None,
            power_error: None,
            refreshing: false,
            legacy_failures: 0,
            picked_point: None,
            laptop: None,
            peripherals: Vec::new(),
            peripherals_loaded: false,
            page_visible: false,
            legacy_in_flight: false,
            power_watch: None,
            wake_watch: None,
            due_watch: None,
            power_tracker: PowerTracker::default(),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Refresh,
    PickCurvePoint,
    #[serde(skip)]
    PowerSource(Source),
    #[serde(skip)]
    PowerRead(Result<Source, Failure>),
    #[serde(skip)]
    Woke,
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    LegacyDone(Result<OldData, Failure>),
}

fn follow(slot: &mut Option<Watch>, wanted: bool, cx: &mut Cx<Act>, open: impl FnOnce(&mut Cx<Act>) -> Watch) -> bool {
    match (slot.take(), wanted) {
        (Some(watch), true) => *slot = Some(watch),
        (Some(watch), false) => {
            cx.unwatch(watch);
            return true;
        }
        (None, true) => *slot = Some(open(cx)),
        (None, false) => {}
    }
    false
}

impl Devices {
    fn alerts_enabled(env: &Env) -> bool {
        env.setting("deviceAlerts")
    }

    fn sync_watches(&mut self, cx: &mut Cx<Act>) {
        let alerts = Self::alerts_enabled(cx);
        let want_power = alerts || self.page_visible;
        if follow(&mut self.power_watch, want_power, cx, |cx| cx.watch(PowerV1::source(), (), Act::PowerSource)) {
            self.power_tracker.reset();
        }
        if !alerts {
            cx.hide_banner(ALERT_BANNER);
        }
        follow(&mut self.wake_watch, want_power, cx, |cx| cx.watch(PowerV1::wake(), (), |()| Act::Woke));
        follow(&mut self.due_watch, !self.legacy_done, cx, |cx| cx.watch(TimerV1::due(), (), Act::Due));
    }

    fn apply_power_source(&mut self, source: Source, cx: &mut Cx<Act>) {
        self.on_battery = Some(source.battery);
        self.power_error = None;
        let laptop_level = self.laptop.and_then(|snapshot| snapshot.level);
        if let Some(alert) = self.power_tracker.update(Some(!source.battery), laptop_level)
            && Self::alerts_enabled(cx)
        {
            let banner = view::alert_banner(&alert, cx);
            cx.banner(ALERT_BANNER, &banner);
        }
    }

    fn read_power_now(&mut self, cx: &mut Cx<Act>) {
        if self.refreshing {
            return;
        }
        self.refreshing = true;
        let power = cx.service::<PowerV1>();
        cx.run(async move { power.source(Caller::default(), ()).await }, Act::PowerRead);
    }

    fn start_legacy_import(&mut self, cx: &mut Cx<Act>) {
        if self.legacy_done || self.legacy_in_flight {
            return;
        }
        self.legacy_in_flight = true;
        let legacy = cx.service::<LegacyV1>();
        let timer = cx.service::<TimerV1>();
        let now_ms = cx.now_ms();
        cx.run(old::fetch(legacy, timer, now_ms), Act::LegacyDone);
    }

    fn schedule_legacy_retry(&mut self, cx: &mut Cx<Act>) {
        self.legacy_failures = self.legacy_failures.saturating_add(1);
        let millis = retry_after(self.legacy_failures);
        let timer = cx.service::<TimerV1>();
        let after = After { id: LEGACY_RETRY_TIMER.to_owned(), millis, notice: None };
        cx.send(async move { timer.after(Caller::default(), after).await });
    }

    fn cancel_legacy_retry(&self, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerV1>();
        let cancel = Cancel { id: LEGACY_RETRY_TIMER.to_owned() };
        cx.send(async move { timer.cancel(Caller::default(), cancel).await.map(drop) });
    }

    fn finish_legacy_import(&mut self, result: Result<OldData, Failure>, cx: &mut Cx<Act>) {
        self.legacy_in_flight = false;
        match result {
            Ok(data) => {
                if let Some(show_curve) = data.prefs.show_curve {
                    self.show_curve = show_curve;
                }
                if let Some(collapsed_mode) = data.prefs.collapsed_mode {
                    self.collapsed_mode = collapsed_mode;
                }
                if let Some(low_alert) = data.prefs.low_battery_alert {
                    self.low_battery_alert = low_alert;
                }
                if let Some(threshold) = data.prefs.low_battery_threshold {
                    self.low_battery_threshold = threshold;
                }
                if !data.history.is_empty() && self.battery_history.is_empty() {
                    let large = data.history.len() >= 32;
                    self.battery_history = data.history;
                    if large {
                        cx.start_afresh(true);
                    }
                }
                if data.complete {
                    self.legacy_done = true;
                    self.legacy_failures = 0;
                    self.cancel_legacy_retry(cx);
                    self.sync_watches(cx);
                } else {
                    self.schedule_legacy_retry(cx);
                }
            }
            Err(_) => {
                self.schedule_legacy_retry(cx);
            }
        }
    }
}

impl Plugin for Devices {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        view::page(self, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.sync_watches(cx);
        self.start_legacy_import(cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.sync_watches(cx);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.id == PAGE {
            self.page_visible = visible;
            self.sync_watches(cx);
            if visible && self.on_battery.is_none() {
                self.read_power_now(cx);
            }
        }
    }

    fn banner_closed(&mut self, _id: &str, _why: Closed, _cx: &mut Cx<Act>) {}

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Refresh => self.read_power_now(cx),
            Act::PickCurvePoint => {
                let picked = cx.value::<usize>().filter(|&index| index < self.battery_history.len());
                self.picked_point = picked;
            }
            Act::PowerSource(source) => self.apply_power_source(source, cx),
            Act::PowerRead(result) => {
                self.refreshing = false;
                match result {
                    Ok(source) => self.apply_power_source(source, cx),
                    Err(failure) => self.power_error = Some(failure.message),
                }
            }
            Act::Woke => self.read_power_now(cx),
            Act::Due(due) if due.id == LEGACY_RETRY_TIMER => self.start_legacy_import(cx),
            Act::Due(_) => {}
            Act::LegacyDone(result) => self.finish_legacy_import(result, cx),
        }
    }
}

fuyu_plugin::export!(Devices);
