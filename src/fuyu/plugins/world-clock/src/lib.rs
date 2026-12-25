pub mod cities;
pub mod civil;
pub mod clock;
pub mod model;
pub mod old;
mod page;
pub mod zone;

use fuyu_contracts_island::{IslandV1, Open as OpenIsland, Settings as OpenSettings};
use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::view::{Action, Hover, IconSource, Level, Trail};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts};
use fuyu_system_base::timer::{After, Cancel, Due, Now, TimerV1};
use fuyu_system_data::fs::FsV1;
use fuyu_system_legacy::LegacyV1;
use serde::{Deserialize, Serialize};

use crate::cities::search_cities;
use crate::clock::{
    format_clock_chip, format_time, is_zh, join_time, local_info, ms_until_next_tick, uses_12_hour,
    zone_info,
};
use crate::model::{
    AddError, BarStyle, ClockClickAction, ClockPrefs, MAX_CITIES, Settings, WorldCity, add_city,
    city_label, default_cities, focus_city, is_duplicate, place_city, primary_city, remove_city,
    rename_city, shift_city, tidy_cities,
};
use crate::old::Old;

pub const PLUGIN_ID: &str = "@fuyu/world-clock";
pub const PAGE_ID: &str = "main";
pub const BAR_TRAIL_ID: &str = "bar";
pub const CLOCK_TRAIL_ID: &str = "clock";
pub const WIDGET_ID: &str = "world-clock";
pub const HOVER_ID: &str = "hover";
pub const MANAGE_ID: &str = "manage";
pub const CITY_LIST: &str = "cities";
pub const MANAGE_LIST: &str = "manage-cities";
pub const SEARCH_INPUT: &str = "city-search";
pub const SEARCH_RESULTS: &str = "search-results";
pub const MANAGE_SEARCH: &str = "manage-search";
pub const RENAME_INPUT: &str = "rename-city";
pub const TICK_TIMER_ID: &str = "world-clock-tick";
pub const CALENDAR_PAGE: &str = "@fuyu/calendar/main";

#[derive(Default)]
pub struct Screen {
    pub adding: bool,
    pub query: String,
    pub manage_query: String,
    pub renaming: Option<String>,
    pub rename_draft: String,
    pub error: Option<String>,
    pub local_offset_min: Option<i32>,
    pub timer_armed: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldClock {
    pub cities: Vec<WorldCity>,
    pub initialized: bool,
    pub user_edited: bool,
    pub next_id: u64,
    pub imported: bool,
    #[serde(skip)]
    pub screen: Screen,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    StartAdd,
    CancelAdd,
    Search,
    ClearSearch,
    AddFirst,
    ManageSearch,
    ClearManageSearch,
    ManageAddFirst,
    Add {
        time_zone: String,
        label_zh: String,
        label_en: String,
        short_code: String,
    },
    Remove(String),
    Focus(String),
    Shift(String, bool),
    Sort,
    Rename,
    StartRename(String),
    RenameDraft,
    CommitRename,
    CancelRename,
    OpenCalendar,
    ClockNoop,
    OpenSettings,
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Clock(Now),
    #[serde(skip)]
    SyncedNow(Result<Now, Failure>),
    #[serde(skip)]
    Imported(Result<Option<Old>, Failure>),
    #[serde(skip)]
    Carried(Result<(), Failure>),
    #[serde(skip)]
    CalendarOpened(Result<(), Failure>),
    #[serde(skip)]
    SettingsOpened(Result<(), Failure>),
}

impl WorldClock {
    pub fn now_utc_ms(&self, env: &Env) -> i64 {
        i64::try_from(env.now_ms()).unwrap_or(i64::MAX)
    }

    pub fn local_offset(&self, env: &Env) -> i32 {
        if let Some(offset) = self.screen.local_offset_min {
            return offset;
        }
        let now = env.now_ms() as i64;
        let local = env.local_ms() as i64;
        ((local - now) / 60_000) as i32
    }

    fn any_surface_visible(&self, env: &Env) -> bool {
        env.is_visible(&Surface::page(PAGE_ID))
            || env.is_visible(&Surface::new(Point::Widget, WIDGET_ID))
    }

