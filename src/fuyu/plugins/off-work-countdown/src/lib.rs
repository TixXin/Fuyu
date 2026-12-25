mod bar;
pub mod model;
pub mod old;
pub mod page;
pub mod schedule;

use std::collections::BTreeMap;

use fuyu_contracts_island::{IslandV1, Settings as OpenSettings};
use fuyu_contracts_planner::holidays::{Between, Changed as HolidaysChanged, Days, HolidaysV1};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Closed, Cx, Env, Failure, Node, Plugin, Point, Surface, Texts};
use fuyu_system_base::timer::{After, Cancel, Due, Now, Pace, TimerV1, retry_after};
use fuyu_system_data::fs::FsV1;
use fuyu_system_legacy::LegacyV1;
use serde::{Deserialize, Serialize};

use crate::bar::{OFF_WORK_TIMER, PHASE_TIMER};
use crate::model::{HolidayDay, OffWorkSettings};
use crate::old::Old;
use crate::schedule::{civil_from_days, holiday_query_range, to_local_ms};

pub const PLUGIN_ID: &str = "@fuyu/off-work-countdown";
pub const PAGE: &str = "main";
pub const BAR: &str = "bar";
pub const BANNER: &str = "off-work";
pub const HOLIDAY_RETRY_TIMER: &str = "holidays-retry";
const MAX_HOLIDAY_RETRIES: u32 = 3;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OffWork {
    pub holidays: BTreeMap<String, HolidayDay>,
    pub holiday_years: Vec<i32>,
    pub unknown_years: Vec<i32>,
    pub holiday_updated_ms: Option<u64>,
    pub bubble_dismissed_shift: Option<String>,
    pub imported: bool,
    #[serde(skip)]
    pub holiday_loading: bool,
    #[serde(skip)]
    pub holiday_unavailable: bool,
    #[serde(skip)]
    pub holiday_error: Option<String>,
    #[serde(skip)]
    pub settings_error: Option<String>,
    #[serde(skip)]
    pub(crate) page_visible: bool,
    #[serde(skip)]
    pub(crate) bar_shown: bool,
    #[serde(skip)]
    pub(crate) banner_shift: Option<String>,
    #[serde(skip)]
    pub(crate) utc_offset_min: Option<i32>,
    #[serde(skip)]
    pub(crate) phase_timer_at: Option<i64>,
    #[serde(skip)]
    pub(crate) off_work_timer_at: Option<i64>,
    #[serde(skip)]
    pub(crate) tick_ms: Option<u64>,
    #[serde(skip)]
    holiday_retry_failures: u32,
    #[serde(skip)]
    last_holiday_range: Option<(String, String)>,
}

pub struct HolidayBatch {
    pub from: String,
    pub to: String,
    pub days: BTreeMap<String, HolidayDay>,
    pub years: Vec<i32>,
    pub unknown: Vec<i32>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    RefreshHolidays,
    OpenSettings,
    DismissBanner(String),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Clock(Now),
    #[serde(skip)]
    HolidaysChanged(HolidaysChanged),
    #[serde(skip)]
    Holidays(Result<HolidayBatch, Failure>),
    #[serde(skip)]
    SettingsOpened(Result<(), Failure>),
    #[serde(skip)]
    Imported(Result<Option<Old>, Failure>),
}

impl OffWork {
    pub(crate) fn offset_minutes(&self, env: &Env) -> i32 {
        self.utc_offset_min.unwrap_or_else(|| ((env.local_ms() as i64 - env.now_ms() as i64) / 60_000) as i32)
    }

