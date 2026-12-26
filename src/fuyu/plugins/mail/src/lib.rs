mod account_flow;
pub mod address;
pub mod backend;
pub mod compose;
pub mod health;
pub mod html;
pub mod imap;
pub mod mime;
pub mod old;
pub mod otp;
mod reader_flow;
pub mod services;
mod sync_flow;
pub mod tasks;
pub mod view_accounts;
pub mod view_page;
pub mod wire;

use std::collections::{BTreeMap, BTreeSet};
#[cfg(not(target_family = "wasm"))]
use std::sync::Arc;

use fuyu_contracts_island::Settings as OpenSettings;
use fuyu_contracts_messages::Opened;
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::Node;
use fuyu_plugin::{Closed, Cx, Env, Plugin, Point, Surface, Texts};
use fuyu_system_base::timer::Due;
use serde::{Deserialize, Serialize};

use crate::address::{QQ_AUTH_HELP_URL, account_key};
#[cfg(not(target_family = "wasm"))]
use crate::backend::MailBackend;
use crate::backend::{BackendSlot, BackendSyncReply};
use crate::compose::{ComposeForm, ReplyDraft};
use crate::health::{AccountHealth, MailError};
use crate::html::SanitizedBody;
use crate::imap::MailItem;
use crate::old::{LegacyImportOutcome, run_legacy_import};
use crate::services::{
    CharsetCalls, IslandCalls, LegacyCalls, MessagesCalls, PowerCalls, SecretsCalls, TimerCalls,
    TlsCalls,
};
use crate::wire::{Waited, Wire};
use crate::tasks::LoadedBody;
use crate::view_accounts::render_accounts;
use crate::view_page::render_main_page;

