mod address;
mod guard;
pub mod io;
pub mod kept;
pub mod model;
pub mod page;
pub mod profile;
pub mod profile_plan;
pub mod scrub;
pub mod security;
pub mod services;
pub mod settings_backup;
pub mod snapshots;

use std::collections::{BTreeMap, BTreeSet};

use fuyu_plugin::api::{Caller, Closed};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::io::{EnvironmentSnapshot, ExportOutcome, ExportRequest, LoadedFile};
use crate::model::{
    BackupKind, BackupRecord, Period, RETRY_TIMER, SCHEDULE_TIMER, TabId, next_run_utc_ms, prune_scheduled,
    trim_history,
};
use crate::kept::Kept;
use crate::profile::{LocalEnv, ProfilePlan, ProfileProblem, parse_profile, plan_profile};
use crate::services::{
    ArchiveV1, BackupsV1, CommandsV1, FsV1, LegacyV1, ShellIntegrationV1, TimerV1, retry_after, timer_after_req, timer_at_req,
    timer_cancel_req,
};
use crate::settings_backup::{BackupProblem, ParsedSettingsBackup, parse_backup};
use crate::snapshots::{SnapshotScan, VerifyReport};

pub const PLUGIN_ID: &str = "@fuyu/backup";
pub const PAGE: &str = "main";
pub const BANNER: &str = "notice";
pub const HISTORY_LIST: &str = "history";
pub const SNAPSHOT_LIST: &str = "snapshots";
pub const KEPT_LIST: &str = "kept";
pub const IMPORT_FORM: &str = "import";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Saved { path: String },
    Packed { path: String, files: u32, left_out: Vec<String>, left_out_total: u32 },
    VerifyOk { files: usize, bytes: u64 },
    Info(String),
    Error(String),
}

#[derive(Clone, Debug)]
pub enum Preview {
    Settings { path: String, parsed: ParsedSettingsBackup },
    SettingsError(BackupProblem),
    Profile { path: String, name: String, raw: Value, plan: Box<ProfilePlan> },
    ProfileError(ProfileProblem),
}

#[derive(Default)]
pub struct Screen {
    pub busy: bool,
    pub notice: Option<Notice>,
    pub import_path: String,
    pub preview: Option<Preview>,
    pub moved_addresses: BTreeSet<String>,
    pub snapshots: SnapshotScan,
    pub kept: Option<Result<Vec<Kept>, Failure>>,
    pub keeping: bool,
    pub verifying: Option<String>,
    pub pending_delete: Option<BackupRecord>,
    pub env_cache: Option<EnvironmentSnapshot>,
    pub utc_offset_min: Option<i32>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Backup {
    pub tab: TabId,
    pub history: Vec<BackupRecord>,
    pub last_scheduled_ms: Option<u64>,
    pub next_run_ms: Option<u64>,
    pub schedule_failures: u32,
    pub last_scheduled_error: Option<String>,
    pub cached_settings: BTreeMap<String, String>,
    #[serde(skip)]
    pub screen: Screen,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Tab,
    ExportSettings,
    ExportProfile,
    PackLatest,
    RunScheduledNow,
    Reveal(String),
    LoadRecord(String),
    TogglePin(String),
    StageDelete(String),
    UndoDelete,
    CommitDelete,
    ImportForm,
    ClearPreview,
    ConfirmRestoreSettings,
    ToggleMoveAddress(String),
    ConfirmApplyProfile,
    RefreshSnapshots,
    VerifySnapshot(String),
    MakeKept,
    RestoreKept(String),
    #[serde(skip)]
    KeptChanged,
    #[serde(skip)]
    KeptLoaded(Result<Value, Failure>),
    #[serde(skip)]
    KeptMade(Result<Value, Failure>),
    #[serde(skip)]
    KeptAnswered(Result<bool, Failure>),
    #[serde(skip)]
    Exported(bool, Result<ExportOutcome, Failure>),
    #[serde(skip)]
    Packed(Result<ExportOutcome, Failure>),
    #[serde(skip)]
    Loaded(Result<LoadedFile, Failure>),
    #[serde(skip)]
    EnvReady(EnvironmentSnapshot),
    #[serde(skip)]
    SnapshotsLoaded(Result<SnapshotScan, Failure>),
    #[serde(skip)]
    Verified(Result<VerifyReport, Failure>),
    #[serde(skip)]
    Due(Value),
    #[serde(skip)]
    Clock(Value),
    #[serde(skip)]
    CommandsChanged,
    #[serde(skip)]
    Done(Result<(), Failure>),
}

impl Backup {
    fn current_offset(&self, cx: &Cx<Act>) -> i32 {
        if let Some(offset) = self.screen.utc_offset_min {
            return offset;
        }
        let diff = (cx.local_ms() as i64).saturating_sub(cx.now_ms() as i64);
        (diff / 60_000) as i32
    }

