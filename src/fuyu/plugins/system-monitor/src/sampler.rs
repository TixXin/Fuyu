use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Env, Failure, Point, Surface};
use fuyu_system_base::timer::{After, Cancel, Every, Pace};

use crate::bar::build_trail;
use crate::history::{HistoryPoint, NETWORK_SETTLE_MS, WIDGET_DOWNS_LIMIT};
use fuyu_system_machine::sysinfo::{BaseReading, BaseRequest, BatteryInfo, DiskInfo, GpuRequest, GpuSource, SysinfoV1, TopProgramsRequest};
use crate::monitor::{MonitorSnapshot, SystemMonitorV1};
use crate::model::{
    BACKGROUND_GPU_INTERVAL_MS, BACKGROUND_INTERVAL_MS, BATTERY_INTERVAL_MS, DISK_INTERVAL_MS, GPU_INTERVAL_MS,
    MonitorConfig, MonitorFeatures, MonitorSample, NetworkReading, PAGE_INTERVAL_MS, PROGRAMS_INTERVAL_MS,
    PROGRAMS_LIMIT, ProgramsReading, Reading, Readings, SLACK_MS, WIDGET_INTERVAL_MS, bar_has_cells, bar_has_network,
    clamp_percent, rank_programs_paced, resolve_gpu, round1,
};
use crate::services::TimerV1;
use crate::{
    Act, BAR_ID, PAGE_ID, PROGRAMS_LIST_ID, SAMPLE_TIMER, SETTLE_TIMER, STATUS_WIDGET_ID, SystemMonitor,
    WIDGET_APPS_LIST_ID,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct SamplePlan {
    page: bool,
    bar: bool,
    status_widget: bool,
    network_widget: bool,
    background: bool,
    force: bool,
}

#[derive(Debug)]
pub struct SamplePayload {
    pub taken_at: u64,
    pub plan_record_history: bool,
    pub plan_bar: bool,
    pub base: Result<BaseReading, Failure>,
    pub gpu: Option<Result<GpuSource, Failure>>,
    pub programs: Option<Result<ProgramsReading, Failure>>,
    pub disk: Option<Result<Option<DiskInfo>, Failure>>,
    pub battery: Option<Result<Option<BatteryInfo>, Failure>>,
}

fn is_due(last: Option<u64>, now: u64, every: u64) -> bool {
    match last {
        None => true,
        Some(prev) => now.saturating_sub(prev) >= every.saturating_sub(SLACK_MS),
    }
}

fn is_not_ready(failure: &Failure) -> bool {
    matches!(
        failure.code.as_str(),
        Failure::NOT_READY | Failure::NOT_FOUND | Failure::UNSUPPORTED
    )
}

impl SystemMonitor {
    pub fn features(&self, env: &Env) -> MonitorFeatures {
        MonitorFeatures::for_system(env.system())
    }

    pub(crate) fn ensure_readings(&mut self, env: &Env) {
        if !self.readings_ready {
            self.readings = Readings::fresh(self.features(env));
            self.readings_ready = true;
        }
    }

    pub(crate) fn island_connected(&self) -> bool {
        self.page_open || self.bar_open || self.status_widget_open || self.network_widget_open
    }

    pub(crate) fn screen_awake(&self) -> bool {
        !self.asleep && self.displays_awake
    }

    pub(crate) fn bar_displayed(&self, config: &MonitorConfig, features: &MonitorFeatures) -> bool {
        self.screen_awake() && self.bar_open && bar_has_cells(config, features)
    }

    pub(crate) fn recording(&self, config: &MonitorConfig) -> bool {
        if self.asleep {
            return false;
        }
        config.background_history || (self.screen_awake() && self.island_connected())
    }

    pub(crate) fn background_extras(&self, config: &MonitorConfig, env: &Env) -> bool {
        if self.asleep {
            return false;
        }
        config.background_history || (env.system() == "macos" && self.screen_awake() && self.island_connected())
    }

    pub(crate) fn keeps_network(&self, config: &MonitorConfig, features: &MonitorFeatures, env: &Env) -> bool {
        if !features.network || self.asleep {
            return false;
        }
        if self.screen_awake() && (self.page_open || self.network_widget_open) {
            return true;
        }
        if self.bar_displayed(config, features) && bar_has_network(config, features) {
            return true;
        }
        self.background_extras(config, env)
    }

    pub fn wanted_period(&self, env: &Env) -> u64 {
        if self.asleep {
            return 0;
        }
        let config = MonitorConfig::read(env);
        let features = self.features(env);
        if self.screen_awake() {
            if self.page_open {
                return PAGE_INTERVAL_MS;
            }
            let mut best = 0_u64;
            let mut consider = |ms: u64| {
                if ms > 0 && (best == 0 || ms < best) {
                    best = ms;
                }
            };
            if self.status_widget_open || self.network_widget_open {
                consider(WIDGET_INTERVAL_MS);
            }
            if self.bar_displayed(&config, &features) {
                consider(config.interval_ms.min(BACKGROUND_INTERVAL_MS));
            }
            if self.recording(&config) {
                consider(BACKGROUND_INTERVAL_MS);
            }
            return best;
        }
        if config.background_history {
            BACKGROUND_INTERVAL_MS
        } else {
            0
        }
    }

    pub(crate) fn sync_timers(&mut self, cx: &mut Cx<Act>) {
        let wanted = self.wanted_period(cx);
        if wanted == 0 {
            if self.timer_period != 0 {
                self.timer_period = 0;
                let timer = cx.service::<TimerV1>();
                cx.send(async move {
                    let _ = timer.cancel(Caller::default(), Cancel { id: SAMPLE_TIMER.to_owned() }).await;
                    Ok(())
                });
            }
            self.cancel_settle(cx);
            return;
        }
        if wanted != self.timer_period {
            self.timer_period = wanted;
            let timer = cx.service::<TimerV1>();
            cx.send(async move {
                timer
                    .every(
                        Caller::default(),
                        Every {
                            id: SAMPLE_TIMER.to_owned(),
                            millis: wanted,
                        },
                    )
                    .await
            });
        }
    }

    pub(crate) fn arm_settle(&mut self, cx: &mut Cx<Act>) {
        self.settle_armed = true;
        let timer = cx.service::<TimerV1>();
        cx.send(async move {
            timer
                .after(
                    Caller::default(),
                    After {
                        id: SETTLE_TIMER.to_owned(),
                        millis: NETWORK_SETTLE_MS,
                        notice: None,
                    },
                )
                .await
        });
    }

    pub(crate) fn cancel_settle(&mut self, cx: &mut Cx<Act>) {
        if self.settle_armed {
            self.settle_armed = false;
            let timer = cx.service::<TimerV1>();
            cx.send(async move {
                let _ = timer.cancel(Caller::default(), Cancel { id: SETTLE_TIMER.to_owned() }).await;
                Ok(())
            });
        }
    }

    pub(crate) fn sync_trail(&self, cx: &mut Cx<Act>) {
        let config = MonitorConfig::read(cx);
        let features = self.features(cx);
        match build_trail(self.sample.as_ref(), &config, &features, cx) {
            Some(trail) => cx.trail(BAR_ID, &trail),
            None => cx.hide_trail(BAR_ID),
        }
    }

    pub(crate) fn sync_published(&mut self, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        let snapshot = MonitorSnapshot {
            system: cx.system().to_owned(),
            sampling: self.timer_period > 0,
            updated_at: now,
            sample: self.sample.clone(),
        };
        let hist = self.history.snapshot(now);
        self.shared.set(snapshot.clone(), hist);
        cx.publish(SystemMonitorV1::snapshot(), &snapshot);
    }

    pub(crate) fn notify_visible_surfaces(&self, cx: &mut Cx<Act>) {
        if self.page_open {
            cx.rows_changed(&Surface::page(PAGE_ID), PROGRAMS_LIST_ID);
        }
        if self.status_widget_open {
            cx.rows_changed(&Surface::new(Point::Widget, STATUS_WIDGET_ID), WIDGET_APPS_LIST_ID);
        }
    }

    pub(crate) fn forget_network(&mut self, hold: Option<NetworkReading>, cx: &mut Cx<Act>) {
        let features = self.features(cx);
        self.cancel_settle(cx);
        self.network_tracker.forget(hold);
        self.readings.network = if features.network {
            Reading::Pending
        } else {
            Reading::Unsupported
        };
        if let Some(sample) = &mut self.sample {
            let live = self.readings.network.clone();
            sample.network = self.network_tracker.shown(&live);
        }
    }

    fn build_plan(&mut self, now: u64, force: bool, env: &Env) -> Option<SamplePlan> {
        if self.asleep && !force {
            return None;
        }
        let config = MonitorConfig::read(env);
        let features = self.features(env);
        let awake = self.screen_awake();
        let page = awake && self.page_open;
        let bar_on = self.bar_displayed(&config, &features);
        let bar = bar_on && (force || is_due(self.last_bar_at, now, config.interval_ms));
        let status_widget = awake && self.status_widget_open;
        let network_widget = awake && self.network_widget_open;
        let background = !page
            && (bar_on || self.recording(&config))
            && (force || is_due(self.last_background_at, now, BACKGROUND_INTERVAL_MS));

        if !force && !page && !bar && !status_widget && !network_widget && !background {
            return None;
        }
        if bar {
            self.last_bar_at = Some(now);
        }
        if background {
            self.last_background_at = Some(now);
        }
        Some(SamplePlan {
            page,
            bar,
            status_widget,
            network_widget,
            background,
            force,
        })
    }

    pub(crate) fn request_sample(&mut self, force: bool, cx: &mut Cx<Act>) {
        if self.sampling {
            return;
        }
        self.ensure_readings(cx);
        let now = cx.now_ms();
        let Some(plan) = self.build_plan(now, force, cx) else {
            return;
        };

        let config = MonitorConfig::read(cx);
        let features = self.features(cx);
        let macos = cx.system() == "macos";
        let extras = plan.background && self.background_extras(&config, cx);

        let memory_shown = plan.page
            || plan.status_widget
            || (plan.bar && config.bar_memory)
            || plan.force;
        let need_network = features.network
            && (plan.page
                || plan.network_widget
                || (plan.bar && bar_has_network(&config, &features))
                || extras);
        let need_cpu_temp = features.cpu_temperature
            && (plan.page || (plan.bar && config.bar_cpu_temperature));

        let base_req = BaseRequest {
            memory: memory_shown,
            network: need_network,
            cpu_temperature: need_cpu_temp,
        };

        let gpu_req = if features.gpu {
            if plan.page && (plan.force || is_due(self.last_gpu_at, now, GPU_INTERVAL_MS)) {
                self.last_gpu_at = Some(now);
                Some(GpuRequest { detail: true, memory: true })
            } else if !plan.page {
                let bar_gpu_temp = plan.bar && config.bar_gpu_temperature && features.gpu_temperature;
                let bar_vram = plan.bar && config.bar_vram;
                let gpu_every = if bar_gpu_temp || bar_vram {
                    GPU_INTERVAL_MS
                } else if config.background_history {
                    BACKGROUND_INTERVAL_MS
                } else {
                    BACKGROUND_GPU_INTERVAL_MS
                };
                if (extras || bar_gpu_temp || bar_vram) && (plan.force || is_due(self.last_gpu_at, now, gpu_every)) {
                    self.last_gpu_at = Some(now);
                    Some(GpuRequest {
                        detail: false,
                        memory: bar_vram,
                    })
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        let need_programs = features.programs
            && (plan.page || plan.status_widget)
            && (plan.force
                || matches!(self.readings.programs, Reading::Pending)
                || is_due(self.last_programs_at, now, PROGRAMS_INTERVAL_MS));
        if need_programs {
            self.last_programs_at = Some(now);
        }

        let bar_on = self.bar_displayed(&config, &features);
        let need_disk = features.disk
            && config.bar_disk
            && (if plan.page { bar_on } else { plan.bar })
            && (plan.force
                || matches!(self.readings.disk, Reading::Pending)
                || is_due(self.last_disk_at, now, DISK_INTERVAL_MS));
        if need_disk {
            self.last_disk_at = Some(now);
        }

        let need_battery = features.battery
            && (plan.page || (plan.bar && config.bar_battery))
            && (plan.force
                || matches!(self.readings.battery, Reading::Pending)
                || is_due(self.last_battery_at, now, BATTERY_INTERVAL_MS));
        if need_battery {
            self.last_battery_at = Some(now);
        }

        self.sampling = true;
        let sysinfo = cx.service::<SysinfoV1>();
        let timer = cx.service::<TimerV1>();
        let plan_record_history = plan.page || plan.background;
        let plan_bar = plan.bar;

        cx.run(
            async move {
                let base = sysinfo.base(Caller::default(), base_req).await;
                if base.is_err() {
                    return Box::new(SamplePayload {
                        taken_at: now,
                        plan_record_history,
                        plan_bar,
                        base,
                        gpu: None,
                        programs: None,
                        disk: None,
                        battery: None,
                    });
                }
                let gpu = match gpu_req {
                    Some(req) => Some(sysinfo.gpu(Caller::default(), req).await),
                    None => None,
                };
                let programs = if need_programs {
                    match sysinfo
                        .top_programs(Caller::default(), TopProgramsRequest { limit: PROGRAMS_LIMIT as u32 })
                        .await
                    {
                        Ok(rows) => {
                            let mut pace = Pace::new(timer);
                            let ranked = rank_programs_paced(rows, PROGRAMS_LIMIT, macos, &mut pace).await;
                            Some(Ok(ranked))
                        }
                        Err(err) => Some(Err(err)),
                    }
                } else {
                    None
                };
                let disk = if need_disk {
                    Some(sysinfo.disk(Caller::default(), ()).await)
                } else {
                    None
                };
                let battery = if need_battery {
                    Some(sysinfo.battery(Caller::default(), ()).await)
                } else {
                    None
                };

                Box::new(SamplePayload {
                    taken_at: now,
                    plan_record_history,
                    plan_bar,
                    base,
                    gpu,
                    programs,
                    disk,
                    battery,
                })
            },
            Act::Sampled,
        );
    }

    pub(crate) fn handle_sampled(&mut self, payload: SamplePayload, cx: &mut Cx<Act>) {
        self.sampling = false;
        let base = match payload.base {
            Ok(reading) => {
                self.screen.unavailable = false;
                self.screen.error = None;
                reading
            }
            Err(failure) => {
                if is_not_ready(&failure) {
                    self.screen.unavailable = true;
                    self.screen.error = None;
                } else {
                    self.screen.unavailable = false;
                    self.screen.error = Some(failure.message);
                }
                return;
            }
        };

        let features = self.features(cx);
        let cpu_percent = round1(clamp_percent(base.cpu_percent));
        let cores: Vec<f64> = base.cores.into_iter().map(|c| round1(clamp_percent(c))).collect();

        if let Some(used) = base.memory_used_bytes {
            self.memory_used_cache = Some(used);
        }
        let mem_total = base.memory_total_bytes;
        let mem_used = self
            .memory_used_cache
            .unwrap_or(0)
            .min(mem_total.max(self.memory_used_cache.unwrap_or(0)));
        let mem_percent = if mem_total > 0 {
            round1(clamp_percent((mem_used as f64 / mem_total as f64) * 100.0))
        } else {
            0.0
        };

        if features.cpu_temperature && base.cpu_temperature.is_some() {
            self.readings.cpu_temperature_c =
                self.thermal_guard
                    .evaluate(base.cpu_temperature, cpu_percent, payload.taken_at);
            self.remembered_zone_c = self.thermal_guard.remembered();
        }

        let live_network = if features.network {
            if base.network.is_some() {
                let live = self.network_tracker.observe(payload.taken_at, base.network);
                self.readings.network = live.clone();
                live
            } else {
                self.readings.network.clone()
            }
        } else {
            Reading::Unsupported
        };

        if let Some(net) = live_network.value() {
            self.widget_downs.push(net.down_bytes_per_sec);
            if self.widget_downs.len() > WIDGET_DOWNS_LIMIT {
                let extra = self.widget_downs.len() - WIDGET_DOWNS_LIMIT;
                self.widget_downs.drain(..extra);
            }
        }

        if let Some(gpu_res) = payload.gpu {
            self.readings.gpu = match gpu_res {
                Ok(source) => resolve_gpu(&source, mem_total),
                Err(err) => Reading::Error(err.message),
            };
        }

        if let Some(prog_res) = payload.programs {
            self.readings.programs = match prog_res {
                Ok(ranked) => Reading::Ok(ranked),
                Err(err) => Reading::Error(err.message),
            };
        }

        if let Some(disk_res) = payload.disk {
            self.readings.disk = match disk_res {
                Ok(Some(info)) => Reading::Ok(info),
                Ok(None) => Reading::Absent,
                Err(err) => Reading::Error(err.message),
            };
        }

        if let Some(bat_res) = payload.battery {
            self.readings.battery = match bat_res {
                Ok(Some(info)) => Reading::Ok(info),
                Ok(None) => Reading::Absent,
                Err(err) => Reading::Error(err.message),
            };
        }

        let shown_network = self.network_tracker.shown(&live_network);

        let sample = MonitorSample {
            taken_at: payload.taken_at,
            system: cx.system().to_owned(),
            cpu_percent,
            cores,
            cpu_model: base.cpu_model,
            memory_used_bytes: mem_used,
            memory_total_bytes: mem_total,
            memory_percent: mem_percent,
            uptime_sec: base.uptime_sec,
            hostname: base.hostname,
            arch: base.arch,
            cpu_temperature_c: self.readings.cpu_temperature_c.clone(),
            gpu: self.readings.gpu.clone(),
            network: shown_network,
            battery: self.readings.battery.clone(),
            disk: self.readings.disk.clone(),
            programs: self.readings.programs.clone(),
        };

        if payload.plan_record_history {
            self.history.add(HistoryPoint::from_sample(&sample, &live_network));
        }

        self.sample = Some(sample);

        if payload.plan_bar && self.network_tracker.is_holding() {
            self.arm_settle(cx);
        }

        self.sync_trail(cx);
        self.sync_published(cx);
        self.fetch_icons(cx);
        self.notify_visible_surfaces(cx);
    }

    pub(crate) fn handle_network_settled(&mut self, at: u64, result: Result<BaseReading, Failure>, cx: &mut Cx<Act>) {
        self.settle_armed = false;
        let config = MonitorConfig::read(cx);
        let features = self.features(cx);
        if !self.network_tracker.is_holding() || !self.keeps_network(&config, &features, cx) {
            return;
        }
        let Ok(base) = result else {
            return;
        };
        let live = self.network_tracker.observe(at, base.network);
        if matches!(live, Reading::Pending) {
            return;
        }
        self.readings.network = live.clone();
        if let Some(net) = live.value() {
            self.widget_downs.push(net.down_bytes_per_sec);
            if self.widget_downs.len() > WIDGET_DOWNS_LIMIT {
                let extra = self.widget_downs.len() - WIDGET_DOWNS_LIMIT;
                self.widget_downs.drain(..extra);
            }
        }
        if let Some(sample) = &mut self.sample {
            sample.network = self.network_tracker.shown(&live);
        }
        self.sync_trail(cx);
        self.sync_published(cx);
    }

    pub(crate) fn on_page_closed(&mut self, cx: &mut Cx<Act>) {
        let config = MonitorConfig::read(cx);
        let features = self.features(cx);
        let kept_bat = self.readings.battery.clone();
        let kept_disk = self.readings.disk.clone();
        let prev_net = self.readings.network.value().copied();

        self.readings = Readings::fresh(features);
        self.last_gpu_at = None;
        self.last_programs_at = None;

        if self.bar_displayed(&config, &features) && config.bar_battery {
            self.readings.battery = kept_bat;
        }
        if self.bar_displayed(&config, &features) && config.bar_disk {
            self.readings.disk = kept_disk;
        }
        if !self.keeps_network(&config, &features, cx) {
            let hold = bar_has_network(&config, &features).then_some(prev_net).flatten();
            self.forget_network(hold, cx);
        }

        let need_immediate_gpu = self.background_extras(&config, cx)
            || (self.bar_displayed(&config, &features)
                && (config.bar_vram || (config.bar_gpu_temperature && features.gpu_temperature)));
        if need_immediate_gpu {
            self.last_background_at = None;
            self.last_bar_at = None;
            self.request_sample(false, cx);
        }
    }
}
