use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use fuyu_base::user_error::{credential, UserError};
use keyring::{Entry, Error as KeyringError};
use serde::{Deserialize, Serialize};

use crate::todos::recovery::set_aside;

pub const FILE_NAME: &str = "mcp-servers.json";
pub const VAULT_SERVICE: &str = "com.tixxin.fuyu.mcp";
const FILE_VERSION: u32 = 1;
const MAX_SERVERS: usize = 64;
const MAX_FIELDS: usize = 32;
const MAX_ARGS: usize = 64;
const MAX_NAME: usize = 64;
const MAX_TEXT: usize = 4096;
const MAX_VALUE: usize = 8192;
const MAX_ID: usize = 40;
const AUDIT_LIMIT: usize = 200;

pub trait Vault {
    fn get(&self, service: &str, name: &str) -> Result<Option<String>, String>;
    fn set(&self, service: &str, name: &str, value: &str) -> Result<(), String>;
    fn delete(&self, service: &str, name: &str) -> Result<(), String>;
}

pub struct SystemVault;

impl Vault for SystemVault {
    fn get(&self, service: &str, name: &str) -> Result<Option<String>, String> {
        match Entry::new(service, name).map_err(|error| error.to_string())?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    fn set(&self, service: &str, name: &str, value: &str) -> Result<(), String> {
        Entry::new(service, name).and_then(|entry| entry.set_password(value)).map_err(|error| error.to_string())
    }

    fn delete(&self, service: &str, name: &str) -> Result<(), String> {
        match Entry::new(service, name).map_err(|error| error.to_string())?.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }
}

pub fn unix_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

pub fn valid_plugin_id(id: &str) -> bool {
    if id.is_empty() || id.len() > 214 {
        return false;
    }
    let parts: Vec<&str> = id.split('/').collect();
    let shaped = parts.len() == 1 || (parts.len() == 2 && parts[0].starts_with('@'));
    shaped
        && parts.iter().all(|part| {
            !part.is_empty()
                && *part != "."
                && *part != ".."
                && part.chars().all(|ch| ch.is_ascii_alphanumeric() || "@._-".contains(ch))
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum McpTransport {
    Stdio,
    Http,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Env,
    Header,
}

impl FieldKind {
    fn label(self) -> &'static str {
        match self {
            FieldKind::Env => "env",
            FieldKind::Header => "header",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredField {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default)]
    pub secret: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredServer {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub enabled: bool,
    pub transport: McpTransport,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default)]
    pub env: Vec<StoredField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default)]
    pub headers: Vec<StoredField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredFile {
    version: u32,
    #[serde(default)]
    servers: Vec<StoredServer>,
    #[serde(default)]
    grants: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpFieldInput {
    pub name: String,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub secret: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerInput {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub enabled: bool,
    pub transport: McpTransport,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub env: Vec<McpFieldInput>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub headers: Vec<McpFieldInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpFieldView {
    pub name: String,
    pub value: Option<String>,
    pub secret: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerView {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub transport: McpTransport,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub env: Vec<McpFieldView>,
    pub url: Option<String>,
    pub headers: Vec<McpFieldView>,
    pub source: Option<String>,
    pub plugins: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum McpAuditOutcome {
    Succeeded,
    ToolError,
    Failed,
    Denied,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpAuditEntry {
    pub at: i64,
    pub plugin_id: String,
    pub server_id: String,
    pub server_name: String,
    pub tool: String,
    pub outcome: McpAuditOutcome,
}

pub struct Store {
    path: PathBuf,
    vault_service: String,
    file: StoredFile,
    unread: bool,
    audit: VecDeque<McpAuditEntry>,
}

fn read_stored(path: &Path) -> Result<StoredFile, String> {
    let empty = StoredFile { version: FILE_VERSION, ..StoredFile::default() };
    let Some(raw) = fuyu_base::fs_write::read_if_there(path).map_err(|error| error.to_string())? else {
        return Ok(empty);
    };
    match serde_json::from_str::<StoredFile>(&raw).ok().filter(|file| file.version == FILE_VERSION) {
        Some(file) => Ok(file),
        None => set_aside(path).map(|_| empty),
    }
}

fn has_control(text: &str) -> bool {
    text.chars().any(char::is_control)
}

fn clean_text(text: Option<String>) -> Option<String> {
    text.map(|value| value.trim().to_owned()).filter(|value| !value.is_empty())
}

fn valid_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_') && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn valid_header_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|ch| ch.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(ch))
}

pub fn valid_http_url(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|parsed| matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some())
}

pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= MAX_ID - 4 {
            break;
        }
    }
    let trimmed = out.trim_end_matches('-').to_owned();
    if trimmed.is_empty() {
        "server".to_owned()
    } else {
        trimmed
    }
}

fn vault_name(id: &str, kind: FieldKind, field: &str) -> String {
    format!("{id}/{}/{field}", kind.label())
}

fn check_fields(kind: FieldKind, fields: &[McpFieldInput]) -> Result<(), UserError> {
    if fields.len() > MAX_FIELDS {
        return Err(UserError::new("mcp.field", "Too many entries.").arg("name", format!("{}", fields.len())));
    }
    let mut seen = BTreeSet::new();
    for field in fields {
        let name = field.name.trim();
        let named = match kind {
            FieldKind::Env => valid_env_name(name),
            FieldKind::Header => valid_header_name(name),
        };
        let value_ok = field.value.as_deref().is_none_or(|value| value.len() <= MAX_VALUE && !value.contains(['\r', '\n', '\0']));
        let key = if kind == FieldKind::Header { name.to_ascii_lowercase() } else { name.to_owned() };
        if !named || name.len() > 128 || !value_ok || !seen.insert(key) {
            return Err(UserError::new("mcp.field", "An environment variable or header is not valid.").arg("name", name.to_owned()));
        }
    }
    Ok(())
}

impl Store {
    pub fn load(path: PathBuf) -> Self {
        Self::load_with_service(path, VAULT_SERVICE.to_owned())
    }

    pub fn load_with_service(path: PathBuf, vault_service: String) -> Self {
        let mut store = Self { path, vault_service, file: StoredFile::default(), unread: true, audit: VecDeque::new() };
        store.read_if_unread();
        store
    }

    pub fn read_if_unread(&mut self) {
        if !self.unread {
            return;
        }
        match read_stored(&self.path) {
            Ok(file) => {
                self.file = file;
                self.unread = false;
            }
            Err(error) => {
                self.file = StoredFile { version: FILE_VERSION, ..StoredFile::default() };
                eprintln!("could not read {}: {error}", self.path.display());
            }
        }
    }

    fn save(&self) -> Result<(), UserError> {
        if self.unread {
            return Err(UserError::new("file.read", format!("Could not read {}.", self.path.display())).arg("path", self.path.display().to_string()));
        }
        let write_error = |error: &dyn std::fmt::Display| {
            UserError::new("file.write", format!("Could not write {}.", self.path.display())).arg("path", self.path.display().to_string()).detail(error)
        };
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| write_error(&error))?;
        }
        let body = serde_json::to_vec_pretty(&self.file).map_err(|error| write_error(&error))?;
        fuyu_base::fs_write::replace_file_durably(&self.path, &body).map_err(|error| write_error(&error))
    }

    pub fn server(&self, id: &str) -> Option<&StoredServer> {
        self.file.servers.iter().find(|server| server.id == id)
    }

    fn plugins_of(&self, id: &str) -> Vec<String> {
        self.file.grants.iter().filter(|(_, servers)| servers.contains(id)).map(|(plugin, _)| plugin.clone()).collect()
    }

    pub fn views(&self) -> Vec<McpServerView> {
        self.file
            .servers
            .iter()
            .map(|server| {
                let field = |field: &StoredField| McpFieldView { name: field.name.clone(), value: if field.secret { None } else { field.value.clone() }, secret: field.secret };
                McpServerView {
                    id: server.id.clone(),
                    name: server.name.clone(),
                    enabled: server.enabled,
                    transport: server.transport,
                    command: server.command.clone(),
                    args: server.args.clone(),
                    cwd: server.cwd.clone(),
                    env: server.env.iter().map(field).collect(),
                    url: server.url.clone(),
                    headers: server.headers.iter().map(field).collect(),
                    source: server.source.clone(),
                    plugins: self.plugins_of(&server.id),
                }
            })
            .collect()
    }

    fn fresh_id(&self, name: &str) -> String {
        let base = slug(name);
        if self.server(&base).is_none() {
            return base;
        }
        let mut n = 2;
        loop {
            let id = format!("{base}-{n}");
            if self.server(&id).is_none() {
                return id;
            }
            n += 1;
        }
    }

    pub fn save_server(&mut self, vault: &dyn Vault, input: McpServerInput, source: Option<String>) -> Result<String, UserError> {
        let name = input.name.trim().to_owned();
        if name.is_empty() || name.chars().count() > MAX_NAME || has_control(&name) {
            return Err(UserError::new("mcp.name", "The server name must be 1-64 characters."));
        }
        let command = clean_text(input.command);
        let url = clean_text(input.url);
        let cwd = clean_text(input.cwd);
        match input.transport {
            McpTransport::Stdio if command.as_deref().is_none_or(|text| text.len() > MAX_TEXT || has_control(text)) => {
                return Err(UserError::new("mcp.command", "A stdio server needs the command to run."));
            }
            McpTransport::Http if url.as_deref().is_none_or(|text| !valid_http_url(text)) => {
                return Err(UserError::new("mcp.url", "The address must start with http:// or https://."));
            }
            _ => {}
        }
        if input.args.len() > MAX_ARGS || input.args.iter().any(|arg| arg.len() > MAX_TEXT || arg.contains('\0')) {
            return Err(UserError::new("mcp.command", "A stdio server needs the command to run."));
        }
        check_fields(FieldKind::Env, &input.env)?;
        check_fields(FieldKind::Header, &input.headers)?;
        let existing = input.id.as_deref().and_then(|id| self.server(id)).cloned();
        if input.id.is_some() && existing.is_none() {
            return Err(UserError::new("mcp.notFound", "That MCP server is no longer there."));
        }
        if existing.is_none() && self.file.servers.len() >= MAX_SERVERS {
            return Err(UserError::new("mcp.tooMany", "There are too many MCP servers."));
        }
        let id = existing.as_ref().map_or_else(|| self.fresh_id(&name), |server| server.id.clone());
        let stdio = input.transport == McpTransport::Stdio;
        let env = self.apply_fields(vault, &id, FieldKind::Env, if stdio { &input.env } else { &[] }, existing.as_ref().map(|server| server.env.as_slice()))?;
        let headers = self.apply_fields(vault, &id, FieldKind::Header, if stdio { &[] } else { &input.headers }, existing.as_ref().map(|server| server.headers.as_slice()))?;
        let server = StoredServer {
            id: id.clone(),
            name,
            enabled: input.enabled,
            transport: input.transport,
            command: if stdio { command } else { None },
            args: if stdio { input.args } else { Vec::new() },
            cwd: if stdio { cwd } else { None },
            env,
            url: if stdio { None } else { url },
            headers,
            source: existing.as_ref().and_then(|server| server.source.clone()).or(source),
        };
        match self.file.servers.iter_mut().find(|item| item.id == id) {
            Some(slot) => *slot = server,
            None => self.file.servers.push(server),
        }
        self.save()?;
        Ok(id)
    }

    fn apply_fields(&self, vault: &dyn Vault, id: &str, kind: FieldKind, input: &[McpFieldInput], old: Option<&[StoredField]>) -> Result<Vec<StoredField>, UserError> {
        let old = old.unwrap_or(&[]);
        let mut fields = Vec::new();
        for field in input {
            let name = field.name.trim().to_owned();
            let given = field.value.clone().filter(|value| !value.is_empty());
            let was_secret = old.iter().any(|item| item.name == name && item.secret);
            if field.secret {
                match given {
                    Some(value) => vault.set(&self.vault_service, &vault_name(id, kind, &name), &value).map_err(credential::save)?,
                    None if was_secret => {}
                    None => return Err(UserError::new("mcp.secretMissing", "A secret needs a value.").arg("name", name)),
                }
                fields.push(StoredField { name, value: None, secret: true });
            } else {
                fields.push(StoredField { name, value: Some(given.unwrap_or_default()), secret: false });
            }
        }
        for item in old.iter().filter(|item| item.secret) {
            if !fields.iter().any(|field| field.secret && field.name == item.name) {
                vault.delete(&self.vault_service, &vault_name(id, kind, &item.name)).map_err(credential::delete)?;
            }
        }
        Ok(fields)
    }

    pub fn delete_server(&mut self, vault: &dyn Vault, id: &str) -> Result<(), UserError> {
        let Some(server) = self.server(id).cloned() else {
            return Err(UserError::new("mcp.notFound", "That MCP server is no longer there."));
        };
        for (kind, fields) in [(FieldKind::Env, &server.env), (FieldKind::Header, &server.headers)] {
            for field in fields.iter().filter(|field| field.secret) {
                vault.delete(&self.vault_service, &vault_name(id, kind, &field.name)).map_err(credential::delete)?;
            }
        }
        self.file.servers.retain(|item| item.id != id);
        for servers in self.file.grants.values_mut() {
            servers.remove(id);
        }
        self.file.grants.retain(|_, servers| !servers.is_empty());
        self.save()
    }

    pub fn set_grant(&mut self, plugin_id: &str, server_id: &str, granted: bool) -> Result<(), UserError> {
        if !valid_plugin_id(plugin_id) {
            return Err(UserError::new("mcp.pluginId", "That is not a plugin id."));
        }
        if self.server(server_id).is_none() {
            return Err(UserError::new("mcp.notFound", "That MCP server is no longer there."));
        }
        if granted {
            self.file.grants.entry(plugin_id.to_owned()).or_default().insert(server_id.to_owned());
        } else if let Some(servers) = self.file.grants.get_mut(plugin_id) {
            servers.remove(server_id);
            if servers.is_empty() {
                self.file.grants.remove(plugin_id);
            }
        }
        self.save()
    }

    pub fn clear_grants(&mut self, plugin_id: &str) -> Result<bool, UserError> {
        if self.file.grants.remove(plugin_id).is_none() {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    pub fn usable(&self, plugin_id: &str) -> Vec<&StoredServer> {
        let granted = self.file.grants.get(plugin_id);
        self.file.servers.iter().filter(|server| server.enabled && granted.is_some_and(|set| set.contains(&server.id))).collect()
    }

    pub fn field_values(&self, vault: &dyn Vault, server: &StoredServer, kind: FieldKind) -> Result<BTreeMap<String, String>, UserError> {
        let fields = match kind {
            FieldKind::Env => &server.env,
            FieldKind::Header => &server.headers,
        };
        let mut values = BTreeMap::new();
        for field in fields {
            let value = if field.secret {
                vault.get(&self.vault_service, &vault_name(&server.id, kind, &field.name)).map_err(credential::read)?.unwrap_or_default()
            } else {
                field.value.clone().unwrap_or_default()
            };
            values.insert(field.name.clone(), value);
        }
        Ok(values)
    }

    pub fn record(&mut self, entry: McpAuditEntry) {
        self.audit.push_front(entry);
        self.audit.truncate(AUDIT_LIMIT);
    }

    pub fn audit(&self, plugin_id: Option<&str>) -> Vec<McpAuditEntry> {
        self.audit.iter().filter(|entry| plugin_id.is_none_or(|id| entry.plugin_id == id)).cloned().collect()
    }

    pub fn has_same(&self, transport: McpTransport, command: Option<&str>, args: &[String], url: Option<&str>) -> bool {
        self.file.servers.iter().any(|server| server.transport == transport && server.command.as_deref() == command && server.args == args && server.url.as_deref() == url)
    }
}