    fn keep_count(cx: &Cx<Act>) -> usize {
        let configured: u32 = cx.setting("scheduleKeep");
        if configured == 0 { 5 } else { configured as usize }
    }

    fn reschedule(&mut self, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerV1>();
        let enabled: bool = cx.setting("scheduleEnabled");
        if !enabled {
            self.next_run_ms = None;
            self.schedule_failures = 0;
            self.last_scheduled_error = None;
            cx.send(async move {
                let _ = timer.cancel(Caller::default(), timer_cancel_req(SCHEDULE_TIMER)).await;
                let _ = timer.cancel(Caller::default(), timer_cancel_req(RETRY_TIMER)).await;
                Ok(())
            });
            return;
        }
        let period = Period::parse(&cx.setting::<String>("schedulePeriod"));
        let hhmm: String = cx.setting("scheduleTime");
        let offset = self.current_offset(cx);
        let at_ms = next_run_utc_ms(cx.now_ms(), offset, period, &hhmm, self.last_scheduled_ms);
        self.next_run_ms = Some(at_ms);
        cx.send(async move { timer.at(Caller::default(), timer_at_req(SCHEDULE_TIMER, at_ms as i64)).await });
    }

    fn refresh_env(&mut self, cx: &mut Cx<Act>) {
        let work = io::load_environment(cx.service::<LegacyV1>(), cx.service::<CommandsV1>());
        cx.run(work, Act::EnvReady);
    }

    fn refresh_snapshots(&mut self, cx: &mut Cx<Act>) {
        self.screen.busy = true;
        let work = io::scan_snapshots(cx.service::<FsV1>(), cx.service::<TimerV1>(), cx.service::<LegacyV1>());
        cx.run(work, Act::SnapshotsLoaded);
    }

    fn refresh_kept(&mut self, cx: &mut Cx<Act>) {
        let backups = cx.service::<BackupsV1>();
        cx.run(async move { backups.list(Caller::default(), ()).await }, Act::KeptLoaded);
    }

    fn make_export_request(&self, cx: &Cx<Act>) -> ExportRequest {
        ExportRequest {
            cached_settings: self.cached_settings.clone(),
            folder: cx.setting("scheduleFolder"),
            platform: cx.system().to_owned(),
            include_zip: cx.setting("scheduleIncludeZip"),
            utc_ms: cx.now_ms(),
            local_ms: cx.local_ms(),
        }
    }

    fn start_export_settings(&mut self, cx: &mut Cx<Act>) {
        if self.screen.busy {
            return;
        }
        self.screen.busy = true;
        self.screen.notice = None;
        let req = self.make_export_request(cx);
        let work = io::export_settings_file(
            cx.service::<FsV1>(),
            cx.service::<LegacyV1>(),
            cx.service::<CommandsV1>(),
            req,
            BackupKind::Settings,
        );
        cx.run(work, |res| Act::Exported(false, res));
    }

    fn start_export_profile(&mut self, cx: &mut Cx<Act>) {
        if self.screen.busy {
            return;
        }
        self.screen.busy = true;
        self.screen.notice = None;
        let req = self.make_export_request(cx);
        let work =
            io::export_profile_file(cx.service::<FsV1>(), cx.service::<LegacyV1>(), cx.service::<CommandsV1>(), req);
        cx.run(work, |res| Act::Exported(false, res));
    }

