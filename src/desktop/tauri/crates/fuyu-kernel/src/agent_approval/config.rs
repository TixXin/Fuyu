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
}

fn preferred_port() -> u16 {
    PREFERRED_PORT
}

fn parse(path: &Path) -> Option<ApprovalConfig> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

pub fn renew_config(path: &Path, own_port: impl FnOnce(u16) -> u16) -> Result<ApprovalConfig, String> {
    let saved = parse(path);
    let port = own_port(saved.as_ref().map(|config| config.port).filter(|&port| port != 0).unwrap_or(PREFERRED_PORT));
    let renewed = ApprovalConfig { port, token: generate_token()? };
    let Err(error) = save_config(path, &renewed) else { return Ok(renewed) };
    let kept = saved.filter(|config| config.port == port && is_valid_token(&config.token)).ok_or_else(|| error.clone())?;
    eprintln!("kept the last approval token: {error}");
    Ok(kept)
}

pub fn read_config(path: &Path) -> Option<ApprovalConfig> {
    parse(path).filter(|config| config.port != 0 && is_valid_token(&config.token))
}

pub fn save_config(path: &Path, config: &ApprovalConfig) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|error| format!("Could not create {}: {error}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(config).map_err(|error| error.to_string())?;
    fuyu_base::fs_write::replace_private_file(path, text.as_bytes())
        .map_err(|error| format!("Could not write {}: {error}", path.display()))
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
