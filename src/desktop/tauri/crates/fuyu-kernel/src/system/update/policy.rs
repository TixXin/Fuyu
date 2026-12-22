use reqwest::Url;
use semver::Version;

use crate::system::download_mirrors;

fn parse(version: &str) -> Option<Version> {
    let trimmed = version.trim();
    Version::parse(trimmed.strip_prefix('v').unwrap_or(trimmed)).ok()
}

pub fn is_newer(current: &str, remote: &str) -> bool {
    match (parse(current), parse(remote)) {
        (Some(current), Some(remote)) => remote > current,
        _ => false,
    }
}

pub fn offered_on_channel(channel: &str, current: &str, remote: &str) -> bool {
    if !is_newer(current, remote) {
        return false;
    }
    match channel {
        "stable" => parse(remote).is_some_and(|remote| remote.pre.is_empty()),
        "beta" => true,
        _ => false,
    }
}

pub fn manifest_endpoints(configured: &[Url]) -> Vec<Url> {
    let mut official: Vec<Url> = Vec::new();
    for endpoint in configured {
        let Ok(parsed) = Url::parse(download_mirrors::strip_mirror_prefix(endpoint.as_str())) else {
            continue;
        };
        if parsed.scheme() == "https" && !official.contains(&parsed) {
            official.push(parsed);
        }
    }
    official
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;