    fn start_scheduled_run(&mut self, cx: &mut Cx<Act>) {
        if self.screen.busy {
            return;
        }
        self.screen.busy = true;
        self.screen.notice = None;
        let req = self.make_export_request(cx);
        let work = io::run_scheduled_backup(
            cx.service::<FsV1>(),
            cx.service::<ArchiveV1>(),
            cx.service::<LegacyV1>(),
            cx.service::<CommandsV1>(),
            req,
        );
        cx.run(work, |res| Act::Exported(true, res));
    }

    fn start_pack_latest(&mut self, cx: &mut Cx<Act>) {
        if self.screen.busy {
            return;
        }
        let paths: Vec<String> =
            self.history.iter().filter(|r| r.kind != BackupKind::Archive).take(10).map(|r| r.path.clone()).collect();
        if paths.is_empty() {
            self.screen.notice = Some(Notice::Error(cx.t("export.noData").to_owned()));
            return;
        }
        self.screen.busy = true;
        self.screen.notice = None;
        let folder: String = cx.setting("scheduleFolder");
        let work = io::pack_archive(
            cx.service::<FsV1>(),
            cx.service::<ArchiveV1>(),
            paths,
            folder,
            cx.now_ms(),
            cx.local_ms(),
        );
        cx.run(work, Act::Packed);
    }

    fn start_load_file(&mut self, path: String, cx: &mut Cx<Act>) {
        let clean = model::normalize_path(&path);
        if clean.is_empty() {
            self.screen.notice = Some(Notice::Error(cx.t("error.invalidPath").to_owned()));
            return;
        }
        self.screen.import_path = clean.clone();
        self.screen.busy = true;
        self.screen.notice = None;
        self.screen.moved_addresses.clear();
        let work = io::load_import_file(cx.service::<FsV1>(), cx.service::<TimerV1>(), clean);
        cx.run(work, Act::Loaded);
    }

    fn local_env(&self, cx: &Cx<Act>) -> LocalEnv {
        let mut settings = self.cached_settings.clone();
        let installed = match &self.screen.env_cache {
            Some(env) => {
                for (k, v) in &env.legacy_settings {
                    settings.entry(k.clone()).or_insert_with(|| v.clone());
                }
                env.installed.clone()
            }
            None => Vec::new(),
        };
        LocalEnv {
            platform: cx.system().to_owned(),
            settings,
            installed,
            builtins: Vec::new(),
            market_versions: Default::default(),
            plugin_secrets: Default::default(),
            plugin_configs: Default::default(),
        }
    }

    fn rebuild_profile_plan(&mut self, cx: &Cx<Act>) {
        let local = self.local_env(cx);
        let moved = self.screen.moved_addresses.clone();
        if let Some(Preview::Profile { raw, plan, .. }) = &mut self.screen.preview {
            **plan = plan_profile(raw, &local, &moved);
        }
    }

