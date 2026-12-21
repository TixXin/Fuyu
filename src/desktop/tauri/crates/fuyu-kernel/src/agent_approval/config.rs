use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

pub const CONFIG_FILE_NAME: &str = "agent-approval.json";
pub const PREFERRED_PORT: u16 = 47830;
const TOKEN_BYTES: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalConfig {
    #[serde(default = "preferred_port")]
    pub port: u16,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub signed_only: bool,
}

fn preferred_port() -> u16 {
    PREFERRED_PORT
}

impl Default for ApprovalConfig {
    fn default() -> Self {
        Self { port: PREFERRED_PORT, token: String::new(), signed_only: false }
    }
}

pub fn load_config(path: &Path) -> Result<(ApprovalConfig, bool), String> {
    let mut config = fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<ApprovalConfig>(text.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default();
    let mut changed = false;
    if !is_valid_token(&config.token) || !config.signed_only {
        config.token = generate_token()?;
        config.signed_only = true;
        changed = true;
    }
    if config.port == 0 {
        config.port = PREFERRED_PORT;
        changed = true;
    }
    Ok((config, changed))
}

pub fn read_config(path: &Path) -> Option<ApprovalConfig> {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<ApprovalConfig>(text.trim_start_matches('\u{feff}')).ok())
        .filter(|config| config.port != 0 && is_valid_token(&config.token))
}

pub fn save_config(path: &Path, config: &ApprovalConfig) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|error| format!("Could not create {}: {error}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(config).map_err(|error| error.to_string())?;
    fuyu_base::fs_write::replace_private_file(path, text.as_bytes())
        .map_err(|error| format!("Could not write {}: {error}", path.display()))
}

pub fn note_plaintext_use(path: &Path) -> Result<(), String> {
    let Some(mut config) = read_config(path) else { return Ok(()) };
    if !config.signed_only {
        return Ok(());
    }
    config.signed_only = false;
    save_config(path, &config)
}

fn generate_token() -> Result<String, String> {
    let mut bytes = [0u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(|error| format!("Could not create an access token: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub fn remote_token(token: &str, host: &str) -> String {
    Sha256::digest(format!("focusd-remote:{host}:{token}")).iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn is_valid_token(token: &str) -> bool {
    token.len() == TOKEN_BYTES * 2 && token.bytes().all(|byte| byte.is_ascii_hexdigit())
}