    fn bar_active(&self, settings: &Settings) -> bool {
        settings.show_in_bar && (primary_city(&self.cities).is_some() || settings.show_local)
    }

    fn hover_active(&self, settings: &Settings) -> bool {
        settings.show_hover && (primary_city(&self.cities).is_some() || settings.show_local)
    }

    fn tick_requirement(&self, env: &Env) -> Option<bool> {
        let settings = Settings::from_env(env);
        let clock_prefs = ClockPrefs::from_env(env);
        let bar_on = self.bar_active(&settings);
        let hover_on = self.hover_active(&settings);
        let clock_on = clock_prefs.show_in_bar;
        let visible = self.any_surface_visible(env);
        if !bar_on && !hover_on && !clock_on && !visible {
            return None;
        }
        let need_seconds = ((bar_on || hover_on || visible) && settings.show_seconds)
            || (clock_on && clock_prefs.show_seconds);
        Some(need_seconds)
    }

    fn sync_trails(&mut self, cx: &mut Cx<Act>) {
        let settings = Settings::from_env(cx);
        let clock_prefs = ClockPrefs::from_env(cx);
        let zh = is_zh(cx.locale());
        let utc_ms = self.now_utc_ms(cx);
        let local_offset = self.local_offset(cx);

        if self.bar_active(&settings) {
            let twelve = uses_12_hour(settings.time_format, zh);
            let (label, code, info) = match primary_city(&self.cities) {
                Some(city) => {
                    let info = zone_info(utc_ms, &city.time_zone, local_offset)
                        .unwrap_or_else(|| local_info(utc_ms, local_offset));
                    (
                        city_label(city, zh).to_owned(),
                        city.short_code.clone(),
                        info,
                    )
                }
                None => (
                    cx.t("page.local").to_owned(),
                    "LOC".to_owned(),
                    local_info(utc_ms, local_offset),
                ),
            };
            let time = join_time(&format_time(info.parts, twelve, settings.show_seconds), cx);
            let text = match settings.bar_style {
                BarStyle::Name => format!("{label} {time}"),
                BarStyle::Code => format!("{code} {time}"),
                BarStyle::Time => time.clone(),
            };
            let trail = Trail {
                text,
                name: format!("{label} {time}"),
                level: Level::Ambient,
                ..Trail::default()
            };
            cx.trail(BAR_TRAIL_ID, &trail);
        } else {
            cx.hide_trail(BAR_TRAIL_ID);
        }

        if clock_prefs.show_in_bar {
            let info = local_info(utc_ms, local_offset);
            let chip = format_clock_chip(info.parts, &clock_prefs, cx);
            let on = match clock_prefs.click_action {
                ClockClickAction::Calendar => Action::of(&Act::OpenCalendar),
                ClockClickAction::None => Action::of(&Act::ClockNoop),
            };
            let trail = Trail {
                text: chip.clone(),
                name: chip,
                level: Level::Ambient,
                on,
                ..Trail::default()
            };
            cx.trail(CLOCK_TRAIL_ID, &trail);
        } else {
            cx.hide_trail(CLOCK_TRAIL_ID);
        }

        if self.hover_active(&settings) {
            let twelve = uses_12_hour(settings.time_format, zh);
            let primary = primary_city(&self.cities);
            let (title, icon_name, badge_text) = match primary {
                Some(city) => {
                    let info = zone_info(utc_ms, &city.time_zone, local_offset)
                        .unwrap_or_else(|| local_info(utc_ms, local_offset));
                    let time = join_time(
                        &format_time(info.parts, twelve, settings.show_seconds), cx);
                    let icon_name = if info.is_daytime { "sun" } else { "moon" };
                    (
                        format!("{} {time}", city_label(city, zh)),
                        icon_name,
                        city.short_code.clone(),
                    )
                }
                None => {
                    let info = local_info(utc_ms, local_offset);
                    let time = join_time(
                        &format_time(info.parts, twelve, settings.show_seconds), cx);
                    let icon_name = if info.is_daytime { "sun" } else { "moon" };
                    (
                        format!("{} {time}", cx.t("page.local")),
                        icon_name,
                        "LOC".to_owned(),
                    )
                }
            };
            let others: Vec<String> = self
                .cities
                .iter()
                .filter(|city| primary.is_none_or(|p| p.id != city.id))
                .take(3)
                .map(|city| {
                    let info = zone_info(utc_ms, &city.time_zone, local_offset)
                        .unwrap_or_else(|| local_info(utc_ms, local_offset));
                    let time = join_time(
                        &format_time(info.parts, twelve, settings.show_seconds), cx);
                    format!("{} {time}", city_label(city, zh))
                })
                .collect();
            let hover = Hover {
                title,
                body: others.join(" · "),
                badge: badge_text,
                icon: Some(IconSource::Name(icon_name.to_owned())),
                level: Level::Ambient,
                ..Hover::default()
            };
            cx.hover(HOVER_ID, &hover);
        } else {
            cx.hide_hover(HOVER_ID);
        }
    }