    fn handle_exported(&mut self, scheduled: bool, result: Result<ExportOutcome, Failure>, cx: &mut Cx<Act>) {
        self.screen.busy = false;
        let notify: bool = cx.setting("scheduleNotify");
        match result {
            Ok(outcome) => {
                let saved_path = outcome.record.path.clone();
                if outcome.record.size >= 512 * 1024 {
                    cx.start_afresh(true);
                }
                self.history.insert(0, outcome.record);
                if scheduled {
                    self.last_scheduled_ms = Some(cx.now_ms());
                    self.schedule_failures = 0;
                    self.last_scheduled_error = None;
                    let removed = prune_scheduled(&mut self.history, Self::keep_count(cx));
                    let remove_paths: Vec<String> = removed.into_iter().map(|r| r.path).collect();
                    if !remove_paths.is_empty() {
                        let fs = cx.service::<FsV1>();
                        cx.send(io::remove_files(fs, remove_paths));
                    }
                    self.reschedule(cx);
                    if notify {
                        cx.banner(BANNER, &page::done_banner(&saved_path, cx));
                    }
                }
                trim_history(&mut self.history);
                if let Some(zip_path) = outcome.zip_path {
                    self.screen.notice = Some(Notice::Packed {
                        path: zip_path,
                        files: outcome.zip_files,
                        left_out: outcome.zip_left_out,
                        left_out_total: outcome.zip_left_out_total,
                    });
                } else {
                    self.screen.notice = Some(Notice::Saved { path: saved_path });
                }
            }
            Err(failure) => {
                let msg = if failure.code == "empty" {
                    cx.t("export.noData").to_owned()
                } else if failure.code == "no-folder" {
                    cx.t("error.noFolder").to_owned()
                } else {
                    failure.message
                };
                if scheduled {
                    self.schedule_failures = self.schedule_failures.saturating_add(1);
                    self.last_scheduled_error = Some(msg.clone());
                    let wait_ms = retry_after(self.schedule_failures);
                    let timer = cx.service::<TimerV1>();
                    cx.send(async move { timer.after(Caller::default(), timer_after_req(RETRY_TIMER, wait_ms)).await });
                    if notify {
                        cx.banner(BANNER, &page::fail_banner(&msg, cx));
                    }
                }
                self.screen.notice = Some(Notice::Error(msg));
            }
        }
    }

    fn handle_loaded(&mut self, result: Result<LoadedFile, Failure>, cx: &mut Cx<Act>) {
        self.screen.busy = false;
        match result {
            Ok(LoadedFile::Settings { path, text, .. }) => match parse_backup(&text) {
                Ok(parsed) => {
                    self.cached_settings = parsed.keys.clone();
                    self.screen.preview = Some(Preview::Settings { path, parsed });
                }
                Err(problem) => {
                    self.screen.preview = Some(Preview::SettingsError(problem));
                }
            },
            Ok(LoadedFile::Profile { path, name, text }) => match parse_profile(&text) {
                Ok(raw) => {
                    let local = self.local_env(cx);
                    let plan = plan_profile(&raw, &local, &self.screen.moved_addresses);
                    self.screen.preview = Some(Preview::Profile { path, name, raw, plan: Box::new(plan) });
                }
                Err(problem) => {
                    self.screen.preview = Some(Preview::ProfileError(problem));
                }
            },
            Err(failure) => {
                if failure.code == "too-large" {
                    self.screen.preview = Some(Preview::ProfileError(ProfileProblem::TooLarge));
                } else {
                    self.screen.notice = Some(Notice::Error(cx.tf("error.read", &[("why", &failure.message)])));
                }
            }
        }
    }

    fn handle_import_form(&mut self, cx: &mut Cx<Act>) {
        let Some(row) = cx.row().map(str::to_owned) else {
            return;
        };
        match row.as_str() {
            "pick" => {
                let picked: String = cx.value().unwrap_or_default();
                if !picked.is_empty() {
                    self.start_load_file(picked, cx);
                }
            }
            "path" => {
                self.screen.import_path = cx.value().unwrap_or_default();
            }
            "load" => {
                let path = self.screen.import_path.clone();
                self.start_load_file(path, cx);
            }
            _ => {}
        }
    }
}

impl Plugin for Backup {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(TimerV1::clock(), (), Act::Clock);
        cx.watch(CommandsV1::changed(), (), |()| Act::CommandsChanged);
        cx.watch(BackupsV1::changed(), (), |()| Act::KeptChanged);
        self.reschedule(cx);
        self.refresh_env(cx);
    }