pub const PLUGIN_ID: &str = "@fuyu/mail";
pub const PAGE: &str = "main";
pub const ACCOUNTS_PAGE: &str = "accounts";
pub const ONBOARDING_STEP: &str = "setup";
pub const UNREAD_TRAIL: &str = "unread";
pub const NEW_BANNER: &str = "new";
pub const HEALTH_BANNER: &str = "health";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AccountStatus {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Paused,
    AuthRequired,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SavedAccount {
    pub email: String,
    pub imap_host: String,
    pub enabled: bool,
    pub uid_validity: Option<u32>,
    pub high_water: Option<u32>,
}

impl Default for SavedAccount {
    fn default() -> Self {
        Self {
            email: String::new(),
            imap_host: String::new(),
            enabled: true,
            uid_validity: None,
            high_water: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AccountRuntime {
    pub generation: u64,
    pub baseline_synced: bool,
    pub syncing: bool,
    pub needs_refresh: bool,
    pub status: AccountStatus,
    pub supports_idle: bool,
    pub idle_rejected: bool,
    pub waiting: Option<u64>,
    pub unread_count: Option<u32>,
    pub items: Vec<MailItem>,
    pub last_synced_at: Option<u64>,
    pub error: Option<MailError>,
    pub health: AccountHealth,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ViewMode {
    #[default]
    Inbox,
    Accounts,
    Reader,
    Compose,
}

#[derive(Debug, Clone, Default)]
pub struct AccountForm {
    pub email: String,
    pub code: String,
    pub host: String,
    pub reauth_email: Option<String>,
    pub connecting: bool,
    pub generation: u64,
    pub error: Option<MailError>,
}

pub struct ReaderState {
    pub email: String,
    pub id: String,
    pub sender: String,
    pub subject: String,
    pub received_at_ms: Option<i64>,
    pub unread: bool,
    pub otp: Option<String>,
    pub allow_remote_images: bool,
    pub loading: bool,
    pub reply_loading: bool,
    pub copied: bool,
    pub generation: u64,
    pub error: Option<MailError>,
    pub action_error: Option<MailError>,
    pub saved_notice: Option<String>,
    pub saving_parts: BTreeSet<String>,
    pub saved_parts: BTreeSet<String>,
    pub loaded: Option<LoadedBody>,
}

#[derive(Debug, Clone)]
pub struct NewBannerState {
    pub email: String,
    pub item: MailItem,
    pub more_count: usize,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Mail {
    pub imported: bool,
    pub active_email: String,
    pub accounts: Vec<SavedAccount>,
    #[serde(skip)]
    pub runtime: BTreeMap<String, AccountRuntime>,
    #[serde(skip)]
    pub mode: ViewMode,
    #[serde(skip)]
    pub form: AccountForm,
    #[serde(skip)]
    pub reader: Option<ReaderState>,
    #[serde(skip)]
    pub compose: Option<ComposeForm>,
    #[serde(skip)]
    pub notice_key: Option<&'static str>,
    #[serde(skip)]
    pub new_banner: Option<NewBannerState>,
    #[serde(skip)]
    pub health_banner_email: Option<String>,
    #[serde(skip)]
    pub screen_locked: bool,
    #[serde(skip)]
    pub island_held: bool,
    #[serde(skip)]
    pub backend: BackendSlot,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    #[serde(skip)]
    LegacyImported(LegacyImportOutcome),
    #[serde(skip)]
    ScreenLockChanged(bool),
    #[serde(skip)]
    TimerDue(Due),
    #[serde(skip)]
    Waited {
        email: String,
        generation: u64,
        waited: Waited,
    },
    #[serde(skip)]
    MessageOpened(Opened),
    OpenPluginSettings,
    OpenAccountsView,
    BackToInbox,
    SelectAccount,
    EditAccountEmail,
    EditAccountCode,
    EditAccountHost,
    PickDomainPreset(String),
    StartReauth(String),
    CancelReauth,
    OpenQqHelp,
    SubmitConnect,
    #[serde(skip)]
    ConnectFinished {
        generation: u64,
        email: String,
        imap_host: String,
        had_existing: bool,
        result: Result<BackendSyncReply, MailError>,
    },
    ToggleAccount(String),
    DisconnectAccount(String),
    #[serde(skip)]
    DisconnectFinished {
        email: String,
        removed_ok: bool,
    },
    RefreshAccount(String),
    #[serde(skip)]
    SyncFinished {
        email: String,
        generation: u64,
        result: Result<BackendSyncReply, MailError>,
    },
    OpenMail(String),
    CloseReader,
    RetryReaderBody,
    #[serde(skip)]
    BodyLoaded {
        email: String,
        id: String,
        generation: u64,
        result: Result<LoadedBody, MailError>,
    },
    #[serde(skip)]
    OtpBodyPeeked {
        email: String,
        id: String,
        generation: u64,
        code: Option<String>,
    },
    SetReaderRemoteImages(bool),
    #[serde(skip)]
    BodyResanitized {
        id: String,
        generation: u64,
        allow_remote: bool,
        body: SanitizedBody,
    },
    MarkReaderRead,
    MarkItemRead(String),
    #[serde(skip)]
    SingleMarkedRead {
        email: String,
        id: String,
        generation: u64,
        result: Result<(), MailError>,
    },
    MarkAllRead,
    #[serde(skip)]
    AllMarkedRead {
        email: String,
        generation: u64,
        result: Result<Vec<u32>, MailError>,
    },
    CopyReaderBody,
    CopyOtp(String),
    CopyText(String),
    #[serde(skip)]
    ClipboardDone {
        for_reader_body: bool,
        ok: bool,
    },
    SaveAttachment(String),
    #[serde(skip)]
    AttachmentSaved {
        id: String,
        part: String,
        generation: u64,
        result: Result<String, MailError>,
    },
    OpenWebmail,
    OpenUrl(String),
    #[serde(skip)]
    ShellOpened(bool),
    OpenCompose,
    StartReply,
    ReplyToItem(String),
    #[serde(skip)]
    ReplyDraftLoaded {
        email: String,
        id: String,
        generation: u64,
        result: Result<ReplyDraft, MailError>,
    },
    EditComposeTo,
    EditComposeCc,
    EditComposeSubject,
    EditComposeBody,
    CancelCompose,
    SubmitCompose,
    #[serde(skip)]
    SendFinished {
        from: String,
        result: Result<(), MailError>,
    },
    OpenBannerMail,
    OpenHealthAccount(String),
}

impl Mail {
    #[cfg(not(target_family = "wasm"))]
    pub fn set_backend(&self, backend: Option<Arc<dyn MailBackend>>) {
        self.backend.set(backend);
    }

    pub fn mail_enabled(&self, env: &Env) -> bool {
        env.setting::<Option<bool>>("mailEnabled").unwrap_or(true)
    }

    pub fn remote_images_default(&self, env: &Env) -> bool {
        env.setting::<Option<bool>>("remoteImages").unwrap_or(false)
    }

    pub fn otp_enabled(&self, env: &Env) -> bool {
        env.setting::<Option<bool>>("otpCopy").unwrap_or(true)
    }

    pub fn banner_enabled(&self, env: &Env) -> bool {
        env.setting::<Option<bool>>("bannerEnabled").unwrap_or(true)
    }

    pub fn show_in_bar(&self, env: &Env) -> bool {
        env.setting::<Option<bool>>("showInBar").unwrap_or(false)
    }

    pub fn runtime_of(&self, email: &str) -> Option<&AccountRuntime> {
        self.runtime.get(email)
    }

    pub fn effective_status(&self, acc: &SavedAccount) -> AccountStatus {
        match self.runtime.get(&acc.email) {
            Some(rt) if rt.status == AccountStatus::AuthRequired => AccountStatus::AuthRequired,
            _ if !acc.enabled => AccountStatus::Paused,
            Some(rt) => rt.status,
            None => AccountStatus::Connecting,
        }
    }

    pub fn current_account(&self) -> Option<&SavedAccount> {
        self.accounts
            .iter()
            .find(|a| a.email == self.active_email)
            .or_else(|| self.accounts.first())
    }

    pub fn total_enabled_unread(&self) -> u32 {
        self.accounts
            .iter()
            .filter(|a| a.enabled)
            .filter_map(|a| self.runtime.get(&a.email)?.unread_count)
            .fold(0u32, u32::saturating_add)
    }
}

impl Plugin for Mail {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.ensure_active_email();
        self.backend.connect(Wire::new(
            cx.service::<TlsCalls>(),
            cx.service::<TimerCalls>(),
            cx.service::<CharsetCalls>(),
        ));

        let power = cx.service::<PowerCalls>();
        cx.run(
            async move {
                power
                    .is_locked(Caller::default(), ())
                    .await
                    .is_ok_and(|l| l.locked)
            },
            Act::ScreenLockChanged,
        );
        cx.watch(PowerCalls::lock(), (), |()| Act::ScreenLockChanged(true));
        cx.watch(PowerCalls::unlock(), (), |()| Act::ScreenLockChanged(false));
        cx.watch(TimerCalls::due(), (), Act::TimerDue);
        cx.watch(MessagesCalls::opened(), (), Act::MessageOpened);

        if !self.imported {
            let legacy = cx.service::<LegacyCalls>();
            let secrets = cx.service::<SecretsCalls>();
            cx.run(
                async move { run_legacy_import(legacy, secrets).await },
                Act::LegacyImported,
            );
        }

        let emails: Vec<String> = self.accounts.iter().map(|a| a.email.clone()).collect();
        for email in emails {
            self.trigger_account_sync(&email, cx);
        }
        self.refresh_trail(cx);
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        match surface.point {
            Point::Settings => render_accounts(self, env, false, false),
            Point::Onboarding => render_accounts(self, env, false, true),
            _ => render_main_page(self, env),
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::LegacyImported(outcome) => self.handle_legacy_imported(outcome, cx),
            Act::ScreenLockChanged(locked) => {
                self.screen_locked = locked;
                if self.new_banner.is_some() {
                    self.refresh_new_banner(cx);
                }
            }
            Act::TimerDue(due) => {
                if let Some(key) = due.id.strip_prefix("sync:")
                    && let Some(email) = self
                        .accounts
                        .iter()
                        .find(|a| account_key(&a.email) == key)
                        .map(|a| a.email.clone())
                {
                    self.trigger_account_sync(&email, cx);
                }
            }
            Act::Waited {
                email,
                generation,
                waited,
            } => self.handle_waited(&email, generation, waited, cx),
            Act::MessageOpened(opened) => self.handle_message_opened(opened, cx),
            Act::OpenPluginSettings => {
                let island = cx.service::<IslandCalls>();
                cx.send(async move {
                    island
                        .settings(Caller::default(), OpenSettings::default())
                        .await
                });
            }
            Act::OpenAccountsView => {
                self.set_island_hold(false, cx);
                self.compose = None;
                self.reader = None;
                self.form.error = None;
                self.mode = ViewMode::Accounts;
            }
            Act::BackToInbox => {
                self.form.error = None;
                self.form.reauth_email = None;
                self.mode = ViewMode::Inbox;
            }
            Act::SelectAccount => {
                if let Some(email) = cx.value::<String>()
                    && self.accounts.iter().any(|a| a.email == email)
                {
                    self.active_email = email;
                    self.notice_key = None;
                    self.mode = ViewMode::Inbox;
                }
            }
            Act::EditAccountEmail => {
                if let Some(val) = cx.value::<String>() {
                    self.form.email = val;
                    self.form.error = None;
                }
            }
            Act::EditAccountCode => {
                if let Some(val) = cx.value::<String>() {
                    self.form.code = val;
                    self.form.error = None;
                }
            }
            Act::EditAccountHost => {
                if let Some(val) = cx.value::<String>() {
                    self.form.host = val;
                    self.form.error = None;
                }
            }
            Act::PickDomainPreset(suffix) => self.handle_pick_preset(&suffix, cx),
            Act::StartReauth(email) => self.handle_start_reauth(&email, cx),
            Act::CancelReauth => self.handle_cancel_reauth(cx),
            Act::OpenQqHelp => self.handle_open_url(QQ_AUTH_HELP_URL.to_owned(), cx),
            Act::SubmitConnect => self.handle_submit_connect(cx),
            Act::ConnectFinished {
                generation,
                email,
                imap_host,
                had_existing,
                result,
            } => self.handle_connect_finished(
                generation,
                email,
                imap_host,
                had_existing,
                result,
                cx,
            ),
            Act::ToggleAccount(email) => self.handle_toggle_account(email, cx),
            Act::DisconnectAccount(email) => self.handle_disconnect_account(email, cx),
            Act::DisconnectFinished { email, removed_ok } => {
                self.handle_disconnect_finished(email, removed_ok, cx);
            }
            Act::RefreshAccount(email) => {
                if self.mail_enabled(cx)
                    && self
                        .accounts
                        .iter()
                        .find(|a| a.email == email)
                        .is_some_and(|a| a.enabled)
                {
                    if let Some(rt) = self.runtime.get_mut(&email)
                        && rt.status == AccountStatus::AuthRequired
                    {
                        rt.status = AccountStatus::Connecting;
                    }
                    self.trigger_account_sync(&email, cx);
                }
            }
            Act::SyncFinished {
                email,
                generation,
                result,
            } => self.handle_sync_finished(email, generation, result, cx),
            Act::OpenMail(id) => {
                if let Some(email) = self.current_account().map(|a| a.email.clone()) {
                    self.open_reader_for(&email, &id, cx);
                }
            }
            Act::CloseReader => {
                self.reader = None;
                self.mode = ViewMode::Inbox;
            }
            Act::RetryReaderBody => {
                let Some(acc) = self.current_account().cloned() else {
                    return;
                };
                let reload = self.reader.as_mut().map(|r| {
                    r.loading = true;
                    r.error = None;
                    (r.id.clone(), r.subject.clone(), r.allow_remote_images, r.generation)
                });
                if let Some((id, subject, allow, generation)) = reload {
                    self.spawn_reader_load(&acc, &id, &subject, allow, generation, cx);
                }
            }
            Act::BodyLoaded { email, id, generation, result } => {
                self.handle_body_loaded(email, id, generation, result);
            }
            Act::OtpBodyPeeked { email, id, generation, code } => {
                self.handle_otp_peeked(email, id, generation, code, cx);
            }
            Act::SetReaderRemoteImages(allow) => self.handle_set_reader_remote(allow, cx),
            Act::BodyResanitized { id, generation, allow_remote, body } => {
                if let Some(ref mut r) = self.reader
                    && r.id == id
                    && r.generation == generation
                    && r.allow_remote_images == allow_remote
                    && let Some(ref mut loaded) = r.loaded
                {
                    loaded.body = body;
                }
            }
            Act::MarkReaderRead => {
                if let Some(id) = self.reader.as_ref().map(|r| r.id.clone()) {
                    cx.post(Act::MarkItemRead(id));
                }
            }
            Act::MarkItemRead(id) => self.handle_mark_item_read(id, cx),
            Act::SingleMarkedRead { email, id, generation, result } => {
                self.handle_single_marked_read(email, id, generation, result, cx);
            }
            Act::MarkAllRead => self.handle_mark_all_read(cx),
            Act::AllMarkedRead { email, generation, result } => {
                self.handle_all_marked_read(email, generation, result, cx);
            }
            Act::CopyReaderBody => {
                if let Some(text_body) = self
                    .reader
                    .as_ref()
                    .and_then(|r| r.loaded.as_ref())
                    .map(|l| l.body.plain_text.clone())
                {
                    self.handle_copy_clipboard(text_body, false, true, cx);
                }
            }
            Act::CopyOtp(code) => self.handle_copy_clipboard(code, true, false, cx),
            Act::CopyText(value) => self.handle_copy_clipboard(value, false, false, cx),
            Act::ClipboardDone { for_reader_body, ok } => {
                if !ok {
                    if let Some(ref mut reader) = self.reader {
                        reader.action_error = Some(MailError::key("error.copyFailed"));
                    }
                } else if for_reader_body && let Some(ref mut reader) = self.reader {
                    reader.copied = true;
                    reader.action_error = None;
                }
            }
            Act::SaveAttachment(part) => self.handle_save_attachment(part, cx),
            Act::AttachmentSaved { id, part, generation, result } => {
                if let Some(ref mut reader) = self.reader
                    && reader.id == id
                    && reader.generation == generation
                {
                    reader.saving_parts.remove(&part);
                    match result {
                        Ok(_) => {
                            reader.saved_parts.insert(part);
                            reader.action_error = None;
                            reader.saved_notice = Some(cx.t("reader.savedAttachment").to_owned());
                        }
                        Err(err) => reader.action_error = Some(err),
                    }
                }
            }
            Act::OpenWebmail => self.handle_open_webmail(cx),
            Act::OpenUrl(target) => self.handle_open_url(target, cx),
            Act::ShellOpened(ok) => {
                if !ok && let Some(ref mut reader) = self.reader {
                    reader.action_error = Some(MailError::key("error.openFailed"));
                }
            }
            Act::OpenCompose => self.handle_open_compose(cx),
            Act::StartReply => self.handle_start_reply(cx),
            Act::ReplyToItem(id) => {
                if let Some(email) = self.current_account().map(|a| a.email.clone()) {
                    self.open_reader_for(&email, &id, cx);
                    cx.post(Act::StartReply);
                }
            }
            Act::ReplyDraftLoaded { email, id, generation, result } => {
                self.handle_reply_draft_loaded(email, id, generation, result, cx);
            }
            Act::EditComposeTo => {
                if let (Some(val), Some(c)) = (cx.value::<String>(), self.compose.as_mut()) {
                    c.to = val;
                    c.error_key = None;
                }
            }
            Act::EditComposeCc => {
                if let (Some(val), Some(c)) = (cx.value::<String>(), self.compose.as_mut()) {
                    c.cc = val;
                    c.error_key = None;
                }
            }
            Act::EditComposeSubject => {
                if let (Some(val), Some(c)) = (cx.value::<String>(), self.compose.as_mut()) {
                    c.subject = val;
                    c.error_key = None;
                }
            }
            Act::EditComposeBody => {
                if let (Some(val), Some(c)) = (cx.value::<String>(), self.compose.as_mut()) {
                    c.body = val;
                    c.error_key = None;
                }
            }
            Act::CancelCompose => {
                self.compose = None;
                self.set_island_hold(false, cx);
                self.mode = if self.reader.is_some() {
                    ViewMode::Reader
                } else {
                    ViewMode::Inbox
                };
            }
            Act::SubmitCompose => self.handle_submit_compose(cx),
            Act::SendFinished { from, result } => self.handle_send_finished(from, result, cx),
            Act::OpenBannerMail => self.handle_open_banner_mail(cx),
            Act::OpenHealthAccount(email) => self.handle_open_health_account(email, cx),
        }
    }

    fn banner_closed(&mut self, id: &str, _why: Closed, _cx: &mut Cx<Act>) {
        if id == NEW_BANNER {
            self.new_banner = None;
        } else if id == HEALTH_BANNER {
            if let Some(ref email) = self.health_banner_email
                && let Some(rt) = self.runtime.get_mut(email)
            {
                rt.health.alert_active = false;
            }
            self.health_banner_email = None;
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.handle_settings_changed(cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        match command {
            "open" => {
                if self.mode == ViewMode::Compose {
                    self.set_island_hold(false, cx);
                    self.compose = None;
                    self.mode = ViewMode::Inbox;
                }
            }
            "compose" => {
                if self.accounts.is_empty() {
                    self.mode = ViewMode::Accounts;
                } else {
                    cx.post(Act::OpenCompose);
                }
            }
            "refresh" => {
                let emails: Vec<String> = self
                    .accounts
                    .iter()
                    .filter(|a| a.enabled)
                    .map(|a| a.email.clone())
                    .collect();
                for email in emails {
                    self.trigger_account_sync(&email, cx);
                }
            }
            _ => {}
        }
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        self.set_island_hold(false, cx);
    }
}

fuyu_plugin::export!(Mail);
