mod accounts;
mod attachments;
mod send;
mod smtp_proxy;
mod client_id;
mod content;
mod credentials;
mod net_error;
mod service;
mod session;
mod supervisor;

#[cfg(test)]
mod net_error_tests;
#[cfg(test)]
mod tests;

use crate::integration_health::IntegrationHealth;
use crate::user_error::UserError;
use serde::Serialize;
use std::{sync::mpsc, time::Instant};
use tauri::AppHandle;

use content::parse_message_id;
use credentials::{delete_secret, normalize_email, read_secret, resolve_host};
use service::{MailService, Work};

const EVENT: &str = "qq-mail-changed";

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailMessage {
    id: String,
    uid: u32,
    sender: String,
    subject: String,
    received_at: Option<i64>,
    unread: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailContent {
    id: String,
    content: String,
    content_type: String,
    attachments: Vec<attachments::AttachmentInfo>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MailStatus {
    Disconnected,
    Connecting,
    Connected,
    Paused,
    AuthRequired,
    Error,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailSnapshot {
    revision: u64,
    email: Option<String>,
    configured: bool,
    enabled: bool,
    syncing: bool,
    status: MailStatus,
    unread_count: Option<usize>,
    items: Vec<MailMessage>,
    last_synced_at: Option<i64>,
    error: Option<UserError>,
    health: IntegrationHealth,
}

impl Default for MailSnapshot {
    fn default() -> Self {
        Self {
            revision: 0,
            email: None,
            configured: false,
            enabled: false,
            syncing: false,
            status: MailStatus::Disconnected,
            unread_count: None,
            items: Vec::new(),
            last_synced_at: None,
            error: None,
            health: IntegrationHealth::default(),
        }
    }
}

pub fn init() {
    accounts::init();
}

pub(crate) fn apply_saved_accounts(app: &AppHandle, saved: &[(String, String, bool)], mail_enabled: bool) {
    if !mail_enabled {
        return;
    }
    for (raw_email, raw_host, want_enabled) in saved {
        let Ok(email) = normalize_email(raw_email) else { continue };
        let host_opt = (!raw_host.trim().is_empty()).then_some(raw_host.trim());
        let Ok(host) = resolve_host(&email, host_opt) else { continue };
        if let Ok(existing) = accounts::find(&email) {
            let already_matches = existing
                .lock()
                .is_ok_and(|state| state.snapshot.configured && state.snapshot.enabled == *want_enabled);
            if already_matches {
                continue;
            }
        }
        let Ok(service) = accounts::find_or_start(app, &email, &host) else { continue };
        let Ok(configured) = read_secret(&email).map(|secret| secret.is_some()) else { continue };
        let Ok(mut state) = service.lock() else { continue };
        if state.snapshot.configured && state.snapshot.enabled == (*want_enabled && configured) {
            continue;
        }
        state.invalidate();
        state.snapshot.configured = configured;
        state.snapshot.enabled = *want_enabled && configured;
        state.snapshot.status = if !configured {
            MailStatus::AuthRequired
        } else if *want_enabled {
            MailStatus::Connecting
        } else {
            MailStatus::Paused
        };
        state.snapshot.error = if configured {
            None
        } else {
            let err = UserError::new(
                "mail.codeMissing",
                "The saved authorization code was not found; connect again.",
            );
            state.health.record_user_error(service::now_ms(), &err);
            state.snapshot.health = state.health.snapshot();
            Some(err)
        };
        if *want_enabled && configured {
            state.next_check = Some(Instant::now());
        }
        let snapshot = state.changed();
        drop(state);
        service.publish(snapshot, None);
        let _ = service.send(Work::Wake);
    }
}

pub(crate) fn fetch_content_for_otp(email: &str, message_id: &str) -> Option<(String, bool)> {
    parse_message_id(message_id).ok()?;
    let email = normalize_email(email).ok()?;
    let service = accounts::find(&email).ok()?;
    let generation = {
        let state = service.lock().ok()?;
        if !state.snapshot.configured || state.snapshot.status == MailStatus::AuthRequired {
            return None;
        }
        state.generation
    };
    let fetched = service.read(generation, &email, message_id).ok()?;
    Some((fetched.content, fetched.content_type == "text/html"))
}

#[tauri::command]
pub fn get_qq_mail_state() -> Result<Vec<MailSnapshot>, UserError> {
    accounts::all()
        .iter()
        .map(|service| Ok(service.lock()?.snapshot.clone()))
        .collect()
}

#[tauri::command]
pub async fn connect_qq_mail(
    app: AppHandle,
    email: String,
    authorization_code: String,
    host: Option<String>,
) -> Result<MailSnapshot, UserError> {
    let email = normalize_email(&email)?;
    let host = resolve_host(&email, host.as_deref())?;
    let secret = authorization_code.trim().to_string();
    if secret.is_empty() || secret.len() > 256 || secret.chars().any(char::is_control) {
        return Err(UserError::new("mail.needCode", "Enter the authorization code made in the mailbox settings."));
    }
    let service = accounts::find_or_start(&app, &email, &host)?;
    let (generation, snapshot) = {
        let mut state = service.lock()?;
        state.invalidate();
        state.snapshot.enabled = true;
        state.snapshot.syncing = true;
        state.snapshot.status = MailStatus::Connecting;
        state.snapshot.error = None;
        (state.generation, state.changed())
    };
    service.publish(snapshot, None);
    let (reply, receiver) = mpsc::channel();
    service
        .send(Work::Connect {
            generation,
            email,
            secret,
            reply,
        })
        .map_err(|_| UserError::new("mail.serviceDown", "The mail service is not available."))?;
    let result = await_reply(receiver).await;
    if result.is_err() {
        forget_if_never_connected(&service);
    }
    result
}

fn forget_if_never_connected(service: &MailService) {
    let Ok(mut state) = service.lock() else { return };
    if state.snapshot.configured {
        return;
    }
    state.invalidate();
    state.snapshot = MailSnapshot {
        email: Some(service.email.clone()),
        ..MailSnapshot::default()
    };
    let snapshot = state.changed();
    drop(state);
    accounts::remove(&service.email);
    service.publish(snapshot, None);
}

#[tauri::command]
pub async fn set_qq_mail_enabled(
    app: AppHandle,
    email: String,
    enabled: bool,
    host: Option<String>,
) -> Result<MailSnapshot, UserError> {
    let email = normalize_email(&email)?;
    let host = resolve_host(&email, host.as_deref())?;
    tauri::async_runtime::spawn_blocking(move || {
        let service = accounts::find_or_start(&app, &email, &host)?;
        let mut state = service.lock()?;
        if state.snapshot.configured && state.snapshot.enabled == enabled {
            return Ok(state.snapshot.clone());
        }
        let configured = read_secret(&email)?.is_some();
        state.invalidate();
        state.snapshot.configured = configured;
        state.snapshot.enabled = enabled && configured;
        state.snapshot.status = if !configured {
            MailStatus::AuthRequired
        } else if enabled {
            MailStatus::Connecting
        } else {
            MailStatus::Paused
        };
        state.snapshot.error = if configured {
            None
        } else {
            let err = UserError::new("mail.codeMissing", "The saved authorization code was not found; connect again.");
            state.health.record_user_error(service::now_ms(), &err);
            state.snapshot.health = state.health.snapshot();
            Some(err)
        };
        if enabled && configured {
            state.next_check = Some(Instant::now());
        }
        let snapshot = state.changed();
        drop(state);
        service.publish(snapshot.clone(), None);
        let _ = service.send(Work::Wake);
        Ok(snapshot)
    })
    .await
    .map_err(|_| UserError::new("mail.update", "Could not update the mail connection."))?
}

#[tauri::command]
pub async fn refresh_qq_mail(email: String) -> Result<MailSnapshot, UserError> {
    let service = accounts::find(&normalize_email(&email)?)?;
    if !service.is_alive() {
        return Err(UserError::new("mail.stopped", "The mail connection stopped; authorize again in Settings, or pause and resume receiving."));
    }
    let Some((generation, _)) = service.begin_sync() else {
        let snapshot = service.lock()?.snapshot.clone();
        return if snapshot.syncing {
            Ok(snapshot)
        } else {
            Err(UserError::new("mail.connectAndEnable", "Connect the mailbox and turn receiving on first."))
        };
    };
    let (reply, receiver) = mpsc::channel();
    service
        .send(Work::Refresh { generation, reply })
        .map_err(|_| UserError::new("mail.serviceDown", "The mail service is not available."))?;
    await_reply(receiver).await
}

#[tauri::command]
pub async fn read_qq_mail(email: String, message_id: String) -> Result<MailContent, UserError> {
    parse_message_id(&message_id)?;
    let email = normalize_email(&email)?;
    let service = accounts::find(&email)?;
    let generation = {
        let state = service.lock()?;
        if !state.snapshot.configured || state.snapshot.status == MailStatus::AuthRequired {
            return Err(UserError::new("mail.connect", "Connect a mailbox first."));
        }
        if !state
            .snapshot
            .items
            .iter()
            .any(|item| item.id == message_id)
        {
            return Err(UserError::new("mail.notRecent", "The mail is no longer in the recent list; refresh the inbox."));
        }
        state.generation
    };
    tauri::async_runtime::spawn_blocking(move || service.read(generation, &email, &message_id))
        .await
        .map_err(|_| UserError::new("mail.read", "Could not read the mail."))?
}

fn configured_service(email: &str) -> Result<std::sync::Arc<MailService>, UserError> {
    let service = accounts::find(email)?;
    let state = service.lock()?;
    if !state.snapshot.configured || state.snapshot.status == MailStatus::AuthRequired {
        return Err(UserError::new("mail.connect", "Connect a mailbox first."));
    }
    drop(state);
    Ok(service)
}

#[tauri::command]
pub async fn get_qq_mail_reply(email: String, message_id: String) -> Result<send::ReplyDraft, UserError> {
    parse_message_id(&message_id)?;
    let email = normalize_email(&email)?;
    let service = configured_service(&email)?;
    tauri::async_runtime::spawn_blocking(move || service.reply_draft(&email, &message_id))
        .await
        .map_err(|_| UserError::new("mail.read", "Could not read the mail."))?
}

#[tauri::command]
pub async fn send_qq_mail(email: String, mail: send::OutgoingMail, reply_to: Option<String>) -> Result<(), UserError> {
    if let Some(message_id) = &reply_to {
        parse_message_id(message_id)?;
    }
    let email = normalize_email(&email)?;
    let service = configured_service(&email)?;
    tauri::async_runtime::spawn_blocking(move || service.send_mail(&email, &mail, reply_to.as_deref()))
        .await
        .map_err(|_| UserError::new("mail.sendUnfinished", "Sending did not finish."))?
}

#[tauri::command]
pub async fn save_qq_mail_attachment(email: String, message_id: String, part: String) -> Result<String, UserError> {
    parse_message_id(&message_id)?;
    if part.is_empty() || part.len() > 64 || !part.split('.').all(|segment| !segment.is_empty() && segment.bytes().all(|byte| byte.is_ascii_digit())) {
        return Err(UserError::new("mail.badPart", "The attachment id is not valid; open the mail again."));
    }
    let email = normalize_email(&email)?;
    let service = accounts::find(&email)?;
    {
        let state = service.lock()?;
        if !state.snapshot.configured || !state.snapshot.items.iter().any(|item| item.id == message_id) {
            return Err(UserError::new("mail.notRecent", "The mail is no longer in the recent list; refresh the inbox."));
        }
    }
    let saved = tauri::async_runtime::spawn_blocking(move || service.save_attachment(&email, &message_id, &part))
        .await
        .map_err(|_| UserError::new("mail.saveAttachment", "Could not save the attachment."))??;
    let _ = tauri_plugin_opener::reveal_item_in_dir(&saved);
    Ok(saved.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn mark_qq_mail_read(email: String, message_id: String) -> Result<MailSnapshot, UserError> {
    parse_message_id(&message_id)?;
    let email = normalize_email(&email)?;
    let service = accounts::find(&email)?;
    let generation = {
        let state = service.lock()?;
        if !state.snapshot.configured || state.snapshot.status == MailStatus::AuthRequired {
            return Err(UserError::new("mail.connect", "Connect a mailbox first."));
        }
        if !state.snapshot.items.iter().any(|item| item.id == message_id) {
            return Err(UserError::new("mail.notRecent", "The mail is no longer in the recent list; refresh the inbox."));
        }
        state.generation
    };
    tauri::async_runtime::spawn_blocking(move || service.mark_read(generation, &email, &message_id))
        .await
        .map_err(|_| UserError::new("mail.markRead", "Could not mark the mail as read."))?
}

#[tauri::command]
pub async fn mark_all_qq_mail_read(email: String) -> Result<MailSnapshot, UserError> {
    let email = normalize_email(&email)?;
    let service = accounts::find(&email)?;
    let generation = {
        let state = service.lock()?;
        if !state.snapshot.configured || state.snapshot.status == MailStatus::AuthRequired {
            return Err(UserError::new("mail.connect", "Connect a mailbox first."));
        }
        state.generation
    };
    tauri::async_runtime::spawn_blocking(move || service.mark_all_read(generation, &email))
        .await
        .map_err(|_| UserError::new("mail.markRead", "Could not mark the mail as read."))?
}

#[tauri::command]
pub async fn disconnect_qq_mail(email: String) -> Result<MailSnapshot, UserError> {
    let email = normalize_email(&email)?;
    tauri::async_runtime::spawn_blocking(move || {
        let disconnected = |revision| MailSnapshot {
            revision,
            email: Some(email.clone()),
            ..MailSnapshot::default()
        };
        let Ok(service) = accounts::find(&email) else {
            delete_secret(&email)?;
            return Ok(disconnected(accounts::next_revision()));
        };
        let mut state = service.lock()?;
        state.invalidate();
        state.snapshot.enabled = false;
        if delete_secret(&email).is_err() {
            state.snapshot.status = MailStatus::Paused;
            state.snapshot.error =
                Some(UserError::new("mail.disconnectPartly", "Receiving stopped, but deleting the saved code from Windows Credential Manager failed; disconnect again."));
            let snapshot = state.changed();
            drop(state);
            service.publish(snapshot, None);
            let _ = service.send(Work::Wake);
            return Err(UserError::new("mail.disconnectCredential", "Deleting the saved code failed; disconnect again."));
        }
        state.snapshot = disconnected(0);
        let snapshot = state.changed();
        drop(state);
        accounts::remove(&email);
        service.publish(snapshot.clone(), None);
        Ok(snapshot)
    })
    .await
    .map_err(|_| UserError::new("mail.disconnect", "Could not disconnect the mailbox."))?
}

#[tauri::command]
pub async fn copy_message_text(text: String) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut clipboard = arboard::Clipboard::new().map_err(|error| format!("Could not open the clipboard: {error}"))?;
        clipboard.set_text(text).map_err(|error| format!("Could not write the clipboard: {error}"))
    })
    .await
    .map_err(|error| format!("Could not finish copying text: {error}"))?
}

async fn await_reply<T: Send + 'static>(
    receiver: mpsc::Receiver<Result<T, UserError>>,
) -> Result<T, UserError> {
    tauri::async_runtime::spawn_blocking(move || {
        receiver
            .recv()
            .unwrap_or_else(|_| Err(UserError::new("mail.serviceDown", "The mail service is not available.")))
    })
    .await
    .map_err(|_| UserError::new("mail.connectUnfinished", "Connecting did not finish."))?
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::mail::get_qq_mail_state,
            crate::mail::connect_qq_mail,
            crate::mail::set_qq_mail_enabled,
            crate::mail::refresh_qq_mail,
            crate::mail::read_qq_mail,
            crate::mail::mark_qq_mail_read,
            crate::mail::mark_all_qq_mail_read,
            crate::mail::save_qq_mail_attachment,
            crate::mail::get_qq_mail_reply,
            crate::mail::send_qq_mail,
            crate::mail::disconnect_qq_mail,
            crate::mail::copy_message_text,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
