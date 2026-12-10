use std::{collections::BTreeSet, path::Path};

use serde::Serialize;
use serde_json::Value;

const MARKET_DATA_DIR: &str = "data";
const MARKET_FEATURE_DIR: &str = "updater";
const MARKET_INDEX_FILE: &str = "index.v3.json";
const PACKAGES_DIR: &str = "packages";
const GITHUB_PREFIXES: &[&str] = &["io.github.", "com.github."];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum LegacyMarketState {
    Switched,
    Listed,
    Unlisted,
    Unknown,
}

fn is_name_part(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

pub(crate) fn v3_candidate(v2_id: &str) -> Option<String> {
    let lower = v2_id.trim().to_ascii_lowercase();
    let rest = GITHUB_PREFIXES.iter().find_map(|prefix| lower.strip_prefix(prefix))?;
    let (owner, _) = rest.split_once('.')?;
    let (_, name) = rest.rsplit_once('.')?;
    (is_name_part(owner) && is_name_part(name)).then(|| format!("@{owner}/{name}"))
}

pub(crate) fn read_market_names(v3_dir: &Path) -> Option<BTreeSet<String>> {
    let path = v3_dir.join(MARKET_DATA_DIR).join(MARKET_FEATURE_DIR).join(MARKET_INDEX_FILE);
    let text = std::fs::read_to_string(path).ok()?;
    let doc = serde_json::from_str::<Value>(&text).ok()?;
    let plugins = doc.get("plugins")?.as_array()?;
    Some(
        plugins
            .iter()
            .filter_map(|plugin| plugin.get("name").and_then(Value::as_str))
            .map(str::to_owned)
            .collect(),
    )
}

pub(crate) fn is_package_installed(v3_dir: &Path, v3_id: &str) -> bool {
    let Some((scope, name)) = v3_id.split_once('/') else { return false };
    if !scope.starts_with('@') || name.is_empty() || name.contains('/') {
        return false;
    }
    let manifest = v3_dir.join(PACKAGES_DIR).join(scope.to_ascii_lowercase()).join(name).join("package.json");
    let Ok(text) = std::fs::read_to_string(manifest) else { return false };
    serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|pkg| pkg.get("name").and_then(Value::as_str).map(|found| found == v3_id))
        .unwrap_or(false)
}

pub(crate) fn classify(
    v3_dir: &Path,
    yml_text: &str,
    market: Option<&BTreeSet<String>>,
    v2_id: &str,
) -> (Option<String>, LegacyMarketState) {
    let missing = if market.is_some() { LegacyMarketState::Unlisted } else { LegacyMarketState::Unknown };
    let Some(candidate) = v3_candidate(v2_id) else { return (None, missing) };
    let installed = is_package_installed(v3_dir, &candidate);
    if installed && super::v2_migration::yml_contains_id(yml_text, &candidate) {
        return (Some(candidate), LegacyMarketState::Switched);
    }
    if installed || market.is_some_and(|names| names.contains(&candidate)) {
        return (Some(candidate), LegacyMarketState::Listed);
    }
    (None, missing)
}
