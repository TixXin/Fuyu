use std::{path::PathBuf, sync::Arc};

use fuyu_kernel::{claude_usage::UsageSecret, runtime::KernelHooks};
use keyring::{Entry, Error as KeyringError};

use crate::user_error::{credential, UserError};

const PLAN_SERVICE: &str = "com.tixxin.fuyu.plan-usage";
const RELAY_SERVICE: &str = "com.tixxin.fuyu.relay-balance";
const CLAUDE_KEYCHAIN_SERVICE: &str = "Claude Code-credentials";
const CURSOR_SAFE_STORAGE_SERVICE: &str = "Cursor Safe Storage";

struct GlobalHooks;

fn own_entry(kind: UsageSecret, account: &str) -> Result<Option<Entry>, UserError> {
    let service = match kind {
        UsageSecret::Plan => crate::dev_lane::service(PLAN_SERVICE),
        UsageSecret::Relay => crate::dev_lane::service(RELAY_SERVICE),
        UsageSecret::ClaudeKeychain | UsageSecret::CursorSafeStorage => return Ok(None),
    };
    Entry::new(&service, account).map(Some).map_err(credential::open)
}

fn foreign_service(kind: UsageSecret) -> Option<&'static str> {
    match kind {
        UsageSecret::ClaudeKeychain => Some(CLAUDE_KEYCHAIN_SERVICE),
        UsageSecret::CursorSafeStorage => Some(CURSOR_SAFE_STORAGE_SERVICE),
        UsageSecret::Plan | UsageSecret::Relay => None,
    }
}

impl KernelHooks for GlobalHooks {
    fn keep_awake_changed(&self) {
        crate::plugin_kernel::system_control::notify_change("keepAwake");
    }

    fn apply_proxy(&self, client: reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, UserError> {
        crate::system::proxy::apply_reqwest(client)
    }

    fn read_calendar_secret(&self, id: &str) -> Result<Option<String>, UserError> {
        crate::calendar::secrets::read(id)
    }

    fn save_calendar_secret(&self, id: &str, secret: &str) -> Result<(), UserError> {
        crate::calendar::secrets::save(id, secret)
    }

    fn delete_calendar_secret(&self, id: &str) -> Result<(), UserError> {
        crate::calendar::secrets::delete(id)
    }

    fn calendar_snapshot_updated(&self, snapshot: &fuyu_kernel::calendar::snapshot::CalendarSnapshot, sources: &[fuyu_kernel::calendar::sources::CalendarSource]) {
        crate::calendar::background::on_snapshot_updated(snapshot, sources);
    }

    fn read_apple_music_token(&self) -> Result<Option<String>, UserError> {
        crate::lyrics::read_apple_music_token()
    }

    fn read_usage_secret(&self, kind: UsageSecret, account: &str) -> Result<Option<String>, UserError> {
        if let Some(service) = foreign_service(kind) {
            return Ok(Entry::new(service, account).ok().and_then(|entry| entry.get_password().ok()));
        }
        let Some(entry) = own_entry(kind, account)? else { return Ok(None) };
        match entry.get_password() {
            Ok(text) => Ok(Some(text)),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(error) => Err(credential::read(error)),
        }
    }

    fn save_usage_secret(&self, kind: UsageSecret, account: &str, secret: &str) -> Result<(), UserError> {
        match own_entry(kind, account)? {
            Some(entry) => entry.set_password(secret).map_err(credential::save),
            None => Ok(()),
        }
    }

    fn delete_usage_secret(&self, kind: UsageSecret, account: &str) -> Result<(), UserError> {
        let Some(entry) = own_entry(kind, account)? else { return Ok(()) };
        match entry.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(error) => Err(credential::delete(error)),
        }
    }

    fn find_command(&self, name: &str) -> Option<PathBuf> {
        crate::cc_connect::find_command(name)
    }
}

pub(crate) fn install() {
    fuyu_kernel::shell_hooks::install(Arc::new(GlobalHooks));
}
