mod actions;
pub mod drives;
pub mod model;
pub mod old;
pub mod ops;
pub mod page;
pub mod paths;
pub mod prompts;
mod scan;
pub mod services;

use std::sync::atomic::Ordering;

use fuyu_contracts_clipboard::shelf::Added;
use fuyu_contracts_island::Settings as IslandSettings;
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Closed, Cx, Env, Failure, Node, Plugin, Row, Surface, Texts, Watch};
use fuyu_system_base::timer::Due;
use serde::{Deserialize, Serialize};

use crate::drives::EjectOutcome;
use crate::model::{
    Breadcrumb, BusyState, ClipboardItem, Config, ExternalDrive, Notice, OpError, PendingDelete, PromptAnswer,
    StorageEntry,
};
use crate::ops::DirectoryView;
use crate::page::{BANNER_ID, LIST_ID, PAGE_ID};
use crate::paths::{base_name, find_owning_drive, is_inside_root, is_same_path, is_windows, normalize_path, parent_dir};
use crate::prompts::PromptTracker;
use crate::services::{FsV1, IslandV1, LegacyV1, TimerV1};

pub const SETTLE_TIMER: &str = "settle";
pub const IDLE_STOP_TIMER: &str = "idle-stop";
pub const RETRY_TIMER: &str = "retry-scan";
pub const PROMPT_TIMEOUT_TIMER: &str = "prompt-timeout";
pub const SNOOZE_PREFIX: &str = "snooze:";

pub const SETTLE_MS: u64 = 2_000;
pub const IDLE_STOP_MS: u64 = 15_000;
pub const RETRY_MS: u64 = 8_000;
pub const MAX_RETRIES: u32 = 3;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ExternalStorage {
    pub legacy_imported: bool,
    #[serde(skip)]
    pub config: Config,
    #[serde(skip)]
    pub system: String,
    #[serde(skip)]
    pub drives: Vec<ExternalDrive>,
    #[serde(skip)]
    pub active_drive_id: String,
    #[serde(skip)]
    pub current_path: String,
    #[serde(skip)]
    pub can_go_up: bool,
    #[serde(skip)]
    pub breadcrumbs: Vec<Breadcrumb>,
    #[serde(skip)]
    pub entries: Vec<StorageEntry>,
    #[serde(skip)]
    pub safe_for_drag: bool,
    #[serde(skip)]
    pub clipboard: Option<ClipboardItem>,
    #[serde(skip)]
    pub pending_delete: Option<PendingDelete>,
    #[serde(skip)]
    pub busy: Option<BusyState>,
    #[serde(skip)]
    pub ejecting_drive_id: Option<String>,
    #[serde(skip)]
    pub notice: Option<Notice>,
    #[serde(skip)]
    pub initialized: bool,
    #[serde(skip)]
    pub scanning: bool,
    #[serde(skip)]
    pub scan_again: bool,
    #[serde(skip)]
    pub scan_failed: bool,
    #[serde(skip)]
    pub retries: u32,
    #[serde(skip)]
    pub visible: bool,
    #[serde(skip)]
    pub watching: bool,
    #[serde(skip)]
    pub idle_stop_armed: bool,
    #[serde(skip)]
    pub drive_watch: Option<Watch>,
    #[serde(skip)]
    pub remembered: bool,
    #[serde(skip)]
    pub(crate) late_snoozes: Vec<String>,
    #[serde(skip)]
    pub prompts: PromptTracker,
    #[serde(skip)]
    pub(crate) dir_gen: u64,
    #[serde(skip)]
    pub(crate) op_gen: u64,
}

