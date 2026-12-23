use super::*;

fn urls(list: &[&str]) -> Vec<Url> {
    list.iter().filter_map(|url| Url::parse(url).ok()).collect()
}

#[test]
fn an_update_must_be_newer_than_the_installed_version() {
    assert!(is_newer("0.3.19", "0.3.20"));
    assert!(is_newer("0.3.19", "v0.4.0"));
    assert!(is_newer("0.4.0-beta.1", "0.4.0"));
    assert!(!is_newer("0.3.19", "0.3.19"));
    assert!(!is_newer("0.3.19", "0.3.11"));
    assert!(!is_newer("0.4.0", "0.4.0-beta.9"));
    assert!(!is_newer("0.3.19", "not-a-version"));
    assert!(!is_newer("garbage", "0.3.20"));
}

#[test]
fn an_older_or_equal_release_is_never_offered_on_any_channel() {
    for channel in ["stable", "beta"] {
        assert!(!offered_on_channel(channel, "0.3.19", "0.3.11"), "{channel}");
        assert!(!offered_on_channel(channel, "0.3.19", "0.3.19"), "{channel}");
        assert!(!offered_on_channel(channel, "0.4.0-beta.2", "0.4.0-beta.1"), "{channel}");
    }
}

#[test]
fn the_stable_channel_ignores_pre_releases() {
    assert!(offered_on_channel("stable", "0.3.19", "0.3.20"));
    assert!(!offered_on_channel("stable", "0.3.19", "0.4.0-beta.1"));
    assert!(!offered_on_channel("stable", "0.4.0-beta.1", "0.4.0-beta.2"));
    assert!(offered_on_channel("stable", "0.4.0-beta.1", "0.4.0"));
}

#[test]
fn the_beta_channel_takes_pre_releases_and_finals() {
    assert!(offered_on_channel("beta", "0.3.19", "0.4.0-beta.1"));
    assert!(offered_on_channel("beta", "0.4.0-beta.1", "0.4.0-beta.2"));
    assert!(offered_on_channel("beta", "0.4.0-beta.2", "0.4.0"));
    assert!(!offered_on_channel("nightly", "0.3.19", "0.3.20"));
}

#[test]
fn manifests_come_from_the_official_sources_only() {
    let configured = urls(&[
        "https://fuyu.tix.xin/api/update/stable/latest.json",
        "https://github.com/TixXin/fuyu/releases/latest/download/latest.json",
        "https://gh-proxy.org/https://github.com/TixXin/fuyu/releases/latest/download/latest.json",
        "https://gh-proxy.com/https://github.com/TixXin/fuyu/releases/latest/download/latest.json",
    ]);
    assert_eq!(
        manifest_endpoints(&configured),
        urls(&[
            "https://fuyu.tix.xin/api/update/stable/latest.json",
            "https://github.com/TixXin/fuyu/releases/latest/download/latest.json",
        ])
    );
}

#[test]
fn a_mirror_only_manifest_falls_back_to_github_itself() {
    let configured = urls(&["https://ghproxy.net/https://github.com/o/r/releases/latest/download/latest.json"]);
    assert_eq!(
        manifest_endpoints(&configured),
        urls(&["https://github.com/o/r/releases/latest/download/latest.json"])
    );
}

#[test]
fn the_shipped_config_reads_no_manifest_from_a_mirror() {
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../../../../../tauri.conf.json")).unwrap();
    let configured: Vec<Url> = config["plugins"]["updater"]["endpoints"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|value| value.as_str().and_then(|url| Url::parse(url).ok()))
        .collect();
    let official = manifest_endpoints(&configured);
    assert!(!official.is_empty());
    for endpoint in official {
        let host = endpoint.host_str().unwrap_or_default();
        assert!(host == "fuyu.tix.xin" || host == "github.com", "{endpoint}");
    }
}
