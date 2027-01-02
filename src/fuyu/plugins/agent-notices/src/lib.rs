pub mod detect;
pub mod old;
pub mod packs;
pub mod settings;
pub mod sounds;
pub mod stack;
mod turn;
pub mod view;

use std::collections::BTreeSet;

use crate::turn::unseen_in;
use fuyu_contracts_agents::{Session, agents::AgentsV1, jump::Landed};
use fuyu_contracts_island::{IslandV1, Open as IslandOpen};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Banner, Tone};
use fuyu_plugin::{Closed, Cx, Env, Failure, Node, Plugin, Surface, Texts};
use fuyu_system_base::timer::{Due, Now, TimerV1};
use fuyu_system_data::fs::FsV1;
use fuyu_system_desktop::windows::WindowsV1;
use fuyu_system_sound::audio::{AudioV1, Play};
use serde::{Deserialize, Serialize};

use crate::detect::{
    Detected, Looks, WaitingReminders, clearly_in_front, remember_seen,
};
use crate::old::Migrated;
use crate::packs::{PackError, SoundPack};
use crate::settings::PreviewEvent;
use crate::sounds::{BUILTIN_PACK, IdleSessions, SoundEvent, SoundPrefs};
use crate::stack::{
    NoticeDwell, NoticeEntry, RecentNotice, add_notices, prune_notices, record_recent,
    remove_recent, trim_recent,
};
use crate::turn::set_or_cancel_timer;
use crate::view::{jump_message, view_surface};

pub const BANNER_SLOT: &str = "notice";
pub const DONE_SLOT: &str = "done";
pub const FAILED_SLOT: &str = "failed";
pub const TEST_BANNER_SLOT: &str = "test";
pub const RECENT_PAGE: &str = "recent";
pub const PREVIEW_PAGE: &str = "preview";
pub const SOUNDS_PAGE: &str = "sounds";

