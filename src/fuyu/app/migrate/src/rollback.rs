use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use minisign_verify::{PublicKey, Signature};
use serde_json::{Map, Value};

use crate::backup::{self, Limits, Request};
use crate::settings::{self, Document, State};

pub const INSTALLER_ARGUMENTS: [&str; 3] = ["/P", "/UPDATE", "/R"];
const PREFERENCES: &str = "fuyu-update-preferences";

pub struct Plan<'a> {
    pub old_version: &'a str,
    pub new_version: &'a str,
    pub now_ms: u64,
    pub exported_at: &'a str,
    pub upgrade_day: &'a BTreeMap<String, String>,
}

pub fn prepare(home: &Path, plan: &Plan) -> io::Result<String> {
    let mut document = match settings::read(home)? {
        State::Loaded(document) => document,
        State::Missing => Document::empty(plan.exported_at),
        State::Damaged(_) => {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "settings are damaged"));
        }
    };
    let mut page = plan.upgrade_day.clone();
    page.extend(document.keys());
    let mut preferences: Map<String, Value> = page
        .get(PREFERENCES)
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default();
    preferences.insert("skippedVersion".to_owned(), Value::String(plan.new_version.to_owned()));
    preferences.insert("autoUpdate".to_owned(), Value::String("off".to_owned()));
    let preferences = Value::Object(preferences).to_string();
    document.set(PREFERENCES, &preferences);
    page.insert(PREFERENCES.to_owned(), preferences);
    let settings = document.to_bytes()?;
    let id = backup::create(
        home,
        &Request {
            from_version: plan.old_version,
            to_version: plan.new_version,
            now_ms: plan.now_ms,
            local_storage: &page,
            replaced: &[(settings::FILE, &settings)],
            limits: Limits::default(),
        },
    )?;
    backup::ask_restore(home, &id)?;
    Ok(id)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Installer {
    pub url: String,
    pub signature: String,
}

pub fn installer_of(manifest: &[u8], platform: &str) -> Option<Installer> {
    let value: Value = serde_json::from_slice(manifest).ok()?;
    let entry = &value["platforms"][platform];
    let text = |name: &str| entry[name].as_str().filter(|text| !text.is_empty()).map(str::to_owned);
    let installer = Installer { url: text("url")?, signature: text("signature")? };
    installer.url.starts_with("https://").then_some(installer)
}

pub fn verify(installer: &[u8], signature: &str, public_key: &str, version: &str) -> Result<(), String> {
    let text = |encoded: &str| {
        let bytes = STANDARD.decode(encoded.trim()).map_err(|error| error.to_string())?;
        String::from_utf8(bytes).map_err(|error| error.to_string())
    };
    let key = PublicKey::decode(&text(public_key)?).map_err(|error| error.to_string())?;
    let signature = Signature::decode(&text(signature)?).map_err(|error| error.to_string())?;
    key.verify(installer, &signature, true).map_err(|error| error.to_string())?;
    let signed_for = signature.trusted_comment().split_whitespace().find_map(|part| part.strip_prefix("version:"));
    match signed_for {
        Some(signed_for) if signed_for != version => Err(format!("the installer is signed for {signed_for}")),
        _ => Ok(()),
    }
}
