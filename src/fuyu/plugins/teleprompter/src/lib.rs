pub mod bar;
mod manage;
pub mod model;
pub mod page;
pub mod playback;
pub mod scripts_ui;
pub mod services;
pub mod store;

use fuyu_contracts_island::{CloseWindow, Hold, OpenWindow, Settings, Stay};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::TimedNow;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts};
use fuyu_system_base::timer::{After, Cancel, Due, retry_after};
use serde::{Deserialize, Serialize};

use crate::bar::BAR_ID;
use crate::model::{
    FONT_MAX, FONT_MIN, PrompterScript, PrompterSettings, SPEED_MAX, SPEED_MIN, ScriptTimeline, StoredScripts,
    active_script, build_timeline, step_font_size, step_speed,
};
use crate::playback::{Playback, StartResult};
use crate::services::{FsV1, IslandV1, LegacyV1, TimerV1};
use crate::store::{StartupOutcome, load_startup, save_scripts};

pub const PAGE_ID: &str = "main";
pub const WINDOW_ID: &str = "prompter";
pub const SETTINGS_ID: &str = "scripts";
pub const SCRIPTS_LIST: &str = "scripts";
pub const TITLE_INPUT: &str = "script-title";
pub const BODY_INPUT: &str = "script-body";

const TIMER_COUNTDOWN: &str = "countdown";
const TIMER_END: &str = "end";
const TIMER_RETRY: &str = "retry-load";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    SaveFailed(String),
    FileUnreadable,
    TooLarge,
    RecoveredBackup,
    CorruptEmpty,
    LegacyUnreadable,
}

#[derive(Clone, Debug, Default)]
pub struct ScriptEditor {
    pub editing_id: Option<String>,
    pub title: String,
    pub body: String,
    pub error: String,
}

#[derive(Clone, Debug)]
pub struct Rollback {
    pub scripts: Vec<PrompterScript>,
    pub active_id: Option<String>,
    pub sample: bool,
    pub playback: Playback,
    pub close_editor_on_ok: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Teleprompter {
    pub imported: bool,
    pub speed_override: Option<u32>,
    pub font_size_override: Option<u32>,
    pub last_setting_speed: Option<u32>,
    pub last_setting_font_size: Option<u32>,
    pub next_seq: u64,
    #[serde(skip)]
    pub scripts: Vec<PrompterScript>,
    #[serde(skip)]
    pub active_id: Option<String>,
    #[serde(skip)]
    pub sample: bool,
    #[serde(skip)]
    pub loaded: bool,
    #[serde(skip)]
    pub file_locked: bool,
    #[serde(skip)]
    pub load_failures: u32,
    #[serde(skip)]
    pub saving: bool,
    #[serde(skip)]
    pub playback: Playback,
    #[serde(skip)]
    pub window_open: bool,
    #[serde(skip)]
    pub managing: bool,
    #[serde(skip)]
    pub editor: Option<ScriptEditor>,
    #[serde(skip)]
    pub notice: Option<Notice>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    TogglePlay,
    Reset,
    NudgeLine(i8),
    StepSpeed(i8),
    StepFont(i8),
    SeekLine,
    SeekSlider,
    TimedNow,
    Select(String),
    SelectPicked,
    SelectRow,
    EditRow,
    MoveRow(i8),
    RemoveRow,
    Reorder,
    OpenScripts,
    CloseScripts,
    OpenSettings,
    PopIn,
    PopOut,
    StartAdd,
    StartAddFromEmpty,
    StartEdit(String),
    DraftTitle,
    DraftBody,
    SaveScript,
    CancelEdit,
    RestoreSample,
    RetryLoad,
    #[serde(skip)]
    Loaded(StartupOutcome),
    #[serde(skip)]
    Saved(Box<Rollback>, Result<(), Failure>),
    #[serde(skip)]
    Due(Due),
}

impl Teleprompter {
    pub fn effective_settings(&self, env: &Env) -> PrompterSettings {
        PrompterSettings::from_env(env, self.speed_override, self.font_size_override)
    }

