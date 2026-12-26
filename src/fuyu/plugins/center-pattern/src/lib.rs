pub mod config;
pub mod mood;
pub mod old;
pub mod pets;
pub mod sheet;
mod view;

use fuyu_contracts_agents::Session;
use fuyu_contracts_agents::agents::AgentsV1;
use fuyu_contracts_media::media::{MediaV1, Now as MediaNow};
use fuyu_contracts_plugins::commands::{CommandsV1, Plugin as InstalledPlugin};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts};
use fuyu_system_base::blob::{BlobV1, Id as BlobId};
use fuyu_system_base::timer::{At, Cancel, Due, Now as TimerNow, TimerV1};
use fuyu_system_data::fs::FsV1;
use fuyu_system_image::Source;
use fuyu_system_image::image::{Format, ImageV1, Made, Output, Resize, Run, Step};
use fuyu_system_legacy::LegacyV1;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{Choice, Config, DEFAULT_PET, Pattern, SIZE_DEFAULT, center_height, clamp_size};
use crate::mood::{
    CenterMood, ExtendedMood, MoodSignal, PRIORITY_FOCUS, PRIORITY_MUSIC, PetMood, SignalKind,
    activities_from_sessions, agent_signal, arbitrate, next_change_ms,
};
use crate::old::Old;
use crate::pets::{PetEntry, ScanResult};
use crate::sheet::frame_rect;

pub const CENTER: &str = "center";
pub const MANAGE: &str = "manage";
pub const PETS_LIST: &str = "pets";