pub(crate) const TIMER_DWELL: &str = "dwell";
pub(crate) const TIMER_REMIND: &str = "remind";
pub(crate) const TIMER_IDLE: &str = "idle";
pub(crate) const TIMER_TEST: &str = "test";
pub(crate) const FRONT_CHECK_MS: u64 = 2_000;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentNotices {
    pub looks: Looks,
    pub reminders: WaitingReminders,
    pub idle: IdleSessions,
    pub seen: Vec<(String, u64)>,
    pub pack: String,
    pub migrated: bool,
    pub legacy_home: Option<String>,
    pub hidden_legacy_packs: BTreeSet<String>,
    #[serde(skip)]
    pub sessions: Vec<Session>,
    #[serde(skip)]
    pub loaded: bool,
    #[serde(skip)]
    pub agents_error: Option<String>,
    #[serde(skip)]
    pub stack: Vec<NoticeEntry>,
    #[serde(skip)]
    pub(crate) sought: String,
    #[serde(skip)]
    pub(crate) window: u64,
    #[serde(skip)]
    pub test_stack: Vec<NoticeEntry>,
    #[serde(deserialize_with = "fuyu_plugin::api::read_items")]
    pub recent: Vec<RecentNotice>,
    #[serde(skip)]
    pub viewing: Option<String>,
    #[serde(skip)]
    pub packs: Vec<SoundPack>,
    #[serde(skip)]
    pub preview_event: PreviewEvent,
    #[serde(skip)]
    pub preview_note: Option<(String, Tone)>,
    #[serde(skip)]
    pub pack_note: Option<(String, Tone)>,
    #[serde(skip)]
    pub jump_note: Option<(String, Tone)>,
    #[serde(skip)]
    pub confirm_remove: Option<String>,
    #[serde(skip)]
    pub(crate) boot_scan: bool,
    #[serde(skip)]
    pub(crate) order_seq: u64,
    #[serde(skip)]
    pub(crate) test_seq: u64,
    #[serde(skip)]
    pub(crate) shown_banner: Option<(&'static str, Banner)>,
    #[serde(skip)]
    pub(crate) shown_test_banner: Option<Banner>,
    #[serde(skip)]
    pub(crate) front_window: Option<u64>,
    #[serde(skip)]
    pub(crate) front_checked_ms: u64,
    #[serde(skip)]
    pub(crate) utc_offset_override: Option<i32>,
}

#[derive(Clone, Serialize, Deserialize)]
pub enum Act {
    Refresh,
    OpenNotice(String),
    DismissNotice(String),
    DismissAll,
    OpenPage,
    SelectRecent(String),
    BackToList,
    RecallRecent(String),
    RemoveRecent(String),
    ClearRecent,
    PickPreview,
    AuditionPreview,
    TryOnIsland,
    CloseTest,
    SoundForm,
    ConfirmRemovePack(String),
    CancelRemovePack,
    #[serde(skip)]
    SessionsChanged(Vec<Session>),
    #[serde(skip)]
    SessionsFetched(Result<Vec<Session>, Failure>),
    #[serde(skip)]
    Evaluated {
        sessions: Vec<Session>,
        front_ids: Vec<String>,
        boot: bool,
    },
    #[serde(skip)]
    FrontWindow(Option<u64>),
    #[serde(skip)]
    FrontChecked(Vec<String>),
    #[serde(skip)]
    InWindow(String, Option<u64>),
    #[serde(skip)]
    Jumped(Result<Landed, Failure>),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Clock(Now),
    #[serde(skip)]
    SoundReady {
        event: SoundEvent,
        gain: f32,
        path: String,
    },
    #[serde(skip)]
    PacksLoaded(Vec<SoundPack>),
    #[serde(skip)]
    PackImported(Result<SoundPack, PackError>),
    #[serde(skip)]
    PackRemoved {
        id: String,
        name: String,
        result: Result<(), String>,
    },
    #[serde(skip)]
    MigrationDone(Result<Migrated, Failure>),
}

impl Plugin for AgentNotices {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        view_surface(self, surface, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.ensure_pack_default();
        trim_recent(&mut self.recent, cx.setting("agentNoticeRecentBar"), cx.setting("agentNoticeRecentLimit"));
        self.boot_scan = true;
        cx.watch(AgentsV1::sessions(), (), Act::SessionsChanged);
        cx.watch(WindowsV1::front(), (), |win| {
            Act::FrontWindow(win.map(|w| w.id))
        });
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(TimerV1::clock(), (), Act::Clock);
        if !self.migrated {
            self.start_migration(cx);
        } else {
            self.reload_packs(cx);
        }
        self.fetch_sessions(cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        let recent_on: bool = cx.setting("agentNoticeRecentBar");
        let recent_lim: usize = cx.setting("agentNoticeRecentLimit");
        trim_recent(&mut self.recent, recent_on, recent_lim);
        let dwell = NoticeDwell::read(cx);
        let expired = prune_notices(
            &mut self.stack,
            &self.sessions,
            |s| unseen_in(&self.seen, s),
            cx.now_ms(),
            dwell.hover_max_ms,
        );
        if !expired.is_empty() {
            record_recent(&mut self.recent, &expired, recent_on, recent_lim, cx.now_ms());
        }
        self.sync_banners_and_timers(cx);
    }

    fn banner_closed(&mut self, id: &str, why: Closed, cx: &mut Cx<Act>) {
        if id == TEST_BANNER_SLOT {
            self.test_stack.clear();
            self.shown_test_banner = None;
            set_or_cancel_timer(TIMER_TEST, None, cx);
            return;
        }
        if self.shown_banner.as_ref().is_none_or(|(slot, _)| *slot != id) {
            return;
        }
        self.shown_banner = None;
        if matches!(
            why,
            Closed::Dismissed | Closed::Expired | Closed::HandedBack
        ) && !self.stack.is_empty()
        {
            let top = self.stack.remove(0);
            let recent_on: bool = cx.setting("agentNoticeRecentBar");
            let recent_lim: usize = cx.setting("agentNoticeRecentLimit");
            record_recent(&mut self.recent, &[top], recent_on, recent_lim, cx.now_ms());
        }
        self.sync_banners_and_timers(cx);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if !visible {
            return;
        }
        if surface.id == SOUNDS_PAGE {
            self.reload_packs(cx);
        } else if surface.id == RECENT_PAGE && !self.loaded {
            self.fetch_sessions(cx);
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        match command {
            "dismiss" => {
                if !self.test_stack.is_empty() {
                    self.test_stack.clear();
                    self.sync_banners_and_timers(cx);
                } else if let Some(key) = self.stack.first().map(|e| e.key.clone()) {
                    self.dismiss_one(&key, true, cx);
                }
            }
            "recent" => {
                let island = cx.service::<IslandV1>();
                cx.send(async move {
                    island
                        .open(
                            Caller::default(),
                            IslandOpen::new().with_page(RECENT_PAGE.to_owned()),
                        )
                        .await
                });
            }
            _ => {}
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Refresh => self.fetch_sessions(cx),
            Act::OpenNotice(key) => {
                self.dismiss_one(&key, false, cx);
                self.jump_to_key(&key, cx);
            }
            Act::DismissNotice(key) => self.dismiss_one(&key, true, cx),
            Act::DismissAll => self.dismiss_all(true, cx),
            Act::OpenPage => {
                let island = cx.service::<IslandV1>();
                cx.send(async move {
                    island
                        .open(
                            Caller::default(),
                            IslandOpen::new().with_page(RECENT_PAGE.to_owned()),
                        )
                        .await
                });
            }
            Act::SelectRecent(key) => self.viewing = Some(key),
            Act::BackToList => self.viewing = None,
            Act::RecallRecent(key) => {
                if let Some(pos) = self.recent.iter().position(|item| item.key == key) {
                    let recalled = self.recent.remove(pos);
                    if self.viewing.as_deref() == Some(key.as_str()) {
                        self.viewing = None;
                    }
                    let dwell = NoticeDwell::read(cx);
                    let now_ms = cx.now_ms();
                    let detected = Detected {
                        key: recalled.key.clone(),
                        kind: recalled.kind,
                        waiting: recalled.waiting,
                        session: recalled.session,
                        reminded_ms: None,
                    };
                    add_notices(
                        &mut self.stack,
                        vec![detected],
                        &dwell,
                        now_ms,
                        false,
                        &mut self.order_seq,
                    );
                    if let Some(added) = self.stack.iter_mut().find(|e| e.key == recalled.key) {
                        added.recalled = true;
                    }
                    self.jump_to_key(&recalled.key, cx);
                    self.sync_banners_and_timers(cx);
                }
            }
            Act::RemoveRecent(key) => {
                remove_recent(&mut self.recent, &key);
                if self.viewing.as_deref() == Some(key.as_str()) {
                    self.viewing = None;
                }
            }
            Act::ClearRecent => {
                self.recent.clear();
                self.viewing = None;
            }
            Act::PickPreview => {
                if let Some(picked) = cx
                    .value::<Vec<String>>()
                    .and_then(|ids| ids.first().and_then(|id| PreviewEvent::parse(id)))
                {
                    self.preview_event = picked;
                    self.preview_note = None;
                }
            }
            Act::AuditionPreview => {
                let prefs = SoundPrefs::read(cx);
                let gain = if prefs.volume == 0 { 0.7 } else { prefs.gain() };
                self.play_sound(self.preview_event.sound(), gain, cx);
            }
            Act::TryOnIsland => self.try_on_island(cx),
            Act::CloseTest => {
                self.test_stack.clear();
                self.sync_banners_and_timers(cx);
            }
            Act::SoundForm => self.handle_sound_form(cx),
            Act::ConfirmRemovePack(id) => {
                self.confirm_remove = None;
                let Some(pack) = self.packs.iter().find(|p| p.id == id).cloned() else {
                    return;
                };
                let name = pack.display_name(cx.locale()).to_owned();
                if pack.legacy {
                    self.hidden_legacy_packs.insert(id.clone());
                    self.packs.retain(|p| p.id != id);
                    if self.pack == id {
                        self.pack = BUILTIN_PACK.to_owned();
                    }
                    self.pack_note =
                        Some((cx.tf("sounds.removed", &[("name", &name)]), Tone::Good));
                } else {
                    let fs = cx.service::<FsV1>();
                    let data_dir = cx.data_dir().to_owned();
                    let rm_id = id.clone();
                    cx.run(
                        packs::remove_own_pack(fs, data_dir, rm_id),
                        move |result| Act::PackRemoved { id, name, result },
                    );
                }
            }
            Act::CancelRemovePack => self.confirm_remove = None,
            Act::SessionsChanged(sessions) => self.receive_sessions(sessions, cx),
            Act::SessionsFetched(Ok(sessions)) => self.receive_sessions(sessions, cx),
            Act::SessionsFetched(Err(failure)) => {
                self.loaded = true;
                self.agents_error = Some(failure.message);
            }
            Act::Evaluated {
                sessions,
                front_ids,
                boot,
            } => self.evaluate(sessions, front_ids, boot, cx),
            Act::FrontWindow(window) => self.check_front_on_window_change(window, cx),
            Act::FrontChecked(raw_front) => {
                self.front_checked_ms = cx.now_ms();
                let front_ids = clearly_in_front(&raw_front, &self.sessions);
                if front_ids.is_empty() {
                    return;
                }
                for session in self
                    .sessions
                    .iter()
                    .filter(|s| s.listed && front_ids.contains(&s.id))
                    .cloned()
                    .collect::<Vec<_>>()
                {
                    self.mark_seen_session(&session);
                }
                let dwell = NoticeDwell::read(cx);
                let _ = prune_notices(
                    &mut self.stack,
                    &self.sessions,
                    |s| unseen_in(&self.seen, s),
                    cx.now_ms(),
                    dwell.hover_max_ms,
                );
                self.sync_banners_and_timers(cx);
            }
            Act::InWindow(key, window) => {
                if self.sought == key && let Some(window) = window {
                    self.window = window;
                    self.sync_banners_and_timers(cx);
                }
            }
            Act::Jumped(Ok(landed)) => self.jump_note = jump_message(&landed, cx),
            Act::Jumped(Err(failure)) => self.jump_note = Some((failure.message, Tone::Danger)),
            Act::Due(due) => self.handle_due(&due.id, cx),
            Act::Clock(now) => {
                self.utc_offset_override = Some(now.utc_offset_minutes);
            }
            Act::SoundReady { event, gain, path } => {
                let audio = cx.service::<AudioV1>();
                let play = Play::new(format!("agent-{}", event.name()), path).with_volume(gain).with_looping(false);
                cx.send(async move { audio.play(Caller::default(), play).await });
            }
            Act::PacksLoaded(packs) => self.packs = packs,
            Act::PackImported(Ok(pack)) => {
                let count = pack.sounds.len();
                let name = pack.display_name(cx.locale()).to_owned();
                self.pack = pack.id.clone();
                self.packs.retain(|p| p.id != pack.id);
                self.packs.push(pack);
                self.packs
                    .sort_by_key(|pack| pack.name.to_lowercase());
                self.pack_note = Some((
                    cx.tf("sounds.imported", &[("name", &name), ("count", &count)]),
                    Tone::Good,
                ));
            }
            Act::PackImported(Err(err)) => {
                let msg = match err {
                    PackError::NoSounds => cx.t("sounds.errNoSounds").to_owned(),
                    PackError::SizeOrEmpty(name) => {
                        cx.tf("sounds.errTooLarge", &[("name", &name)])
                    }
                    PackError::UnsupportedFormat(name) => {
                        cx.tf("sounds.errFormat", &[("name", &name)])
                    }
                    PackError::Io(why) => cx.tf("sounds.errIo", &[("why", &why)]),
                };
                self.pack_note = Some((msg, Tone::Danger));
            }
            Act::PackRemoved { id, name, result } => match result {
                Ok(()) => {
                    self.packs.retain(|p| p.id != id);
                    if self.pack == id {
                        self.pack = BUILTIN_PACK.to_owned();
                    }
                    self.pack_note =
                        Some((cx.tf("sounds.removed", &[("name", &name)]), Tone::Good));
                }
                Err(why) => {
                    self.pack_note = Some((cx.tf("sounds.errIo", &[("why", &why)]), Tone::Danger));
                }
            },
            Act::MigrationDone(Ok(done)) => {
                for (key, token) in done.seen {
                    remember_seen(&mut self.seen, key, token);
                }
                if let Some(pack) = done.pack
                    && self.pack == BUILTIN_PACK
                {
                    self.pack = pack;
                }
                if let Some(home) = done.legacy_home {
                    self.legacy_home = Some(home);
                }
                for pack in done.legacy_packs {
                    if !self.packs.iter().any(|p| p.id == pack.id) {
                        self.packs.push(pack);
                    }
                }
                self.packs
                    .sort_by_key(|pack| pack.name.to_lowercase());
                if done.complete {
                    self.migrated = true;
                }
                self.reload_packs(cx);
            }
            Act::MigrationDone(Err(_)) => {
                self.reload_packs(cx);
            }
        }
    }
}

fuyu_plugin::export!(AgentNotices);