    pub fn active_script(&self) -> Option<&PrompterScript> {
        active_script(&self.scripts, self.active_id.as_deref())
    }

    fn current_timeline(&self, env: &Env) -> ScriptTimeline {
        let settings = self.effective_settings(env);
        match self.active_script() {
            Some(script) => build_timeline(&script.body, &settings),
            None => ScriptTimeline::default(),
        }
    }

    fn stored_snapshot(&self) -> StoredScripts {
        StoredScripts {
            scripts: self.scripts.clone(),
            active_id: self.active_id.clone(),
            sample: self.sample,
        }
    }

    pub(crate) fn snapshot_for_rollback(&self, close_editor_on_ok: bool) -> Rollback {
        Rollback {
            scripts: self.scripts.clone(),
            active_id: self.active_id.clone(),
            sample: self.sample,
            playback: self.playback.clone(),
            close_editor_on_ok,
        }
    }

    pub(crate) fn persist(&mut self, rollback: Rollback, cx: &mut Cx<Act>) {
        self.saving = true;
        let stored = self.stored_snapshot();
        let fs = cx.service::<FsV1>();
        let timer = cx.service::<TimerV1>();
        cx.run(save_scripts(fs, timer, stored), move |res| Act::Saved(Box::new(rollback), res));
    }

    fn schedule_after(&self, id: &str, millis: u64, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerV1>();
        let req = After { id: id.to_owned(), millis: millis.max(1), notice: None };
        cx.send(async move { timer.after(Caller::default(), req).await });
    }

    fn cancel_timer(&self, id: &str, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerV1>();
        let req = Cancel { id: id.to_owned() };
        cx.send(async move { timer.cancel(Caller::default(), req).await.map(drop) });
    }

    fn set_island_hold(&self, active: bool, cx: &mut Cx<Act>) {
        let island = cx.service::<IslandV1>();
        let hold = Hold { page: PAGE_ID.to_owned(), held: active };
        let stay = Stay { on: active };
        cx.send(async move {
            let _ = island.hold(Caller::default(), hold).await;
            island.stay(Caller::default(), stay).await
        });
    }

    pub(crate) fn sync_bar(&self, cx: &mut Cx<Act>) {
        match bar::trail_of(self, cx) {
            Some(trail) => cx.trail(BAR_ID, &trail),
            None => cx.hide_trail(BAR_ID),
        }
    }

    fn begin_load(&mut self, cx: &mut Cx<Act>) {
        let fs = cx.service::<FsV1>();
        let legacy = cx.service::<LegacyV1>();
        let timer = cx.service::<TimerV1>();
        let now_ms = cx.now_ms();
        let zh = cx.locale().starts_with("zh");
        let imported = self.imported;
        cx.run(load_startup(fs, legacy, timer, now_ms, zh, imported), Act::Loaded);
    }

    fn on_loaded(&mut self, outcome: StartupOutcome, cx: &mut Cx<Act>) {
        self.loaded = true;
        match outcome {
            StartupOutcome::Existing(stored) => {
                self.file_locked = false;
                self.load_failures = 0;
                self.cancel_timer(TIMER_RETRY, cx);
                self.apply_loaded(stored);
                self.notice = None;
            }
            StartupOutcome::RecoveredBackup(stored) => {
                self.file_locked = false;
                self.load_failures = 0;
                self.cancel_timer(TIMER_RETRY, cx);
                self.apply_loaded(stored);
                self.notice = Some(Notice::RecoveredBackup);
            }
            StartupOutcome::CorruptEmpty => {
                self.file_locked = false;
                self.load_failures = 0;
                self.cancel_timer(TIMER_RETRY, cx);
                self.scripts.clear();
                self.active_id = None;
                self.sample = false;
                self.playback.reset();
                self.notice = Some(Notice::CorruptEmpty);
            }
            StartupOutcome::Unreadable(failure) => {
                self.file_locked = true;
                self.load_failures = self.load_failures.saturating_add(1);
                self.notice = Some(if failure.is(Failure::TOO_LARGE) {
                    Notice::TooLarge
                } else {
                    Notice::FileUnreadable
                });
                self.schedule_after(TIMER_RETRY, retry_after(self.load_failures), cx);
            }
            StartupOutcome::Imported { stored, mark_imported } => {
                self.file_locked = false;
                self.load_failures = 0;
                if mark_imported {
                    self.imported = true;
                }
                self.apply_loaded(stored);
                self.notice = None;
            }
            StartupOutcome::LegacyUnreadable => {
                self.file_locked = false;
                self.scripts.clear();
                self.active_id = None;
                self.sample = false;
                self.notice = Some(Notice::LegacyUnreadable);
            }
            StartupOutcome::FreshSample { stored, mark_imported } => {
                self.file_locked = false;
                self.load_failures = 0;
                if mark_imported {
                    self.imported = true;
                }
                self.apply_loaded(stored);
                self.notice = None;
            }
        }
        self.sync_bar(cx);
    }

