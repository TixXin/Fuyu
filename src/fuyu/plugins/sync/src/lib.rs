mod actions;
pub mod map;
pub mod order;
pub mod categories;
pub mod clock;
pub mod config;
pub mod crypto;
pub mod e2ee;
pub mod feed;
pub mod layout;
pub mod local_data;
pub mod merge;
pub mod old;
pub mod planner;
pub mod remote_stage;
pub mod round;
pub mod services;
pub mod settings_view;
pub mod store;
pub mod todos_sync;
pub mod transport;
pub mod view;
pub mod webdav;
pub mod webdav_proto;

use fuyu_contracts_sync::data::{Asked, Entry, Since, SyncDataV1};
use crate::feed::lock;
use std::sync::Arc;

use fuyu_plugin::api::{Caller, Closed, Edit, Point};
use fuyu_plugin::view::{Node, Row};
use fuyu_plugin::{Cx, Env, Plugin, Surface, Texts};
use fuyu_system_base::timer::{After, Cancel, Due, Every};
use fuyu_system_machine::crypto::CryptoV1;
use serde::{Deserialize, Serialize};

use crate::{
    categories::SyncCategory,
    clock::Clock,
    config::{
        CONFIG_FILE, ErrorInfo, SyncBackendKind, SyncConfig, SyncPhase, SyncStatus,
        WEBDAV_PASSWORD_SECRET, WebdavConfig, load_config, save_config,
    },
    crypto::Keys,
    e2ee::{E2eeDeps, get_secret_opt, set_secret_val},
    round::{RoundDeps, RoundOptions, RoundOutput, refresh_overview, run_sync_round},
    services::{
        FsV1, HistoryV1, LegacyV1, NetV1, Pace, PowerV1, SecretsV1, SnippetsV1, TimerV1,
    },
    store::{LoadProblem, enter_target, leave_target, set_aside_file},
    webdav::WebdavTransport,
    webdav_proto::{RateBudget, clean_webdav_url},
};

pub const PLUGIN_ID: &str = "@fuyu/sync";
pub const PAGE: &str = "main";
pub const SETTINGS_PAGE: &str = "settings";
pub const BAR_ID: &str = "sync";
pub const CONFIRM_BANNER: &str = "confirm";
pub const LOCKED_BANNER: &str = "locked";
pub const DEVICES_LIST: &str = "devices";

pub const STARTUP_TIMER: &str = "sync-startup";
pub const PUSH_TIMER: &str = "sync-push";
pub const PULL_TIMER: &str = "sync-pull";
pub const RETRY_TIMER: &str = "sync-retry";
pub const CLEAR_RECOVERY_TIMER: &str = "sync-clear-recovery";