#[derive(Serialize, Deserialize)]
struct Kept {
    prompts: PromptTracker,
    drive: String,
    path: String,
    clipboard: Option<ClipboardItem>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Refresh,
    OpenSettings,
    SelectDrive,
    Navigate(String),
    GoUp,
    Activate(String),
    OpenEntry,
    RevealEntry,
    SendToShelf,
    Rename,
    CutEntry,
    ClearClipboard,
    Paste,
    DeleteEntry,
    ConfirmDelete,
    CancelDelete,
    StopOp,
    Eject(String),
    PromptAnswer {
        drive_id: String,
        answer: PromptAnswer,
    },
    #[serde(skip)]
    Scanned(Option<Vec<ExternalDrive>>),
    #[serde(skip)]
    DirLoaded {
        seq: u64,
        drive_id: String,
        view: DirectoryView,
    },
    #[serde(skip)]
    Opened(Result<(), Failure>),
    #[serde(skip)]
    Revealed(Result<(), Failure>),
    #[serde(skip)]
    ShelfAdded {
        name: String,
        result: Result<Added, Failure>,
    },
    #[serde(skip)]
    Renamed {
        seq: u64,
        result: Result<String, OpError>,
    },
    #[serde(skip)]
    Moved {
        seq: u64,
        clip: ClipboardItem,
        result: Result<String, OpError>,
    },
    #[serde(skip)]
    Deleted {
        seq: u64,
        path: String,
        name: String,
        result: Result<(), OpError>,
    },
    #[serde(skip)]
    Ejected {
        drive_id: String,
        name: String,
        outcome: EjectOutcome,
    },
    #[serde(skip)]
    LegacyDone(Result<Vec<String>, Failure>),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    DrivesChanged,
}

impl ExternalStorage {
    pub fn windows(&self) -> bool {
        is_windows(&self.system)
    }

    pub fn is_mac(&self) -> bool {
        self.system.eq_ignore_ascii_case("macos") || self.system.eq_ignore_ascii_case("darwin")
    }

    pub fn is_locked(&self) -> bool {
        self.busy.is_some() || self.ejecting_drive_id.is_some()
    }

    pub fn active_drive(&self) -> Option<&ExternalDrive> {
        self.drives
            .iter()
            .find(|drive| drive.id == self.active_drive_id)
            .or_else(|| self.drives.first())
    }
}