    fn sync_tick(&mut self, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerV1>();
        match self.tick_requirement(cx) {
            Some(need_seconds) => {
                let wait = ms_until_next_tick(cx.now_ms(), need_seconds);
                self.screen.timer_armed = true;
                let after = After {
                    id: TICK_TIMER_ID.to_owned(),
                    millis: wait,
                    notice: None,
                };
                cx.send(async move { timer.after(Caller::default(), after).await });
            }
            None => {
                if self.screen.timer_armed {
                    self.screen.timer_armed = false;
                    let cancel = Cancel {
                        id: TICK_TIMER_ID.to_owned(),
                    };
                    cx.send(async move { timer.cancel(Caller::default(), cancel).await.map(drop) });
                }
            }
        }
    }

    fn refresh(&mut self, cx: &mut Cx<Act>) {
        self.sync_trails(cx);
        self.sync_tick(cx);
    }

    fn do_add(
        &mut self,
        time_zone: &str,
        label_zh: Option<&str>,
        label_en: Option<&str>,
        short_code: Option<&str>,
        cx: &mut Cx<Act>,
    ) -> bool {
        match add_city(
            &mut self.cities,
            &mut self.next_id,
            time_zone,
            label_zh,
            label_en,
            short_code,
        ) {
            Ok(added) => {
                self.screen.error = None;
                if added {
                    self.user_edited = true;
                    self.refresh(cx);
                }
                true
            }
            Err(AddError::InvalidZone(zone)) => {
                self.screen.error = Some(cx.tf("error.invalidZone", &[("zone", &zone)]));
                false
            }
            Err(AddError::Full) => {
                self.screen.error = Some(cx.tf("error.full", &[("max", &MAX_CITIES)]));
                false
            }
        }
    }

    fn add_first_match(&mut self, query: &str, limit: usize, inline: bool, cx: &mut Cx<Act>) {
        let results = search_cities(query, limit);
        let first = results
            .into_iter()
            .find(|item| !is_duplicate(&self.cities, &item.time_zone, &item.en));
        if let Some(item) = first {
            let ok = self.do_add(
                &item.time_zone,
                Some(&item.zh),
                Some(&item.en),
                Some(&item.code),
                cx,
            );
            if ok {
                if inline {
                    self.screen.adding = false;
                    self.screen.query.clear();
                    cx.edit(&Surface::page(PAGE_ID), SEARCH_INPUT, Edit::Clear);
                } else {
                    self.screen.manage_query.clear();
                    cx.edit(
                        &Surface::new(Point::Settings, MANAGE_ID),
                        MANAGE_SEARCH,
                        Edit::Clear,
                    );
                }
            }
        }
    }