    fn apply_loaded(&mut self, stored: StoredScripts) {
        self.scripts = stored.scripts;
        self.active_id = stored
            .active_id
            .filter(|id| self.scripts.iter().any(|item| item.id == *id))
            .or_else(|| self.scripts.first().map(|item| item.id.clone()));
        self.sample = stored.sample;
        self.playback.reset();
    }

    fn toggle_play(&mut self, cx: &mut Cx<Act>) {
        if self.active_script().is_none() {
            return;
        }
        let settings = self.effective_settings(cx);
        let timeline = self.current_timeline(cx);
        let now = cx.now_ms();
        if self.playback.playing {
            self.playback.pause(now, timeline.total_ms, settings.loop_playback);
            self.cancel_timer(TIMER_COUNTDOWN, cx);
            self.cancel_timer(TIMER_END, cx);
            self.set_island_hold(false, cx);
        } else {
            match self.playback.start(now, timeline.total_ms, settings.countdown_sec, settings.loop_playback) {
                StartResult::Countdown(delay) => {
                    self.cancel_timer(TIMER_END, cx);
                    self.schedule_after(TIMER_COUNTDOWN, delay, cx);
                }
                StartResult::Walking(remaining) => {
                    self.cancel_timer(TIMER_COUNTDOWN, cx);
                    self.schedule_after(TIMER_END, remaining, cx);
                }
                StartResult::Static => {
                    self.cancel_timer(TIMER_COUNTDOWN, cx);
                    self.cancel_timer(TIMER_END, cx);
                }
            }
            self.set_island_hold(true, cx);
        }
        self.sync_bar(cx);
    }

    pub(crate) fn reset_playback(&mut self, cx: &mut Cx<Act>) {
        self.playback.reset();
        self.cancel_timer(TIMER_COUNTDOWN, cx);
        self.cancel_timer(TIMER_END, cx);
        self.set_island_hold(false, cx);
        self.sync_bar(cx);
    }

    fn seek_to(&mut self, target_ms: u64, cx: &mut Cx<Act>) {
        if self.active_script().is_none() {
            return;
        }
        let settings = self.effective_settings(cx);
        let timeline = self.current_timeline(cx);
        let now = cx.now_ms();
        let next_timer = self.playback.seek(target_ms, now, timeline.total_ms, settings.loop_playback);
        if let Some(remaining) = next_timer {
            self.schedule_after(TIMER_END, remaining, cx);
        } else if !self.playback.playing {
            self.cancel_timer(TIMER_END, cx);
            self.set_island_hold(false, cx);
        }
        self.sync_bar(cx);
    }

    fn nudge_line(&mut self, delta: i8, cx: &mut Cx<Act>) {
        if self.active_script().is_none() {
            return;
        }
        let settings = self.effective_settings(cx);
        let timeline = self.current_timeline(cx);
        let target = self.playback.nudge_target(&timeline, cx.now_ms(), settings.loop_playback, delta);
        self.seek_to(target, cx);
    }

    fn step_speed_by(&mut self, dir: i8, cx: &mut Cx<Act>) {
        let before_settings = self.effective_settings(cx);
        let before_timeline = self.current_timeline(cx);
        let now = cx.now_ms();
        let prev_progress = self.playback.progress(now, before_timeline.total_ms, before_settings.loop_playback);

        let next = step_speed(before_settings.speed, dir);
        self.speed_override = Some(next);
        self.rescale_after_layout_change(prev_progress, cx);
    }

