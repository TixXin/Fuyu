use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_system_legacy::Wanted;
use fuyu_system_machine::secrets::List as SecretList;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::address::{MAX_ACCOUNTS, account_key, normalize_email, resolve_host};
use crate::services::{Legacy, Secrets};

pub const KEY_OLD_MAIL: &str = "fuyu-qq-mail-settings";
pub const KEY_OLD_REMOTE_IMAGES: &str = "fuyu-qq-mail-remote-images";
pub const KEY_OLD_SETTINGS: &str = "fuyu-settings";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedAccount {
    pub email: String,
    pub imap_host: String,
    pub enabled: bool,
    pub has_secret: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyImportOutcome {
    pub complete: bool,
    pub accounts: Vec<ImportedAccount>,
    pub carried_settings: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawOldEntry {
    #[serde(default)]
    email: String,
    #[serde(default)]
    imap_host: Option<String>,
    #[serde(default = "default_true")]
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawOldMailSettings {
    #[serde(default)]
    accounts: Option<Vec<RawOldEntry>>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    imap_host: Option<String>,
    #[serde(default = "default_true")]
    enabled: bool,
}

fn default_true() -> bool {
    true
}

pub fn parse_old_accounts(raw_json: &str) -> Vec<(String, String, bool)> {
    let Ok(parsed) = serde_json::from_str::<RawOldMailSettings>(raw_json) else {
        return Vec::new();
    };
    let entries: Vec<RawOldEntry> = match parsed.accounts {
        Some(list) => list,
        None => match parsed.email {
            Some(email) => vec![RawOldEntry {
                email,
                imap_host: parsed.imap_host,
                enabled: parsed.enabled,
            }],
            None => Vec::new(),
        },
    };

    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for entry in entries {
        let Ok(email) = normalize_email(&entry.email) else {
            continue;
        };
        if !seen.insert(email.clone()) {
            continue;
        }
        let Ok(host) = resolve_host(&email, entry.imap_host.as_deref()) else {
            continue;
        };
        out.push((email, host, entry.enabled));
        if out.len() >= MAX_ACCOUNTS {
            break;
        }
    }
    out
}

pub fn parse_old_bool(raw: &str) -> Option<bool> {
    match raw.trim().trim_matches('"').to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

pub async fn run_legacy_import(
    legacy: Arc<dyn Legacy>,
    secrets: Arc<dyn Secrets>,
) -> LegacyImportOutcome {
    let wanted = Wanted {
        keys: vec![
            KEY_OLD_MAIL.to_owned(),
            KEY_OLD_REMOTE_IMAGES.to_owned(),
            KEY_OLD_SETTINGS.to_owned(),
        ],
    };
    let Ok(old_settings) = legacy.settings(Caller::default(), wanted).await else {
        return LegacyImportOutcome {
            complete: false,
            ..LegacyImportOutcome::default()
        };
    };

    let mut carried = BTreeMap::new();
    if let Some(raw_remote) = old_settings.values.get(KEY_OLD_REMOTE_IMAGES)
        && let Some(flag) = parse_old_bool(raw_remote)
    {
        carried.insert("remoteImages".to_owned(), Value::Bool(flag));
    }
    if let Some(raw_app) = old_settings.values.get(KEY_OLD_SETTINGS)
        && let Ok(val) = serde_json::from_str::<Value>(raw_app)
        && let Some(mail_enabled) = val.get("mailEnabled").and_then(Value::as_bool)
    {
        carried.insert("mailEnabled".to_owned(), Value::Bool(mail_enabled));
    }
    if !carried.is_empty() {
        let _ = legacy.adopt_settings(Caller::default(), carried.clone()).await;
    }

    let adopted_ok = legacy.adopt_secrets(Caller::default(), ()).await.is_ok();
    let known_names: BTreeSet<String> = secrets
        .list(Caller::default(), SecretList::default())
        .await
        .map_or_else(|_| BTreeSet::new(), |n| n.names.into_iter().collect());

    let parsed_accounts = old_settings
        .values
        .get(KEY_OLD_MAIL)
        .map_or_else(Vec::new, |json| parse_old_accounts(json));

    let mut accounts = Vec::with_capacity(parsed_accounts.len());
    for (email, imap_host, enabled) in parsed_accounts {
        let key = account_key(&email);
        let has_secret = known_names.contains(&key);
        accounts.push(ImportedAccount {
            email,
            imap_host,
            enabled,
            has_secret,
        });
    }

    LegacyImportOutcome {
        complete: old_settings.complete && adopted_ok,
        accounts,
        carried_settings: carried,
    }
}