impl Plugin for ExternalStorage {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        page::view(self, env)
    }

    fn rows(&self, _surface: &Surface, list: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
        if list == LIST_ID {
            page::rows(self, env, from, to)
        } else {
            Vec::new()
        }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.system = cx.system().to_owned();
        self.config = Config::from_cx(cx);
        cx.watch(TimerV1::due(), (), Act::Due);
        if !self.legacy_imported {
            let legacy = cx.service::<LegacyV1>();
            let fs = cx.service::<FsV1>();
            cx.run(old::import_old_settings(legacy, fs), Act::LegacyDone);
        }
        if !self.config.show_on_bar {
            self.sync_trail(cx);
        }
        self.sync_monitor(cx);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.id != PAGE_ID {
            return;
        }
        self.visible = visible;
        self.sync_monitor(cx);
        if visible {
            if self.initialized {
                self.reload_current_dir(cx);
            }
            if !self.scanning {
                self.request_scan(cx);
            }
        } else {
            self.pending_delete = None;
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        let prev = self.config;
        self.config = Config::from_cx(cx);
        if !self.config.prompt_on_insert && self.prompts.clear_pending_when_disabled() {
            self.hide_prompt(cx);
        }
        self.sync_trail(cx);
        self.sync_monitor(cx);
        if prev.show_hidden != self.config.show_hidden || prev.sort_by != self.config.sort_by {
            self.reload_current_dir(cx);
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        match command {
            "open" => {
                if !self.initialized {
                    self.request_scan(cx);
                }
            }
            "refresh" => {
                self.notice = None;
                self.request_scan(cx);
            }
            _ => {}
        }
    }

    fn banner_closed(&mut self, id: &str, why: Closed, cx: &mut Cx<Act>) {
        if id != BANNER_ID {
            return;
        }
        if matches!(why, Closed::Expired | Closed::Dismissed | Closed::HandedBack) {
            self.cancel_timer(PROMPT_TIMEOUT_TIMER, cx);
            let (_, next) = self.prompts.expire_current(None, cx.now_ms());
            if let Some(prompt) = &next {
                self.show_prompt(prompt, cx);
            }
        }
    }

    fn stop(&mut self, _cx: &mut Cx<Act>) {
        if let Some(busy) = &self.busy {
            busy.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn in_memory(&self) -> Option<serde_json::Value> {
        if !self.initialized && !self.remembered {
            return None;
        }
        let kept = Kept {
            prompts: self.prompts.clone(),
            drive: self.active_drive_id.clone(),
            path: self.current_path.clone(),
            clipboard: self.clipboard.clone(),
        };
        serde_json::to_value(kept).ok()
    }

    fn bring_back(&mut self, kept: serde_json::Value) {
        let Ok(kept) = serde_json::from_value::<Kept>(kept) else {
            return;
        };
        self.prompts = kept.prompts;
        self.active_drive_id = kept.drive;
        self.current_path = kept.path;
        self.clipboard = kept.clipboard;
        self.remembered = true;
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Refresh => {
                if !self.is_locked() {
                    self.notice = None;
                    self.request_scan(cx);
                }
            }
            Act::OpenSettings => {
                let island = cx.service::<IslandV1>();
                cx.send(async move {
                    island
                        .settings(Caller::default(), IslandSettings { plugin: String::new() })
                        .await
                });
            }
            Act::SelectDrive => {
                let Some(id) = cx.value::<String>() else {
                    return;
                };
                if let Some(drive) = self.drives.iter().find(|d| d.id == id).cloned() {
                    self.active_drive_id = drive.id;
                    self.current_path = drive.root;
                    self.pending_delete = None;
                    self.notice = None;
                    self.reload_current_dir(cx);
                }
            }
            Act::Navigate(path) => {
                if let Some(drive) = find_owning_drive(&path, &self.drives, self.windows()).cloned() {
                    self.active_drive_id = drive.id;
                    self.current_path = normalize_path(&path, self.windows());
                    self.pending_delete = None;
                    self.notice = None;
                    self.reload_current_dir(cx);
                }
            }
            Act::GoUp => {
                if !self.can_go_up || self.is_locked() {
                    return;
                }
                let windows = self.windows();
                let Some(drive) = self.active_drive().cloned() else {
                    return;
                };
                let next = parent_dir(&self.current_path, windows)
                    .filter(|parent| is_inside_root(parent, &drive.root, windows))
                    .unwrap_or_else(|| normalize_path(&drive.root, windows));
                self.current_path = next;
                self.pending_delete = None;
                self.notice = None;
                self.reload_current_dir(cx);
            }
            Act::Activate(path) => {
                let windows = self.windows();
                let is_dir = self
                    .entries
                    .iter()
                    .find(|entry| is_same_path(&entry.path, &path, windows))
                    .is_some_and(|entry| entry.is_dir);
                if is_dir {
                    self.current_path = normalize_path(&path, windows);
                    self.pending_delete = None;
                    self.notice = None;
                    self.reload_current_dir(cx);
                } else {
                    self.start_open(path, cx);
                }
            }
            Act::OpenEntry => {
                if let Some(path) = self.selected_row_path(cx) {
                    self.start_open(path, cx);
                }
            }
            Act::RevealEntry => {
                if let Some(path) = self.selected_row_path(cx) {
                    self.start_reveal(path, cx);
                }
            }
            Act::SendToShelf => {
                if let Some(path) = self.selected_row_path(cx) {
                    self.start_send_to_shelf(path, cx);
                }
            }
            Act::Rename => {
                let Some(path) = cx.row().map(str::to_owned) else {
                    return;
                };
                let Some(new_name) = cx.value::<String>() else {
                    return;
                };
                self.start_rename(path, new_name, cx);
            }
            Act::CutEntry => self.start_cut(cx),
            Act::ClearClipboard => {
                self.clipboard = None;
                self.notice = None;
            }
            Act::Paste => self.start_paste(cx),
            Act::DeleteEntry => {
                if let Some(path) = self.selected_row_path(cx) {
                    self.request_delete(path, cx);
                }
            }
            Act::ConfirmDelete => {
                if let Some(target) = self.pending_delete.clone() {
                    self.execute_delete(target, cx);
                }
            }
            Act::CancelDelete => {
                self.pending_delete = None;
            }
            Act::StopOp => {
                if let Some(busy) = &self.busy {
                    busy.cancel.store(true, Ordering::Relaxed);
                }
            }
            Act::Eject(drive_id) => self.start_eject(drive_id, cx),
            Act::PromptAnswer { drive_id, answer } => self.handle_prompt_answer(drive_id, answer, cx),
            Act::Scanned(found) => self.on_scanned(found, cx),
            Act::DirLoaded { seq, drive_id, view } => {
                if seq != self.dir_gen || drive_id != self.active_drive_id {
                    return;
                }
                if let Some(failed) = view.fell_back_from {
                    self.notice = Some(Notice::CannotRead(failed));
                } else if view.truncated {
                    self.notice = Some(Notice::ListTruncated);
                }
                self.entries = view.entries;
                self.current_path = view.current_path;
                self.can_go_up = view.can_go_up;
                self.breadcrumbs = view.breadcrumbs;
                self.safe_for_drag = view.safe_for_drag;
                cx.rows_changed(&Surface::page(PAGE_ID), LIST_ID);
            }
            Act::Opened(result) => {
                if let Err(failure) = result {
                    self.notice = Some(if failure.code == Failure::BAD_PARAMS {
                        Notice::ProgramRefused
                    } else {
                        Notice::Error(OpError::Other(failure.message))
                    });
                }
            }
            Act::Revealed(result) => {
                if let Err(failure) = result {
                    self.notice = Some(if failure.code == Failure::NOT_FOUND {
                        Notice::Error(OpError::NotFound)
                    } else {
                        Notice::Error(OpError::Other(failure.message))
                    });
                }
            }
            Act::ShelfAdded { name, result } => match result {
                Ok(_) => self.notice = Some(Notice::SentToShelf(name)),
                Err(failure) if failure.code == Failure::NOT_READY => {
                    self.notice = Some(Notice::ShelfUnavailable);
                }
                Err(failure) => {
                    self.notice = Some(Notice::Error(OpError::Other(failure.message)));
                }
            },
            Act::Renamed { seq, result } => {
                if seq == self.op_gen {
                    self.busy = None;
                }
                match result {
                    Ok(next_path) => {
                        self.notice = Some(Notice::Renamed(base_name(&next_path).to_owned()));
                        self.reload_current_dir(cx);
                    }
                    Err(OpError::DriveChanged) => {
                        self.notice = Some(Notice::Error(OpError::DriveChanged));
                        self.request_scan(cx);
                    }
                    Err(err) => self.notice = Some(Notice::Error(err)),
                }
            }
            Act::Moved { seq, clip, result } => {
                if seq == self.op_gen {
                    self.busy = None;
                }
                match result {
                    Ok(dest_path) => {
                        if self.clipboard.as_ref() == Some(&clip) {
                            self.clipboard = None;
                        }
                        self.notice = Some(Notice::Moved(base_name(&dest_path).to_owned()));
                        self.request_scan(cx);
                    }
                    Err(OpError::DriveChanged) => {
                        self.notice = Some(Notice::Error(OpError::DriveChanged));
                        self.request_scan(cx);
                    }
                    Err(err) => {
                        self.notice = Some(Notice::Error(err));
                        self.reload_current_dir(cx);
                    }
                }
            }
            Act::Deleted { seq, path, name, result } => {
                if seq == self.op_gen {
                    self.busy = None;
                }
                match result {
                    Ok(()) => {
                        let windows = self.windows();
                        if self
                            .clipboard
                            .as_ref()
                            .is_some_and(|clip| is_same_path(&clip.path, &path, windows))
                        {
                            self.clipboard = None;
                        }
                        self.notice = Some(Notice::Deleted(name));
                        self.request_scan(cx);
                    }
                    Err(OpError::Cancelled) => {
                        self.notice = Some(Notice::Stopped);
                        self.reload_current_dir(cx);
                    }
                    Err(OpError::DriveChanged) => {
                        self.notice = Some(Notice::Error(OpError::DriveChanged));
                        self.request_scan(cx);
                    }
                    Err(err) => {
                        self.notice = Some(Notice::Error(err));
                        self.reload_current_dir(cx);
                    }
                }
            }
            Act::Ejected { drive_id, name, outcome } => {
                if self.ejecting_drive_id.as_deref() == Some(drive_id.as_str()) {
                    self.ejecting_drive_id = None;
                }
                match outcome {
                    EjectOutcome::Ok => {
                        self.notice = Some(Notice::Ejected(name));
                        self.request_scan(cx);
                    }
                    EjectOutcome::Busy => self.notice = Some(Notice::EjectBusy(name)),
                    EjectOutcome::Failed => self.notice = Some(Notice::EjectFailed(name)),
                }
            }
            Act::LegacyDone(result) => {
                if result.is_ok() {
                    self.legacy_imported = true;
                }
            }
            Act::Due(due) => self.handle_due(due, cx),
            Act::DrivesChanged => {
                if self.watching {
                    self.request_scan(cx);
                    self.schedule_after(SETTLE_TIMER, SETTLE_MS, cx);
                }
            }
        }
    }
}

fuyu_plugin::export!(ExternalStorage);