    fn request_holidays(&mut self, force: bool, cx: &mut Cx<Act>) {
        if !OffWorkSettings::read(cx).use_holidays {
            self.cancel_holiday_retry(cx);
            self.holiday_loading = false;
            self.holiday_error = None;
            return;
        }
        if self.holiday_loading {
            return;
        }
        let range = holiday_query_range(cx.now_ms() as i64, self.offset_minutes(cx));
        if !force && self.last_holiday_range.as_ref() == Some(&range) && self.holiday_error.is_none() && !self.holiday_unavailable {
            return;
        }
        self.holiday_loading = true;
        self.holiday_error = None;
        let holidays = cx.service::<HolidaysV1>();
        let timer = cx.service::<TimerV1>();
        let (from, to) = range;
        let between = Between { from: from.clone(), to: to.clone() };
        cx.run(
            async move {
                let got: Days = holidays.days(Caller::default(), between).await?;
                let mut pace = Pace::new(timer);
                let mut map = BTreeMap::new();
                let mut years = Vec::new();
                for day in got.days {
                    pace.spend(128).await;
                    if let Some((y, _, _)) = crate::model::parse_date_key(&day.date) {
                        years.push(y);
                        map.insert(day.date.clone(), HolidayDay { date: day.date, name: day.name, off: day.off });
                    }
                }
                years.sort_unstable();
                years.dedup();
                Ok(HolidayBatch { from, to, days: map, years, unknown: got.unknown_years })
            },
            Act::Holidays,
        );
    }

    fn apply_holidays(&mut self, result: Result<HolidayBatch, Failure>, cx: &mut Cx<Act>) {
        self.holiday_loading = false;
        match result {
            Ok(batch) => {
                let HolidayBatch { from, to, days: incoming, years: incoming_years, unknown } = batch;
                self.holidays.retain(|date, _| date < &from || date > &to);
                self.holidays.extend(incoming);
                let mut years = incoming_years;
                for date in self.holidays.keys() {
                    if let Some((y, _, _)) = crate::model::parse_date_key(date) {
                        years.push(y);
                    }
                }
                years.sort_unstable();
                years.dedup();
                self.holiday_years = years;
                self.unknown_years = unknown;
                self.holiday_updated_ms = Some(cx.now_ms());
                self.holiday_error = None;
                self.holiday_unavailable = false;
                self.holiday_retry_failures = 0;
                self.last_holiday_range = Some((from, to));
                self.cancel_holiday_retry(cx);
            }
            Err(failure) if failure.code == Failure::NOT_READY => {
                self.holiday_unavailable = true;
                self.holiday_error = None;
                self.holiday_retry_failures = 0;
                self.cancel_holiday_retry(cx);
            }
            Err(failure) => {
                self.holiday_unavailable = false;
                self.holiday_error = Some(failure.message);
                if self.holiday_retry_failures < MAX_HOLIDAY_RETRIES {
                    self.holiday_retry_failures += 1;
                    let millis = retry_after(self.holiday_retry_failures);
                    let timer = cx.service::<TimerV1>();
                    let after = After { id: HOLIDAY_RETRY_TIMER.to_owned(), millis, notice: None };
                    cx.send(async move { timer.after(Caller::default(), after).await });
                }
            }
        }
    }

    fn cancel_holiday_retry(&mut self, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerV1>();
        cx.send(async move { timer.cancel(Caller::default(), Cancel { id: HOLIDAY_RETRY_TIMER.to_owned() }).await.map(drop) });
    }

    fn take_old(&mut self, old: Old, cx: &mut Cx<Act>) {
        if self.holidays.is_empty() && !old.holidays.is_empty() {
            self.holidays = old.holidays;
            self.holiday_years = old.holiday_years;
        }
        self.imported = true;
        if !old.settings.is_empty() {
            let legacy = cx.service::<LegacyV1>();
            cx.send(async move { legacy.adopt_settings(Caller::default(), old.settings).await.map(drop) });
        }
    }

    fn maybe_refresh_holidays_for_date(&mut self, cx: &mut Cx<Act>) {
        let settings = OffWorkSettings::read(cx);
        if !settings.use_holidays {
            return;
        }
        let range = holiday_query_range(cx.now_ms() as i64, self.offset_minutes(cx));
        let (year, month, _) = civil_from_days(to_local_ms(cx.now_ms() as i64, self.offset_minutes(cx)).div_euclid(schedule::DAY_MS));
        let needs_next_year = month >= 11 && !self.holiday_years.contains(&(year + 1));
        if self.last_holiday_range.as_ref() != Some(&range) || needs_next_year || !self.unknown_years.is_empty() {
            self.request_holidays(true, cx);
        }
    }
}