pub(crate) const STARTUP_DELAY_MS: u64 = 2_000;
pub(crate) const PUSH_DEBOUNCE_MS: u64 = 5_000;
pub(crate) const PULL_INTERVAL_MS: u64 = 300_000;
pub(crate) const RECOVERY_CLEAR_MS: u64 = 60_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CryptoPanel {
    #[default]
    None,
    Enable,
    Change,
    Disable,
    Reset,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeKind {
    Synced,
    WebdavTested,
    WebdavSaved,
    FolderSaved(String),
    Stopped,
    EncEnabled,
    EncUnlocked,
    EncChanged,
    EncDisabled,
    RemoteReset,
    RecoveryCopied,
    RecoverySaved(String),
}

#[derive(Default)]
pub struct Screen {
    pub busy: bool,
    pub gathering: Option<(RoundOptions, Option<NoticeKind>)>,
    pub got: feed::Got,
    pub importing: bool,
    pub testing_webdav: bool,
    pub managing: bool,
    pub draft_backend: SyncBackendKind,
    pub draft_folder: Option<String>,
    pub draft_webdav_url: String,
    pub draft_webdav_user: String,
    pub draft_webdav_pass: String,
    pub unlock_secret: String,
    pub crypto_panel: CryptoPanel,
    pub crypto_current: String,
    pub crypto_pass: String,
    pub crypto_confirm: String,
    pub local_error: Option<ErrorInfo>,
    pub notice: Option<NoticeKind>,
    pub recovery_digest: Option<String>,
    pub budget: RateBudget,
    pub failures: u32,
    pub pending_round: Option<RoundOptions>,
    pub dismissed_confirm: bool,
    pub dismissed_locked: bool,
    pub loaded: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sync {
    pub imported: bool,
    pub clock: Clock,
    #[serde(skip)]
    pub status: SyncStatus,
    #[serde(skip)]
    pub screen: Screen,
    #[serde(skip)]
    pub feed: feed::Shared,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    SyncNow,
    ToggleManage,
    OpenSettings,
    PickBackendTab,
    BackendForm,
    RevealFolder,
    StopSync,
    TestWebdav,
    SaveWebdav,
    ForgetWebdav,
    ApproveConfirm,
    DraftUnlock,
    SubmitUnlock,
    OpenCryptoPanel(CryptoPanel),
    DraftCryptoCurrent,
    DraftCryptoPass,
    DraftCryptoConfirm,
    SubmitEnableCrypto,
    SubmitChangePassphrase,
    SubmitDisableCrypto,
    SubmitResetRemote,
    CopyRecovery,
    SaveRecovery,
    ToggleCategory(SyncCategory),
    LocalChanged,
    Woke,
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Gathered,
    #[serde(skip)]
    Fed(Vec<(String, Vec<Entry>)>),
    #[serde(skip)]
    OldImported(Result<Vec<String>, String>),
    #[serde(skip)]
    Refreshed((SyncStatus, bool)),
    #[serde(skip)]
    RoundFinished(Box<RoundOutput>, Option<NoticeKind>),
    #[serde(skip)]
    BackendSaved(Result<(SyncConfig, Option<NoticeKind>, bool), ErrorInfo>),
    #[serde(skip)]
    WebdavTested(Result<RateBudget, ErrorInfo>),
    #[serde(skip)]
    CryptoFinished(Result<(RateBudget, NoticeKind), ErrorInfo>),
    #[serde(skip)]
    RecoveryCopied(Result<String, ErrorInfo>),
    #[serde(skip)]
    RecoverySaved(Result<String, ErrorInfo>),
    #[serde(skip)]
    RecoveryCleared,
}

impl Sync {
    pub(crate) fn round_deps(&self, cx: &Cx<Act>) -> RoundDeps {
        RoundDeps {
            fs: cx.service::<FsV1>(),
            net: cx.service::<NetV1>(),
            secrets: cx.service::<SecretsV1>(),
            timer: cx.service::<TimerV1>(),
            keys: Arc::new(Keys::new(cx.service::<CryptoV1>())),
        }
    }

    pub(crate) fn e2ee_deps(&self, cx: &Cx<Act>) -> E2eeDeps {
        E2eeDeps {
            fs: cx.service::<FsV1>(),
            net: cx.service::<NetV1>(),
            secrets: cx.service::<SecretsV1>(),
            timer: cx.service::<TimerV1>(),
            keys: Arc::new(Keys::new(cx.service::<CryptoV1>())),
        }
    }

    pub(crate) fn sync_drafts_from_status(&mut self) {
        if self.screen.draft_backend == SyncBackendKind::Off {
            self.screen.draft_backend = match self.status.backend {
                SyncBackendKind::Off => SyncBackendKind::Folder,
                other => other,
            };
        }
        if self.screen.draft_folder.is_none() {
            self.screen.draft_folder.clone_from(&self.status.folder);
        }
        if let Some(w) = &self.status.webdav {
            if self.screen.draft_webdav_url.is_empty() {
                self.screen.draft_webdav_url.clone_from(&w.url);
            }
            if self.screen.draft_webdav_user.is_empty() {
                self.screen.draft_webdav_user.clone_from(&w.username);
            }
        }
    }

    pub(crate) fn refresh_slots(&mut self, cx: &mut Cx<Act>) {
        if self.status.phase != SyncPhase::NeedsConfirm {
            self.screen.dismissed_confirm = false;
        }
        if self.status.phase != SyncPhase::Locked {
            self.screen.dismissed_locked = false;
        }
        match view::build_trail(self, cx) {
            Some(trail) => cx.trail(BAR_ID, &trail),
            None => cx.hide_trail(BAR_ID),
        }
        match view::build_confirm_banner(self, cx) {
            Some(banner) => cx.banner(CONFIRM_BANNER, &banner),
            None => cx.hide_banner(CONFIRM_BANNER),
        }
        match view::build_locked_banner(self, cx) {
            Some(banner) => cx.banner(LOCKED_BANNER, &banner),
            None => cx.hide_banner(LOCKED_BANNER),
        }
    }

    pub(crate) fn schedule_after(&self, cx: &mut Cx<Act>, id: &str, millis: u64) {
        let timer = cx.service::<TimerV1>();
        let timer_id = id.to_owned();
        cx.send(async move {
            timer
                .after(
                    Caller::default(),
                    After {
                        id: timer_id,
                        millis,
                        notice: None,
                    },
                )
                .await
        });
    }

    pub(crate) fn cancel_timer(&self, cx: &mut Cx<Act>, id: &str) {
        let timer = cx.service::<TimerV1>();
        let timer_id = id.to_owned();
        cx.send(async move {
            timer
                .cancel(Caller::default(), Cancel { id: timer_id })
                .await
                .map(|_| ())
        });
    }

    pub(crate) fn trigger_round(
        &mut self,
        cx: &mut Cx<Act>,
        options: RoundOptions,
        notice: Option<NoticeKind>,
    ) {
        if !self.imported {
            self.import(cx);
            return;
        }
        if self.screen.busy {
            self.screen.pending_round = Some(options);
            return;
        }
        self.screen.busy = true;
        self.screen.local_error = None;
        if lock(&self.feed).offered.is_empty() {
            self.run_round(cx, options, notice, feed::Got::new());
            return;
        }
        let (ask, stores) = lock(&self.feed).begin();
        self.screen.gathering = Some((options, notice));
        for store in stores {
            cx.publish(SyncDataV1::asked(), &Asked::Changes(Since { ask, store, since: 0 }));
        }
        self.schedule_after(cx, feed::GATHER_TIMER, feed::GATHER_MS);
    }

    pub(crate) fn gathered(&mut self, cx: &mut Cx<Act>) {
        if let Some((options, notice)) = self.screen.gathering.take() {
            let got = lock(&self.feed).take();
            self.run_round(cx, options, notice, got);
        }
    }

    fn run_round(
        &mut self,
        cx: &mut Cx<Act>,
        options: RoundOptions,
        notice: Option<NoticeKind>,
        got: feed::Got,
    ) {
        let device = self.status.device_id.clone();
        self.screen.got = if device.is_some() { got } else { feed::Got::new() };
        let kept = self.screen.got.clone();
        let fs = cx.service::<FsV1>();
        let deps = self.round_deps(cx);
        let clock = self.clock.clone();
        let status = self.status.clone();
        let budget = self.screen.budget.clone();
        let now_ms = cx.now_ms();
        let device_name = cx.setting::<String>("deviceName");
        let system = cx.system().to_owned();
        cx.run(
            async move {
                if let Err(why) = feed::keep(&*fs, &kept, &device.unwrap_or_default(), now_ms).await {
                    eprintln!("what other plugins gave could not be kept: {why}");
                }
                let out = run_sync_round(
                    deps,
                    clock,
                    status,
                    budget,
                    now_ms,
                    device_name,
                    system,
                    options,
                )
                .await;
                (Box::new(out), notice)
            },
            |(out, notice)| Act::RoundFinished(out, notice),
        );
    }

    pub(crate) fn import(&mut self, cx: &mut Cx<Act>) {
        if self.screen.importing {
            return;
        }
        self.screen.importing = true;
        let fs = cx.service::<FsV1>();
        let legacy = cx.service::<LegacyV1>();
        let timer = cx.service::<TimerV1>();
        cx.run(
            async move { old::import_old(fs, legacy, timer).await },
            Act::OldImported,
        );
    }

    pub(crate) fn trigger_overview_refresh(&mut self, cx: &mut Cx<Act>) {
        if !self.imported {
            self.import(cx);
            return;
        }
        let fs = cx.service::<FsV1>();
        let secrets = cx.service::<SecretsV1>();
        let keys = Arc::new(Keys::new(cx.service::<CryptoV1>()));
        let prev = self.status.clone();
        let now_ms = cx.now_ms();
        cx.run(
            async move { refresh_overview(fs, secrets, keys, prev, now_ms).await },
            Act::Refreshed,
        );
    }

    pub(crate) fn clear_crypto_inputs(&mut self, cx: &mut Cx<Act>) {
        self.screen.unlock_secret.clear();
        self.screen.crypto_current.clear();
        self.screen.crypto_pass.clear();
        self.screen.crypto_confirm.clear();
        for surface in [
            Surface::page(PAGE),
            Surface::new(Point::Settings, SETTINGS_PAGE),
        ] {
            for key in [
                "unlock-secret",
                "crypto-current",
                "crypto-pass",
                "crypto-confirm",
            ] {
                cx.edit(&surface, key, Edit::Clear);
            }
        }
    }

    pub(crate) fn update_config_async<F>(
        &mut self,
        cx: &mut Cx<Act>,
        mutate: F,
        notice: Option<NoticeKind>,
        run_sync: bool,
    ) where
        F: FnOnce(&mut SyncConfig) -> Result<(), ErrorInfo> + fuyu_plugin::Movable + 'static,
    {
        self.screen.local_error = None;
        let fs = cx.service::<FsV1>();
        let now_ms = cx.now_ms();
        cx.run(
            async move {
                let mut current = match load_config(&*fs).await {
                    Ok(cfg) => cfg,
                    Err(LoadProblem::Unreadable(_)) => return Err(ErrorInfo::ConfigUnreadable),
                    Err(LoadProblem::Damaged(_)) | Err(LoadProblem::TooLarge(_)) => {
                        set_aside_file(&*fs, CONFIG_FILE, &format!("bad-{now_ms}")).await;
                        SyncConfig::default()
                    }
                };
                let prev_target = current.target_key();
                mutate(&mut current)?;
                let normalized = current.normalized();
                let next_target = normalized.target_key();
                if prev_target != next_target {
                    let _ = leave_target(&*fs, prev_target.as_deref(), None, now_ms).await;
                    let _ = enter_target(&*fs, next_target.as_deref(), None, now_ms).await;
                }
                save_config(&*fs, &normalized)
                    .await
                    .map_err(|why| ErrorInfo::IoFailed { why })?;
                Ok((normalized, notice, run_sync))
            },
            Act::BackendSaved,
        );
    }

    pub(crate) fn save_webdav(&mut self, cx: &mut Cx<Act>) {
        let raw_url = self.screen.draft_webdav_url.trim().to_owned();
        let username = self.screen.draft_webdav_user.trim().to_owned();
        let staged_pass = self.screen.draft_webdav_pass.clone();
        let clean_url = match clean_webdav_url(&raw_url) {
            Ok(u) => u,
            Err(err) => {
                self.screen.local_error = Some(err);
                return;
            }
        };
        if username.is_empty() {
            self.screen.local_error = Some(ErrorInfo::WebdavNeedUser);
            return;
        }
        self.screen.draft_webdav_url.clone_from(&clean_url);
        self.screen.draft_webdav_pass.clear();
        self.screen.local_error = None;

        let fs = cx.service::<FsV1>();
        let secrets = cx.service::<SecretsV1>();
        let now_ms = cx.now_ms();
        cx.run(
            async move {
                if !staged_pass.is_empty() {
                    set_secret_val(&*secrets, WEBDAV_PASSWORD_SECRET, &staged_pass).await?;
                } else if get_secret_opt(&*secrets, WEBDAV_PASSWORD_SECRET)
                    .await?
                    .is_none()
                {
                    return Err(ErrorInfo::WebdavNeedPass);
                }
                let mut current = match load_config(&*fs).await {
                    Ok(cfg) => cfg,
                    Err(LoadProblem::Unreadable(_)) => return Err(ErrorInfo::ConfigUnreadable),
                    Err(LoadProblem::Damaged(_)) | Err(LoadProblem::TooLarge(_)) => {
                        set_aside_file(&*fs, CONFIG_FILE, &format!("bad-{now_ms}")).await;
                        SyncConfig::default()
                    }
                };
                let prev_target = current.target_key();
                current.backend = Some(SyncBackendKind::Webdav);
                current.webdav = Some(WebdavConfig {
                    url: clean_url,
                    username,
                });
                let normalized = current.normalized();
                let next_target = normalized.target_key();
                if prev_target != next_target {
                    let _ = leave_target(&*fs, prev_target.as_deref(), None, now_ms).await;
                    let _ = enter_target(&*fs, next_target.as_deref(), None, now_ms).await;
                }
                save_config(&*fs, &normalized)
                    .await
                    .map_err(|why| ErrorInfo::IoFailed { why })?;
                Ok((normalized, Some(NoticeKind::WebdavSaved), true))
            },
            Act::BackendSaved,
        );
    }

    pub(crate) fn test_webdav(&mut self, cx: &mut Cx<Act>) {
        let raw_url = self.screen.draft_webdav_url.trim().to_owned();
        let username = self.screen.draft_webdav_user.trim().to_owned();
        let staged_pass = self.screen.draft_webdav_pass.clone();
        if let Err(err) = clean_webdav_url(&raw_url) {
            self.screen.local_error = Some(err);
            return;
        }
        if username.is_empty() {
            self.screen.local_error = Some(ErrorInfo::WebdavNeedUser);
            return;
        }
        self.screen.testing_webdav = true;
        self.screen.local_error = None;
        self.screen.notice = None;
        let net = cx.service::<NetV1>();
        let fs = cx.service::<FsV1>();
        let secrets = cx.service::<SecretsV1>();
        let timer = cx.service::<TimerV1>();
        let now_ms = cx.now_ms();
        let budget = self.screen.budget.clone();
        cx.run(
            async move {
                let password = if !staged_pass.is_empty() {
                    staged_pass
                } else {
                    get_secret_opt(&*secrets, WEBDAV_PASSWORD_SECRET)
                        .await?
                        .ok_or(ErrorInfo::WebdavNeedPass)?
                };
                let mut dav = WebdavTransport::new(
                    net,
                    fs,
                    Arc::clone(&timer),
                    &raw_url,
                    &username,
                    &password,
                    now_ms,
                    budget,
                )?;
                let mut pace = Pace::new(timer);
                dav.test_connection(&mut pace).await?;
                Ok(dav.budget)
            },
            Act::WebdavTested,
        );
    }
}

impl Plugin for Sync {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Act>) {
        if self.screen.budget.limit == 0 {
            self.screen.budget = RateBudget::new();
        }
        self.sync_drafts_from_status();
        let server = feed::Server {
            feed: Arc::clone(&self.feed),
            handle: cx.handle(),
        };
        cx.provide::<SyncDataV1>(Arc::new(server));
        cx.publish(SyncDataV1::wanted(), &());
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(PowerV1::wake(), (), |()| Act::Woke);
        cx.watch(SnippetsV1::changed(), (), |_| Act::LocalChanged);
        cx.watch(HistoryV1::changed(), (), |_| Act::LocalChanged);

        let timer = cx.service::<TimerV1>();
        cx.send(async move {
            timer
                .every(
                    Caller::default(),
                    Every {
                        id: PULL_TIMER.into(),
                        millis: PULL_INTERVAL_MS,
                    },
                )
                .await
        });
        self.schedule_after(cx, STARTUP_TIMER, STARTUP_DELAY_MS);

        self.trigger_overview_refresh(cx);
    }

    fn visible(&mut self, _surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if visible && !self.screen.busy {
            self.trigger_overview_refresh(cx);
        }
    }

    fn banner_closed(&mut self, id: &str, _why: Closed, _cx: &mut Cx<Act>) {
        if id == CONFIRM_BANNER {
            self.screen.dismissed_confirm = true;
        } else if id == LOCKED_BANNER {
            self.screen.dismissed_locked = true;
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.refresh_slots(cx);
        if self.status.backend != SyncBackendKind::Off && !self.screen.busy {
            self.schedule_after(cx, PUSH_TIMER, PUSH_DEBOUNCE_MS);
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        match command {
            "sync-now" => self.trigger_round(cx, RoundOptions::default(), Some(NoticeKind::Synced)),
            "open" if !self.screen.busy => self.trigger_overview_refresh(cx),
            _ => {}
        }
    }

    fn rows(&self, _surface: &Surface, list: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
        view::rows(self, list, from, to, env)
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        view::view(self, surface, env)
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        if self.screen.budget.limit == 0 {
            self.screen.budget = RateBudget::new();
        }
        self.handle_act(act, cx);
    }
}

fuyu_plugin::export!(Sync);