const MOOD_TIMER: &str = "mood-change";
const AGENTS_PLUGIN: &str = "@fuyu/agents";
const MUSIC_PLUGIN: &str = "@fuyu/music";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ScanState {
    #[default]
    Idle,
    Scanning,
    Ready,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Rescanned(usize),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CachedFrame {
    pub pet_id: String,
    pub mood: PetMood,
    pub height: u32,
    pub blob_id: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PendingFrame {
    pub pet_id: String,
    pub mood: PetMood,
    pub height: u32,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CenterPattern {
    pub imported: bool,
    pub legacy_home: Option<String>,
    pub override_pattern: Option<Pattern>,
    pub override_pet: Option<String>,
    pub override_size: Option<u32>,
    pub override_night_doze: Option<bool>,
    last_setting_pattern: String,
    last_setting_pet: String,
    last_setting_size: u32,
    last_setting_night_doze: bool,
    settings_synced: bool,
    #[serde(skip)]
    pub sessions: Vec<Session>,
    #[serde(skip)]
    pub music_playing: bool,
    #[serde(skip)]
    pub timer_running: bool,
    #[serde(skip)]
    pub extra_signals: Vec<MoodSignal>,
    #[serde(skip)]
    pub utc_offset_min: i32,
    #[serde(skip)]
    pub pets: Vec<PetEntry>,
    #[serde(skip)]
    pub scan_state: ScanState,
    #[serde(skip)]
    pub cached_frame: Option<CachedFrame>,
    #[serde(skip)]
    pub pending_frame: Option<PendingFrame>,
    #[serde(skip)]
    pub broken_pet: Option<String>,
    #[serde(skip)]
    pub notice: Option<Notice>,
    #[serde(skip)]
    scan_turn: u64,
    #[serde(skip)]
    frame_turn: u64,
    #[serde(skip)]
    announce_rescan: bool,
    #[serde(skip)]
    scheduled_change: Option<u64>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Form,
    PickPet(String),
    Rescan,
    #[serde(skip)]
    AgentsState(Vec<Session>),
    #[serde(skip)]
    MediaState(MediaNow),
    #[serde(skip)]
    PluginsChanged,
    #[serde(skip)]
    PluginsListed(Result<Vec<InstalledPlugin>, Failure>),
    #[serde(skip)]
    PetsScanned(u64, ScanResult),
    #[serde(skip)]
    FrameReady(u64, String, PetMood, u32, Result<Made, Failure>),
    #[serde(skip)]
    Imported(Result<Option<Old>, Failure>),
    #[serde(skip)]
    Carried(Result<(), Failure>),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Clock(TimerNow),
}

fn setting_pattern(env: &Env) -> Pattern {
    match env.setting::<Value>("pattern") {
        Value::String(raw) => Pattern::parse(&raw),
        _ => Pattern::Eyes,
    }
}

fn setting_pet(env: &Env) -> String {
    match env.setting::<Value>("pet") {
        Value::String(raw) => raw.trim().to_owned(),
        _ => DEFAULT_PET.to_owned(),
    }
}

fn setting_size(env: &Env) -> u32 {
    match env.setting::<Value>("size") {
        Value::Number(number) => clamp_size(number.as_f64().unwrap_or(f64::NAN)),
        _ => SIZE_DEFAULT,
    }
}

fn setting_night_doze(env: &Env) -> bool {
    env.setting::<Value>("jellyfishNightDoze").as_bool().unwrap_or(false)
}

impl CenterPattern {
    pub fn config(&self, env: &Env) -> Config {
        Config {
            pattern: self.override_pattern.unwrap_or_else(|| setting_pattern(env)),
            pet: self.override_pet.clone().unwrap_or_else(|| setting_pet(env)),
            size: self.override_size.unwrap_or_else(|| setting_size(env)),
            night_doze: self.override_night_doze.unwrap_or_else(|| setting_night_doze(env)),
        }
    }

    pub fn extended_mood(&self, env: &Env) -> ExtendedMood {
        let now = env.now_ms();
        let config = self.config(env);
        let signals = self.all_signals(now);
        arbitrate(&signals, now, self.utc_offset_min, config.night_doze)
    }

    pub fn center_mood(&self, env: &Env) -> CenterMood {
        self.extended_mood(env).to_center()
    }

    pub fn is_pet_loading(&self, pet_id: &str) -> bool {
        if matches!(self.scan_state, ScanState::Idle | ScanState::Scanning) {
            return true;
        }
        let has_blob = self
            .cached_frame
            .as_ref()
            .is_some_and(|frame| frame.pet_id.eq_ignore_ascii_case(pet_id));
        if has_blob {
            return false;
        }
        self.pending_frame
            .as_ref()
            .is_some_and(|pending| pending.pet_id.eq_ignore_ascii_case(pet_id))
    }

    pub fn ready_blob(&self, pet_id: &str) -> Option<u64> {
        self.cached_frame
            .as_ref()
            .filter(|frame| frame.pet_id.eq_ignore_ascii_case(pet_id))
            .map(|frame| frame.blob_id)
    }

    pub fn is_pet_broken(&self, pet_id: &str) -> bool {
        self.broken_pet
            .as_deref()
            .is_some_and(|broken| broken.eq_ignore_ascii_case(pet_id))
    }

    fn all_signals(&self, now_ms: u64) -> Vec<MoodSignal> {
        let mut signals = self.extra_signals.clone();
        let activities = activities_from_sessions(&self.sessions);
        if let Some(agent) = agent_signal(&activities, now_ms) {
            signals.push(agent);
        }
        if self.timer_running {
            signals.push(MoodSignal {
                id: "builtin:timer".to_owned(),
                source: "timer".to_owned(),
                kind: SignalKind::Focus,
                mood: ExtendedMood::Focus,
                priority: Some(PRIORITY_FOCUS),
                updated_at: now_ms,
                expires_at: None,
            });
        }
        if self.music_playing {
            signals.push(MoodSignal {
                id: "builtin:music".to_owned(),
                source: "music".to_owned(),
                kind: SignalKind::Music,
                mood: ExtendedMood::Playing,
                priority: Some(PRIORITY_MUSIC),
                updated_at: now_ms,
                expires_at: None,
            });
        }
        signals
    }

    fn sync_manifest_settings(&mut self, env: &Env) {
        let pattern = setting_pattern(env).id().to_owned();
        let pet = setting_pet(env);
        let size = setting_size(env);
        let night_doze = setting_night_doze(env);
        if !self.settings_synced {
            self.last_setting_pattern = pattern;
            self.last_setting_pet = pet;
            self.last_setting_size = size;
            self.last_setting_night_doze = night_doze;
            self.settings_synced = true;
            return;
        }
        if pattern != self.last_setting_pattern {
            self.last_setting_pattern = pattern;
            self.override_pattern = None;
        }
        if pet != self.last_setting_pet {
            self.last_setting_pet = pet;
            self.override_pet = None;
        }
        if size != self.last_setting_size {
            self.last_setting_size = size;
            self.override_size = None;
        }
        if night_doze != self.last_setting_night_doze {
            self.last_setting_night_doze = night_doze;
            self.override_night_doze = None;
        }
    }

    fn release_blob(blob_id: u64, cx: &mut Cx<Act>) {
        let blob = cx.service::<BlobV1>();
        cx.send(async move { blob.release(Caller::default(), BlobId { id: blob_id }).await.map(drop) });
    }

    fn clear_frame(&mut self, cx: &mut Cx<Act>) {
        self.frame_turn += 1;
        self.pending_frame = None;
        self.broken_pet = None;
        if let Some(frame) = self.cached_frame.take() {
            Self::release_blob(frame.blob_id, cx);
        }
    }

    fn start_scan(&mut self, cx: &mut Cx<Act>, announce: bool) {
        self.scan_turn += 1;
        let turn = self.scan_turn;
        self.scan_state = ScanState::Scanning;
        self.broken_pet = None;
        self.announce_rescan = announce;
        if !announce {
            self.notice = None;
        }
        let fs = cx.service::<FsV1>();
        let timer = cx.service::<TimerV1>();
        let legacy_home = self.legacy_home.clone();
        let locale = cx.locale().to_owned();
        cx.run(
            pets::scan_roots_from_fs(fs, timer, legacy_home, locale),
            move |result| Act::PetsScanned(turn, result),
        );
    }

    fn ensure_pet_frame(&mut self, cx: &mut Cx<Act>) {
        let config = self.config(cx);
        let Choice::Pet(pet_id) = config.choice() else {
            self.clear_frame(cx);
            return;
        };
        if matches!(self.scan_state, ScanState::Idle | ScanState::Scanning) {
            return;
        }
        let Some(entry) = self
            .pets
            .iter()
            .find(|pet| pet.id == pet_id)
            .or_else(|| self.pets.iter().find(|pet| pet.id.eq_ignore_ascii_case(&pet_id)))
            .cloned()
        else {
            self.clear_frame(cx);
            return;
        };
        let mood = self.center_mood(cx).to_pet();
        let height = center_height(Pattern::Pet, config.size);
        let already_ready = self.cached_frame.as_ref().is_some_and(|frame| {
            frame.pet_id == entry.id && frame.mood == mood && frame.height == height
        });
        if already_ready {
            return;
        }
        let already_pending = self.pending_frame.as_ref().is_some_and(|pending| {
            pending.pet_id == entry.id && pending.mood == mood && pending.height == height
        });
        if already_pending {
            return;
        }
        if self.broken_pet.as_deref() == Some(entry.id.as_str()) {
            return;
        }
        if self.cached_frame.as_ref().is_some_and(|frame| frame.pet_id != entry.id)
            && let Some(old_frame) = self.cached_frame.take()
        {
            Self::release_blob(old_frame.blob_id, cx);
        }
        self.broken_pet = None;
        let Some(rect) = frame_rect(entry.width, entry.height, entry.rows, mood, 0) else {
            self.broken_pet = Some(entry.id);
            return;
        };
        self.frame_turn += 1;
        let turn = self.frame_turn;
        self.pending_frame = Some(PendingFrame {
            pet_id: entry.id.clone(),
            mood,
            height,
        });
        let image = cx.service::<ImageV1>();
        let request = Run {
            source: Source::Path(entry.sheet_path),
            steps: vec![
                Step::Crop(rect),
                Step::Resize(Resize {
                    width: None,
                    height: Some(height),
                    stretch: false,
                }),
            ],
            format: Some(Format::Png),
            quality: None,
            output: Output::Blob,
        };
        let pet_id = entry.id;
        cx.run(
            async move { image.run(Caller::default(), request).await },
            move |made| Act::FrameReady(turn, pet_id, mood, height, made),
        );
    }

    fn schedule_mood_change(&mut self, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        let config = self.config(cx);
        let activities = activities_from_sessions(&self.sessions);
        let signals = self.all_signals(now);
        let next = next_change_ms(&activities, &signals, now, self.utc_offset_min, config.night_doze);
        if next == self.scheduled_change {
            return;
        }
        self.scheduled_change = next;
        let timer = cx.service::<TimerV1>();
        match next {
            Some(at_ms) => {
                let at = At {
                    id: MOOD_TIMER.to_owned(),
                    at_ms: i64::try_from(at_ms).unwrap_or(i64::MAX),
                    notice: None,
                };
                cx.send(async move { timer.at(Caller::default(), at).await });
            }
            None => {
                let cancel = Cancel {
                    id: MOOD_TIMER.to_owned(),
                };
                cx.send(async move { timer.cancel(Caller::default(), cancel).await.map(drop) });
            }
        }
    }

    fn handle_form(&mut self, cx: &mut Cx<Act>) {
        let Some(row) = cx.row().map(str::to_owned) else {
            return;
        };
        let value = cx.value::<Value>();
        self.notice = None;
        match row.as_str() {
            "pattern" => {
                if let Some(raw) = value.as_ref().and_then(Value::as_str) {
                    self.override_pattern = Some(Pattern::parse(raw));
                }
            }
            "pet" => {
                if let Some(raw) = value.as_ref().and_then(Value::as_str) {
                    self.override_pet = Some(raw.trim().to_owned());
                    self.broken_pet = None;
                }
            }
            "size" => {
                if let Some(raw) = value.as_ref().and_then(Value::as_f64) {
                    self.override_size = Some(clamp_size(raw));
                }
            }
            "nightDoze" => {
                if let Some(on) = value.as_ref().and_then(Value::as_bool) {
                    self.override_night_doze = Some(on);
                }
            }
            "rescan" => {
                self.start_scan(cx, true);
            }
            _ => {}
        }
    }

    fn settle(&mut self, cx: &mut Cx<Act>) {
        self.schedule_mood_change(cx);
        self.ensure_pet_frame(cx);
    }

    fn take_old(&mut self, old: Old, cx: &mut Cx<Act>) {
        let new_home = old.home.filter(|home| !home.is_empty());
        let home_changed = new_home.is_some() && new_home != self.legacy_home;
        if let Some(home) = new_home {
            self.legacy_home = Some(home);
        }
        if old.settings.is_empty() {
            self.imported = true;
        } else {
            let legacy = cx.service::<LegacyV1>();
            cx.run(
                async move { legacy.adopt_settings(Caller::default(), old.settings).await.map(drop) },
                Act::Carried,
            );
        }
        if home_changed {
            self.start_scan(cx, false);
        }
    }
}

impl Plugin for CenterPattern {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        view::surface(self, surface, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        let diff_ms = i128::from(cx.local_ms()) - i128::from(cx.now_ms());
        self.utc_offset_min = (diff_ms / 60_000) as i32;
        self.sync_manifest_settings(cx);

        cx.watch(AgentsV1::sessions(), (), Act::AgentsState);
        cx.watch(MediaV1::now(), (), Act::MediaState);
        cx.watch(CommandsV1::changed(), (), |()| Act::PluginsChanged);
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(TimerV1::clock(), (), Act::Clock);

        if !self.imported {
            let work = old::fetch(cx.service::<LegacyV1>(), cx.service::<FsV1>());
            cx.run(work, Act::Imported);
        }

        self.start_scan(cx, false);
        self.settle(cx);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if visible {
            if surface.point == Point::Settings && self.scan_state == ScanState::Idle {
                self.start_scan(cx, false);
            }
            self.settle(cx);
        } else if surface.point == Point::Settings {
            self.notice = None;
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.broken_pet = None;
        self.sync_manifest_settings(cx);
        self.settle(cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "rescan" {
            self.start_scan(cx, true);
        }
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        self.clear_frame(cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Form => self.handle_form(cx),
            Act::PickPet(pet_id) => {
                self.notice = None;
                self.broken_pet = None;
                self.override_pattern = Some(Pattern::Pet);
                self.override_pet = Some(pet_id);
            }
            Act::Rescan => self.start_scan(cx, true),
            Act::AgentsState(sessions) => {
                self.sessions = sessions;
            }
            Act::MediaState(now) => {
                self.music_playing = now.player.as_ref().is_some_and(|player| player.playing);
            }
            Act::PluginsChanged => {
                let commands = cx.service::<CommandsV1>();
                cx.run(async move { commands.plugins(Caller::default(), ()).await }, Act::PluginsListed);
            }
            Act::PluginsListed(Ok(plugins)) => {
                let music_on = plugins.iter().any(|plugin| plugin.on && plugin.id == MUSIC_PLUGIN);
                let agents_on = plugins.iter().any(|plugin| plugin.on && plugin.id == AGENTS_PLUGIN);
                if !music_on {
                    self.music_playing = false;
                }
                if !agents_on {
                    self.sessions.clear();
                }
            }
            Act::PluginsListed(Err(_)) => {}
            Act::PetsScanned(turn, result) => {
                if turn != self.scan_turn {
                    return;
                }
                self.pets = result.pets;
                self.scan_state = match result.error {
                    Some(why) => ScanState::Failed(why),
                    None => ScanState::Ready,
                };
                if std::mem::take(&mut self.announce_rescan) {
                    self.notice = Some(Notice::Rescanned(self.pets.len()));
                }
            }
            Act::FrameReady(turn, pet_id, mood, height, result) => {
                if turn != self.frame_turn {
                    if let Ok(made) = result
                        && let Some(blob_id) = made.blob
                    {
                        Self::release_blob(blob_id, cx);
                    }
                    return;
                }
                self.pending_frame = None;
                match result {
                    Ok(made) if made.blob.is_some() => {
                        let blob_id = made.blob.unwrap_or_default();
                        if let Some(old_frame) = self.cached_frame.replace(CachedFrame {
                            pet_id,
                            mood,
                            height,
                            blob_id,
                        }) {
                            Self::release_blob(old_frame.blob_id, cx);
                        }
                        self.broken_pet = None;
                    }
                    Ok(_) | Err(_) => {
                        if let Some(old_frame) = self.cached_frame.take() {
                            Self::release_blob(old_frame.blob_id, cx);
                        }
                        self.broken_pet = Some(pet_id);
                    }
                }
            }
            Act::Imported(Ok(Some(old))) if !self.imported => self.take_old(old, cx),
            Act::Imported(Ok(_)) => {}
            Act::Imported(Err(failure)) => {
                eprintln!("could not import old center-pattern settings: {}", failure.code);
            }
            Act::Carried(Ok(())) => self.imported = true,
            Act::Carried(Err(failure)) => {
                eprintln!("could not carry old center-pattern settings: {}", failure.code);
            }
            Act::Due(due) => {
                if due.id == MOOD_TIMER {
                    self.scheduled_change = None;
                }
            }
            Act::Clock(now) => {
                self.utc_offset_min = now.utc_offset_minutes;
                self.scheduled_change = None;
            }
        }
        self.settle(cx);
    }
}

fuyu_plugin::export!(CenterPattern);