impl Plugin for OffWork {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        page::render_page(self, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(TimerV1::clock(), (), Act::Clock);
        cx.watch(HolidaysV1::changed(), (), Act::HolidaysChanged);
        if !self.imported {
            let work = old::fetch(cx.service::<LegacyV1>(), cx.service::<FsV1>(), cx.service::<TimerV1>());
            cx.run(work, Act::Imported);
        }
        self.request_holidays(false, cx);
        self.refresh(cx);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.point == Point::IslandPage {
            self.page_visible = visible;
            if !visible {
                self.settings_error = None;
            }
            self.refresh(cx);
        }
    }

    fn banner_closed(&mut self, id: &str, why: Closed, _cx: &mut Cx<Act>) {
        if id == BANNER
            && let Some(shift) = self.banner_shift.take()
            && matches!(why, Closed::Dismissed | Closed::Acted)
        {
            self.bubble_dismissed_shift = Some(shift);
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        let settings = OffWorkSettings::read(cx);
        if settings.use_holidays {
            self.holiday_retry_failures = 0;
            self.request_holidays(false, cx);
        } else {
            self.holiday_retry_failures = 0;
            self.holiday_loading = false;
            self.holiday_error = None;
            self.holiday_unavailable = false;
            self.last_holiday_range = None;
            self.cancel_holiday_retry(cx);
        }
        self.refresh(cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "refresh-holidays" {
            self.holiday_retry_failures = 0;
            self.request_holidays(true, cx);
        }
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        self.holiday_loading = false;
        self.set_tick(None, cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::RefreshHolidays => {
                self.holiday_retry_failures = 0;
                self.request_holidays(true, cx);
            }
            Act::OpenSettings => {
                self.settings_error = None;
                let island = cx.service::<IslandV1>();
                cx.run(async move { island.settings(Caller::default(), OpenSettings { plugin: String::new() }).await }, Act::SettingsOpened);
            }
            Act::DismissBanner(shift_key) => {
                self.bubble_dismissed_shift = Some(shift_key);
                self.clear_banner(cx);
            }
            Act::Due(due) => {
                if due.id == HOLIDAY_RETRY_TIMER {
                    self.request_holidays(true, cx);
                } else {
                    if due.id == PHASE_TIMER {
                        self.phase_timer_at = None;
                        self.maybe_refresh_holidays_for_date(cx);
                    } else if due.id == OFF_WORK_TIMER {
                        self.off_work_timer_at = None;
                    }
                    self.refresh(cx);
                }
            }
            Act::Clock(now) => {
                self.utc_offset_min = Some(now.utc_offset_minutes);
                self.phase_timer_at = None;
                self.off_work_timer_at = None;
                self.maybe_refresh_holidays_for_date(cx);
                self.refresh(cx);
            }
            Act::HolidaysChanged(_) => {
                if OffWorkSettings::read(cx).use_holidays {
                    self.holiday_retry_failures = 0;
                    self.request_holidays(true, cx);
                }
            }
            Act::Holidays(result) => {
                self.apply_holidays(result, cx);
                self.refresh(cx);
            }
            Act::SettingsOpened(Ok(())) => self.settings_error = None,
            Act::SettingsOpened(Err(failure)) => self.settings_error = Some(failure.message),
            Act::Imported(Ok(Some(old))) if !self.imported => {
                self.take_old(old, cx);
                self.refresh(cx);
            }
            Act::Imported(Ok(_)) => {}
            Act::Imported(Err(failure)) => eprintln!("the old off-work-countdown could not be read: {}", failure.code),
        }
    }
}

fuyu_plugin::export!(OffWork);
