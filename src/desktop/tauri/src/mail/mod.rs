use std::{path::PathBuf, sync::Arc};

use fuyu_base::user_error::UserError;
use fuyu_kernel::{
    integration_health::IntegrationHealth,
    mail::{self, MailContent, MailHost, MailSnapshot, OutgoingMail, Refresh, ReplyDraft},
    runtime::KernelHooks,
};
use serde_json::Value;
use tauri::{AppHandle, Emitter};

use crate::messages_plugin::MAIL;


const CREDENTIAL_SERVICE: &str = "com.tixxin.fuyu.qq-mail";

struct MailShell {
    app: AppHandle,
}

fn credential(email: &str) -> Result<keyring::Entry, UserError> {
    keyring::Entry::new(&crate::dev_lane::service(CREDENTIAL_SERVICE), email).map_err(crate::user_error::credential::open)
}

impl KernelHooks for MailShell {
    fn read_mail_secret(&self, email: &str) -> Result<Option<String>, UserError> {
        match credential(email)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(crate::user_error::credential::read(error)),
        }
    }

    fn save_mail_secret(&self, email: &str, secret: &str) -> Result<(), UserError> {
        credential(email)?
            .set_password(secret)
            .map_err(|_| UserError::new("credential.save", "Could not save to Windows Credential Manager."))
    }

    fn delete_mail_secret(&self, email: &str) -> Result<(), UserError> {
        match credential(email)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(crate::user_error::credential::delete(error)),
        }
    }
}

impl MailHost for MailShell {
    fn banner_allowed(&self) -> bool {
        crate::coexist::banner_visible(true)
    }

    fn island_banner_visible(&self) -> bool {
        crate::messages_plugin::island_banner_visible(&self.app)
    }

    fn computer_online(&self) -> bool {
        crate::platform::network_status::status().is_none_or(|(online, ..)| online)
    }

    fn emit(&self, event: &str, payload: Value) {
        let _ = self.app.emit(event, payload);
    }

    fn on_health(&self, email: &str, active: bool, health: IntegrationHealth) {
        crate::messages_plugin::on_mail_health(email, active, health);
    }

    fn on_arrival(&self, email: String, message_id: String, sender: String, subject: String) {
        crate::messages_plugin::on_mail_arrival(email, message_id, sender, subject);
    }

    fn on_cleared(&self, email: &str) {
        crate::messages_plugin::on_mail_cleared(email);
    }

    fn on_config_changed(&self) {
        crate::messages_plugin::on_plugin_config_changed();
    }
}

pub fn init(app: &AppHandle) {
    let shell = Arc::new(MailShell { app: app.clone() });
    mail::install(shell.clone(), shell);
    crate::messages_plugin::register(MAIL, mail::MailAccounts);
}

async fn blocking<T: Send + 'static>(
    failed: fn() -> UserError,
    work: impl FnOnce() -> Result<T, UserError> + Send + 'static,
) -> Result<T, UserError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| failed())?
}

async fn await_reply<T: Send + 'static>(receiver: mail::Reply<T>) -> Result<T, UserError> {
    tauri::async_runtime::spawn_blocking(move || {
        receiver
            .recv()
            .unwrap_or_else(|_| Err(UserError::new("mail.serviceDown", "The mail service is not available.")))
    })
    .await
    .map_err(|_| UserError::new("mail.connectUnfinished", "Connecting did not finish."))?
}

#[tauri::command]
pub fn get_qq_mail_state() -> Result<Vec<MailSnapshot>, UserError> {
    mail::state()
}

#[tauri::command]
pub async fn connect_qq_mail(
    email: String,
    authorization_code: String,
    host: Option<String>,
) -> Result<MailSnapshot, UserError> {
    let (service, receiver) = mail::connect(&email, &authorization_code, host.as_deref())?;
    let result = await_reply(receiver).await;
    if result.is_err() {
        mail::forget_if_never_connected(&service);
    }
    result
}

#[tauri::command]
pub async fn set_qq_mail_enabled(
    email: String,
    enabled: bool,
    host: Option<String>,
) -> Result<MailSnapshot, UserError> {
    blocking(|| UserError::new("mail.update", "Could not update the mail connection."), move || {
        mail::set_enabled(&email, enabled, host.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn refresh_qq_mail(email: String) -> Result<MailSnapshot, UserError> {
    match mail::refresh(&email)? {
        Refresh::Ready(snapshot) => Ok(*snapshot),
        Refresh::Pending(receiver) => await_reply(receiver).await,
    }
}

#[tauri::command]
pub async fn read_qq_mail(email: String, message_id: String) -> Result<MailContent, UserError> {
    blocking(|| UserError::new("mail.read", "Could not read the mail."), move || mail::read(&email, &message_id)).await
}

#[tauri::command]
pub async fn get_qq_mail_reply(email: String, message_id: String) -> Result<ReplyDraft, UserError> {
    blocking(|| UserError::new("mail.read", "Could not read the mail."), move || mail::reply_draft(&email, &message_id)).await
}

#[tauri::command]
pub async fn send_qq_mail(email: String, mail: OutgoingMail, reply_to: Option<String>) -> Result<(), UserError> {
    blocking(|| UserError::new("mail.sendUnfinished", "Sending did not finish."), move || {
        fuyu_kernel::mail::send_mail(&email, &mail, reply_to.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn save_qq_mail_attachment(email: String, message_id: String, part: String) -> Result<String, UserError> {
    let saved: PathBuf = blocking(|| UserError::new("mail.saveAttachment", "Could not save the attachment."), move || {
        mail::save_attachment(&email, &message_id, &part)
    })
    .await?;
    let _ = tauri_plugin_opener::reveal_item_in_dir(&saved);
    Ok(saved.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn mark_qq_mail_read(email: String, message_id: String) -> Result<MailSnapshot, UserError> {
    blocking(|| UserError::new("mail.markRead", "Could not mark the mail as read."), move || mail::mark_read(&email, &message_id)).await
}

#[tauri::command]
pub async fn mark_all_qq_mail_read(email: String) -> Result<MailSnapshot, UserError> {
    blocking(|| UserError::new("mail.markRead", "Could not mark the mail as read."), move || mail::mark_all_read(&email)).await
}

#[tauri::command]
pub async fn disconnect_qq_mail(email: String) -> Result<MailSnapshot, UserError> {
    blocking(|| UserError::new("mail.disconnect", "Could not disconnect the mailbox."), move || mail::disconnect(&email)).await
}

#[tauri::command]
pub async fn copy_message_text(text: String) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let copy = || {
            let mut clipboard = arboard::Clipboard::new().map_err(|error| format!("Could not open the clipboard: {error}"))?;
            clipboard.set_text(text).map_err(|error| format!("Could not write the clipboard: {error}"))
        };
        fuyu_platform::clipboard_gate::exclusively(copy).unwrap_or_else(|| Err("Could not open the clipboard: it is in use.".to_string()))
    })
    .await
    .map_err(|error| format!("Could not finish copying text: {error}"))?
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