    fn step_font_by(&mut self, dir: i8, cx: &mut Cx<Act>) {
        let before_settings = self.effective_settings(cx);
        let before_timeline = self.current_timeline(cx);
        let now = cx.now_ms();
        let prev_progress = self.playback.progress(now, before_timeline.total_ms, before_settings.loop_playback);

        let next = step_font_size(before_settings.font_size, dir);
        self.font_size_override = Some(next);
        self.rescale_after_layout_change(prev_progress, cx);
    }

    fn rescale_after_layout_change(&mut self, prev_progress: f64, cx: &mut Cx<Act>) {
        let settings = self.effective_settings(cx);
        let timeline = self.current_timeline(cx);
        let now = cx.now_ms();
        let next_timer = self.playback.rescale(prev_progress, now, timeline.total_ms, settings.loop_playback);
        if let Some(remaining) = next_timer {
            self.schedule_after(TIMER_END, remaining, cx);
        } else if !self.playback.playing {
            self.cancel_timer(TIMER_END, cx);
            self.set_island_hold(false, cx);
        }
        self.sync_bar(cx);
    }

    fn handle_end(&mut self, cx: &mut Cx<Act>) {
        let settings = self.effective_settings(cx);
        let timeline = self.current_timeline(cx);
        let next = self.playback.reach_end(cx.now_ms(), timeline.total_ms, settings.loop_playback);
        if let Some(remaining) = next {
            self.schedule_after(TIMER_END, remaining, cx);
        } else {
            self.cancel_timer(TIMER_END, cx);
            self.set_island_hold(false, cx);
        }
        self.sync_bar(cx);
    }