    fn visible(&mut self, _surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if visible {
            self.refresh_env(cx);
            if self.tab == TabId::Snapshots {
                self.refresh_kept(cx);
                self.refresh_snapshots(cx);
            }
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.reschedule(cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        match command {
            "export-settings" => self.start_export_settings(cx),
            "export-profile" => self.start_export_profile(cx),
            "run-scheduled" => self.start_scheduled_run(cx),
            _ => {}
        }
    }

    fn banner_closed(&mut self, _id: &str, _why: Closed, _cx: &mut Cx<Act>) {}

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        page::page(self, env, surface)
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Tab => {
                let chosen: String = cx.value().unwrap_or_default();
                self.tab = TabId::parse(&chosen);
                if self.tab == TabId::Snapshots {
                    self.refresh_kept(cx);
                }
                if self.tab == TabId::Snapshots && self.screen.snapshots.snapshots.is_empty() && !self.screen.busy {
                    self.refresh_snapshots(cx);
                }
            }
            Act::ExportSettings => self.start_export_settings(cx),
            Act::ExportProfile => self.start_export_profile(cx),
            Act::PackLatest => self.start_pack_latest(cx),
            Act::RunScheduledNow => {
                cx.hide_banner(BANNER);
                self.start_scheduled_run(cx);
            }
            Act::Reveal(path) => {
                cx.hide_banner(BANNER);
                let shell = cx.service::<ShellIntegrationV1>();
                cx.run(io::reveal_path(shell, path), Act::Done);
            }
            Act::LoadRecord(id) => {
                if let Some(rec) = self.history.iter().find(|r| r.id == id).cloned() {
                    if rec.kind == BackupKind::Archive {
                        let shell = cx.service::<ShellIntegrationV1>();
                        cx.run(io::reveal_path(shell, rec.path), Act::Done);
                    } else {
                        self.tab = TabId::Import;
                        self.start_load_file(rec.path, cx);
                    }
                }
            }
            Act::TogglePin(id) => {
                if let Some(rec) = self.history.iter_mut().find(|r| r.id == id) {
                    rec.pinned = !rec.pinned;
                }
            }
            Act::StageDelete(id) => {
                if let Some(prev) = self.screen.pending_delete.take() {
                    self.history.retain(|r| r.id != prev.id);
                    cx.send(io::remove_files(cx.service::<FsV1>(), vec![prev.path]));
                }
                if let Some(rec) = self.history.iter().find(|r| r.id == id).cloned() {
                    self.screen.pending_delete = Some(rec);
                }
            }
            Act::UndoDelete => {
                self.screen.pending_delete = None;
            }
            Act::CommitDelete => {
                if let Some(rec) = self.screen.pending_delete.take() {
                    self.history.retain(|r| r.id != rec.id);
                    cx.send(io::remove_files(cx.service::<FsV1>(), vec![rec.path]));
                }
            }
            Act::ImportForm => self.handle_import_form(cx),
            Act::ClearPreview => {
                self.screen.preview = None;
                self.screen.moved_addresses.clear();
                self.screen.notice = None;
            }
            Act::ConfirmRestoreSettings => {
                self.screen.notice = Some(Notice::Info(cx.t("settingsPreview.hostNeeded").to_owned()));
            }
            Act::ToggleMoveAddress(id) => {
                let allow: bool = cx.value().unwrap_or(false);
                if allow {
                    self.screen.moved_addresses.insert(id);
                } else {
                    self.screen.moved_addresses.remove(&id);
                }
                self.rebuild_profile_plan(cx);
            }
            Act::ConfirmApplyProfile => {
                let steps = match &self.screen.preview {
                    Some(Preview::Profile { plan, .. }) => plan.apply_steps(),
                    _ => 0,
                };
                self.screen.notice = Some(Notice::Info(cx.tf("profilePreview.hostNeeded", &[("steps", &steps)])));
            }
            Act::RefreshSnapshots => self.refresh_snapshots(cx),
            Act::VerifySnapshot(id) => {
                if let Some(snap) = self.screen.snapshots.snapshots.iter().find(|s| s.id == id).cloned() {
                    self.screen.verifying = Some(id.clone());
                    self.screen.notice = None;
                    let work = io::verify_snapshot(cx.service::<FsV1>(), cx.service::<TimerV1>(), snap.id, snap.dir);
                    cx.run(work, Act::Verified);
                }
            }
            Act::MakeKept => {
                if self.screen.keeping {
                    return;
                }
                self.screen.keeping = true;
                self.screen.notice = None;
                let backups = cx.service::<BackupsV1>();
                cx.run(async move { backups.make(Caller::default(), ()).await }, Act::KeptMade);
            }
            Act::RestoreKept(name) => {
                if self.screen.keeping {
                    return;
                }
                self.screen.keeping = true;
                self.screen.notice = None;
                let backups = cx.service::<BackupsV1>();
                let which = json!({ "name": name });
                cx.run(async move { backups.restore(Caller::default(), which).await }, Act::KeptAnswered);
            }
            Act::KeptChanged => {
                if self.tab == TabId::Snapshots {
                    self.refresh_kept(cx);
                }
            }
            Act::KeptLoaded(res) => self.screen.kept = Some(res.map(kept::read)),
            Act::KeptMade(res) => {
                self.screen.keeping = false;
                self.screen.notice = Some(match res {
                    Ok(_) => Notice::Info(cx.t("kept.made").to_owned()),
                    Err(failure) => Notice::Error(kept::why(&failure, cx).to_owned()),
                });
                self.refresh_kept(cx);
            }
            Act::KeptAnswered(res) => {
                self.screen.keeping = false;
                self.screen.notice = match res {
                    Ok(true) => Some(Notice::Info(cx.t("kept.goingBack").to_owned())),
                    Ok(false) => None,
                    Err(failure) => Some(Notice::Error(kept::why(&failure, cx).to_owned())),
                };
            }
            Act::Exported(scheduled, res) => self.handle_exported(scheduled, res, cx),
            Act::Packed(res) => {
                self.screen.busy = false;
                match res {
                    Ok(outcome) => {
                        let path = outcome.zip_path.unwrap_or_else(|| outcome.record.path.clone());
                        self.history.insert(0, outcome.record);
                        trim_history(&mut self.history);
                        self.screen.notice = Some(Notice::Packed {
                            path,
                            files: outcome.zip_files,
                            left_out: outcome.zip_left_out,
                            left_out_total: outcome.zip_left_out_total,
                        });
                    }
                    Err(failure) => {
                        self.screen.notice = Some(Notice::Error(cx.tf("error.archive", &[("why", &failure.message)])));
                    }
                }
            }
            Act::Loaded(res) => self.handle_loaded(res, cx),
            Act::EnvReady(env) => {
                if self.cached_settings.is_empty() && !env.legacy_settings.is_empty() {
                    self.cached_settings = env.legacy_settings.clone();
                }
                self.screen.env_cache = Some(env);
                self.rebuild_profile_plan(cx);
            }
            Act::SnapshotsLoaded(res) => {
                self.screen.busy = false;
                match res {
                    Ok(scan) => self.screen.snapshots = scan,
                    Err(failure) => {
                        self.screen.notice = Some(Notice::Error(cx.tf("error.read", &[("why", &failure.message)])));
                    }
                }
            }
            Act::Verified(res) => {
                self.screen.verifying = None;
                match res {
                    Ok(report) => {
                        self.screen.notice = Some(Notice::VerifyOk { files: report.files, bytes: report.bytes });
                    }
                    Err(failure) => {
                        self.screen.notice =
                            Some(Notice::Error(cx.tf("snapshots.verifyBad", &[("why", &failure.message)])));
                    }
                }
            }
            Act::Due(due) => {
                let id = due.get("id").and_then(Value::as_str).unwrap_or("");
                if id == SCHEDULE_TIMER || id == RETRY_TIMER {
                    let enabled: bool = cx.setting("scheduleEnabled");
                    if enabled {
                        self.start_scheduled_run(cx);
                    }
                }
            }
            Act::Clock(now) => {
                if let Some(offset) = now.get("utcOffsetMinutes").and_then(Value::as_i64) {
                    self.screen.utc_offset_min = Some(offset as i32);
                }
                self.reschedule(cx);
            }
            Act::CommandsChanged => self.refresh_env(cx),
            Act::Done(res) => {
                if let Err(failure) = res {
                    self.screen.notice = Some(Notice::Error(failure.message));
                }
            }
        }
    }
}

fuyu_plugin::export!(Backup);