    fn take_old(&mut self, old: Old, cx: &mut Cx<Act>) {
        if !self.user_edited
            && let Some(cities) = old.cities
        {
            self.cities = tidy_cities(cities);
            self.initialized = true;
        }
        if old.settings.is_empty() {
            self.imported = true;
        } else {
            let legacy = cx.service::<LegacyV1>();
            let to_adopt = old.settings;
            cx.run(
                async move { legacy.adopt_settings(Caller::default(), to_adopt).await.map(drop) },
                Act::Carried,
            );
        }
        self.refresh(cx);
    }
}

impl Plugin for WorldClock {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Act>) {
        if !self.initialized {
            self.cities = default_cities();
            self.initialized = true;
        } else {
            self.cities = tidy_cities(std::mem::take(&mut self.cities));
        }
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(TimerV1::clock(), (), Act::Clock);
        let timer = cx.service::<TimerV1>();
        cx.run(
            async move { timer.now(Caller::default(), ()).await },
            Act::SyncedNow,
        );
        self.refresh(cx);
        if !self.imported {
            let work = old::fetch(
                cx.service::<LegacyV1>(),
                cx.service::<FsV1>(),
                cx.service::<TimerV1>(),
            );
            cx.run(work, Act::Imported);
        }
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        match surface.point {
            Point::Widget => page::widget(self, env),
            Point::Settings => page::manage(self, env),
            _ => page::island_page(self, env),
        }
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if visible {
            self.refresh(cx);
        } else {
            if surface.point == Point::IslandPage {
                self.screen.adding = false;
                self.screen.query.clear();
                self.screen.error = None;
            }
            if surface.point == Point::Settings {
                self.screen.renaming = None;
                self.screen.rename_draft.clear();
                self.screen.manage_query.clear();
                self.screen.error = None;
            }
            self.sync_tick(cx);
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.refresh(cx);
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        if self.screen.timer_armed {
            self.screen.timer_armed = false;
            let timer = cx.service::<TimerV1>();
            let cancel = Cancel {
                id: TICK_TIMER_ID.to_owned(),
            };
            cx.send(async move { timer.cancel(Caller::default(), cancel).await.map(drop) });
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::StartAdd => {
                if self.cities.len() < MAX_CITIES {
                    self.screen.adding = true;
                    self.screen.query.clear();
                    self.screen.error = None;
                } else {
                    self.screen.error = Some(cx.tf("error.full", &[("max", &MAX_CITIES)]));
                }
            }
            Act::CancelAdd => {
                self.screen.adding = false;
                self.screen.query.clear();
                self.screen.error = None;
                cx.edit(&Surface::page(PAGE_ID), SEARCH_INPUT, Edit::Clear);
            }
            Act::Search => {
                self.screen.query = cx.value().unwrap_or_default();
                self.screen.error = None;
            }
            Act::ClearSearch => {
                self.screen.query.clear();
                cx.edit(&Surface::page(PAGE_ID), SEARCH_INPUT, Edit::Clear);
            }
            Act::AddFirst => {
                let query: String = cx.value().unwrap_or_else(|| self.screen.query.clone());
                self.add_first_match(&query, 8, true, cx);
            }
            Act::ManageSearch => {
                self.screen.manage_query = cx.value().unwrap_or_default();
                self.screen.error = None;
            }
            Act::ClearManageSearch => {
                self.screen.manage_query.clear();
                cx.edit(
                    &Surface::new(Point::Settings, MANAGE_ID),
                    MANAGE_SEARCH,
                    Edit::Clear,
                );
            }
            Act::ManageAddFirst => {
                let query: String = cx
                    .value()
                    .unwrap_or_else(|| self.screen.manage_query.clone());
                self.add_first_match(&query, 30, false, cx);
            }
            Act::Add {
                time_zone,
                label_zh,
                label_en,
                short_code,
            } => {
                let ok = self.do_add(
                    &time_zone,
                    Some(&label_zh),
                    Some(&label_en),
                    Some(&short_code),
                    cx,
                );
                if ok {
                    if self.screen.adding {
                        self.screen.adding = false;
                        self.screen.query.clear();
                        cx.edit(&Surface::page(PAGE_ID), SEARCH_INPUT, Edit::Clear);
                    }
                    if !self.screen.manage_query.is_empty() {
                        self.screen.manage_query.clear();
                        cx.edit(
                            &Surface::new(Point::Settings, MANAGE_ID),
                            MANAGE_SEARCH,
                            Edit::Clear,
                        );
                    }
                }
            }
            Act::Remove(id) => {
                if remove_city(&mut self.cities, &id) {
                    self.user_edited = true;
                    if self.screen.renaming.as_deref() == Some(id.as_str()) {
                        self.screen.renaming = None;
                        self.screen.rename_draft.clear();
                    }
                    self.screen.error = None;
                    self.refresh(cx);
                }
            }
            Act::Focus(id) => {
                if focus_city(&mut self.cities, &id) {
                    self.user_edited = true;
                    self.screen.error = None;
                    self.refresh(cx);
                }
            }
            Act::Shift(id, up) => {
                shift_city(&mut self.cities, &id, up);
                self.user_edited = true;
                self.refresh(cx);
            }
            Act::Sort => {
                let Some(row) = cx.row().map(str::to_owned) else {
                    return;
                };
                let before = cx.value::<Option<String>>().flatten();
                place_city(&mut self.cities, &row, before.as_deref());
                self.user_edited = true;
                self.refresh(cx);
            }
            Act::Rename => {
                let Some(row) = cx.row().map(str::to_owned) else {
                    return;
                };
                let name: String = cx.value().unwrap_or_default();
                rename_city(&mut self.cities, &row, &name);
                self.user_edited = true;
                self.refresh(cx);
            }
            Act::StartRename(id) => {
                if let Some(city) = self.cities.iter().find(|city| city.id == id) {
                    self.screen.rename_draft = city.name.clone().unwrap_or_default();
                    self.screen.renaming = Some(id);
                }
            }
            Act::RenameDraft => {
                self.screen.rename_draft = cx.value().unwrap_or_default();
            }
            Act::CommitRename => {
                let draft: String = cx
                    .value()
                    .unwrap_or_else(|| self.screen.rename_draft.clone());
                if let Some(id) = self.screen.renaming.take() {
                    rename_city(&mut self.cities, &id, &draft);
                    self.user_edited = true;
                    self.screen.rename_draft.clear();
                    self.refresh(cx);
                }
            }
            Act::CancelRename => {
                self.screen.renaming = None;
                self.screen.rename_draft.clear();
            }
            Act::OpenCalendar => {
                let island = cx.service::<IslandV1>();
                let open = OpenIsland {
                    page: CALENDAR_PAGE.to_owned(),
                };
                cx.run(
                    async move { island.open(Caller::default(), open).await },
                    Act::CalendarOpened,
                );
            }
            Act::ClockNoop => {}
            Act::OpenSettings => {
                let island = cx.service::<IslandV1>();
                let open = OpenSettings {
                    plugin: String::new(),
                };
                cx.run(
                    async move { island.settings(Caller::default(), open).await },
                    Act::SettingsOpened,
                );
            }
            Act::Due(due) if due.id == TICK_TIMER_ID => {
                self.refresh(cx);
            }
            Act::Due(_) => {}
            Act::Clock(now) => {
                self.screen.local_offset_min = Some(now.utc_offset_minutes);
                self.refresh(cx);
            }
            Act::SyncedNow(Ok(now)) => {
                if now.unix_ms != 0 || now.utc_offset_minutes != 0 {
                    self.screen.local_offset_min = Some(now.utc_offset_minutes);
                    self.refresh(cx);
                }
            }
            Act::SyncedNow(Err(_)) => {}
            Act::Imported(Ok(Some(old))) if !self.imported => self.take_old(old, cx),
            Act::Imported(Ok(_)) => {}
            Act::Carried(Ok(())) => self.imported = true,
            Act::Carried(Err(_)) => {
                self.screen.error = Some(cx.t("error.legacyFailed").to_owned());
            }
            Act::Imported(Err(_)) => {
                self.screen.error = Some(cx.t("error.legacyFailed").to_owned());
            }
            Act::CalendarOpened(Ok(())) | Act::SettingsOpened(Ok(())) => {}
            Act::CalendarOpened(Err(failure)) => {
                self.screen.error = Some(cx.tf("error.calendarFailed", &[("why", &failure.message)]));
            }
            Act::SettingsOpened(Err(failure)) => {
                self.screen.error = Some(cx.tf("error.settingsFailed", &[("why", &failure.message)]));
            }
        }
    }
}

fuyu_plugin::export!(WorldClock);