    fn sync_setting_snapshot(&mut self, env: &Env) {
        let raw_speed: f64 = env.setting("speed");
        let cur_speed = if raw_speed > 0.0 {
            Some((raw_speed.round() as u32).clamp(SPEED_MIN, SPEED_MAX))
        } else {
            None
        };
        if cur_speed != self.last_setting_speed {
            if self.last_setting_speed.is_some() {
                self.speed_override = None;
            }
            self.last_setting_speed = cur_speed;
        }
        let raw_font: f64 = env.setting("fontSize");
        let cur_font = if raw_font > 0.0 {
            Some((raw_font.round() as u32).clamp(FONT_MIN, FONT_MAX))
        } else {
            None
        };
        if cur_font != self.last_setting_font_size {
            if self.last_setting_font_size.is_some() {
                self.font_size_override = None;
            }
            self.last_setting_font_size = cur_font;
        }
    }
}

impl Plugin for Teleprompter {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.sync_setting_snapshot(cx);
        cx.watch(TimerV1::due(), (), Act::Due);
        self.begin_load(cx);
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        page::view_for(self, surface, env)
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.point == Point::Window && surface.id == WINDOW_ID {
            self.window_open = visible;
            self.sync_bar(cx);
        } else if surface.point == Point::IslandPage && !visible && !self.file_locked {
            self.notice = None;
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        let before_settings = self.effective_settings(cx);
        let before_timeline = self.current_timeline(cx);
        let prev_progress = self.playback.progress(cx.now_ms(), before_timeline.total_ms, before_settings.loop_playback);
        self.sync_setting_snapshot(cx);
        self.rescale_after_layout_change(prev_progress, cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        match command {
            "open" => {
                self.managing = false;
            }
            "toggle" => self.toggle_play(cx),
            "reset" => self.reset_playback(cx),
            _ => {}
        }
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        self.cancel_timer(TIMER_COUNTDOWN, cx);
        self.cancel_timer(TIMER_END, cx);
        self.cancel_timer(TIMER_RETRY, cx);
        if self.playback.playing {
            self.set_island_hold(false, cx);
        }
        self.playback.reset();
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::TogglePlay => self.toggle_play(cx),
            Act::Reset => self.reset_playback(cx),
            Act::NudgeLine(delta) => self.nudge_line(delta, cx),
            Act::StepSpeed(dir) => self.step_speed_by(dir, cx),
            Act::StepFont(dir) => self.step_font_by(dir, cx),
            Act::SeekLine => {
                if let Some(ms) = cx.value::<u64>() {
                    self.seek_to(ms, cx);
                }
            }
            Act::SeekSlider => {
                if let Some(ms) = cx.value::<f64>().filter(|n| n.is_finite() && *n >= 0.0) {
                    self.seek_to(ms.round() as u64, cx);
                }
            }
            Act::TimedNow => {
                if matches!(cx.value::<TimedNow>(), Some(TimedNow::Over)) {
                    self.handle_end(cx);
                }
            }
            Act::Select(id) => self.select_script(&id, cx),
            Act::SelectPicked => {
                if let Some(id) = cx.value::<String>() {
                    self.select_script(&id, cx);
                }
            }
            Act::SelectRow => {
                if let Some(id) = cx.row().map(str::to_owned) {
                    self.select_script(&id, cx);
                }
            }
            Act::EditRow => {
                if let Some(id) = cx.row().map(str::to_owned) {
                    self.start_edit(&id, cx);
                }
            }
            Act::MoveRow(delta) => {
                if let Some(id) = cx.row().map(str::to_owned) {
                    self.move_script_by(&id, delta, cx);
                }
            }
            Act::RemoveRow => {
                if let Some(id) = cx.row().map(str::to_owned) {
                    self.remove_script(&id, cx);
                }
            }
            Act::Reorder => {
                if let Some(id) = cx.row().map(str::to_owned) {
                    let before = cx.value::<Option<String>>().flatten();
                    self.reorder_script(&id, before.as_deref(), cx);
                }
            }
            Act::OpenScripts => {
                self.managing = true;
            }
            Act::CloseScripts => {
                self.managing = false;
                self.editor = None;
            }
            Act::OpenSettings => {
                let island = cx.service::<IslandV1>();
                cx.send(async move { island.settings(Caller::default(), Settings { plugin: String::new() }).await });
            }
            Act::PopOut => {
                let island = cx.service::<IslandV1>();
                let window = OpenWindow { window: WINDOW_ID.to_owned(), at: None };
                cx.send(async move { island.open_window(Caller::default(), window).await });
            }
            Act::PopIn => {
                self.window_open = false;
                let island = cx.service::<IslandV1>();
                let req = CloseWindow { window: WINDOW_ID.to_owned() };
                cx.send(async move { island.close_window(Caller::default(), req).await });
                self.sync_bar(cx);
            }
            Act::StartAdd => self.start_add(false, cx),
            Act::StartAddFromEmpty => self.start_add(true, cx),
            Act::StartEdit(id) => self.start_edit(&id, cx),
            Act::DraftTitle => {
                if let Some(ed) = &mut self.editor {
                    ed.title = cx.value().unwrap_or_default();
                    ed.error.clear();
                }
            }
            Act::DraftBody => {
                if let Some(ed) = &mut self.editor {
                    ed.body = cx.value().unwrap_or_default();
                    ed.error.clear();
                }
            }
            Act::SaveScript => self.save_editor(cx),
            Act::CancelEdit => {
                self.editor = None;
            }
            Act::RestoreSample => self.restore_samples(cx),
            Act::RetryLoad => self.begin_load(cx),
            Act::Loaded(outcome) => self.on_loaded(outcome, cx),
            Act::Saved(rollback, result) => self.on_saved(*rollback, result, cx),
            Act::Due(due) => match due.id.as_str() {
                TIMER_COUNTDOWN => {
                    let timeline = self.current_timeline(cx);
                    if let Some(remaining) = self.playback.finish_countdown(cx.now_ms(), timeline.total_ms) {
                        self.schedule_after(TIMER_END, remaining, cx);
                    }
                    self.sync_bar(cx);
                }
                TIMER_END => self.handle_end(cx),
                TIMER_RETRY if self.file_locked => self.begin_load(cx),
                _ => {}
            },
        }
    }
}

fuyu_plugin::export!(Teleprompter);
