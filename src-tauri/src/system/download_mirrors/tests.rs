use tauri::Url;

use super::config::{DIRECT, SITE};
use super::*;

fn probed(id: &str, ok: bool, latency_ms: Option<u64>) -> MirrorProbeResult {
    MirrorProbeResult {
        id: id.to_owned(),
        ok,
        latency_ms,
        status: ok.then_some(200),
        error: (!ok).then_some("timeout".to_owned()),
        checked_at: 1_700_000_000_000,
    }
}

#[test]
fn github_urls_get_all_mirrors_in_default_order() {
    let url = "https://github.com/o/r/releases/download/v1/a.plugin";
    let list = resolve_sources(url, &GithubMirrorSettings::default());
    let names: Vec<_> = list.iter().map(|source| source.name).collect();
    assert_eq!(names, ["GitHub", "gh-proxy.org", "gh-proxy.com", "ghproxy.net", "ghfast.top", "hk.gh-proxy.org"]);
    assert_eq!(list[1].url, format!("https://gh-proxy.org/{url}"));
    assert_eq!(list[2].url, format!("https://gh-proxy.com/{url}"));
    assert_eq!(resolve_sources("https://raw.githubusercontent.com/o/r/main/index.json", &GithubMirrorSettings::default()).len(), 6);
}

#[test]
fn disabled_acceleration_uses_direct_github_only() {
    let url = "https://github.com/o/r/releases/download/v1/a.plugin";
    let settings = GithubMirrorSettings {
        enabled: false,
        mode: MirrorMode::Fixed,
        fixed_id: Some("gh-proxy.com".to_owned()),
        probed: vec![probed("gh-proxy.org", true, Some(50))],
    };
    assert_eq!(resolve_sources(url, &settings), vec![Source { name: DIRECT, url: url.to_string() }]);
}

#[test]
fn auto_mode_sorts_by_probe_latency_and_puts_failures_last() {
    let url = "https://github.com/o/r/releases/download/v1/a.plugin";
    let settings = normalize_settings(GithubMirrorSettings {
        enabled: true,
        mode: MirrorMode::Auto,
        fixed_id: None,
        probed: vec![
            probed("GitHub", true, Some(420)),
            probed("ghfast.top", false, None),
            probed("gh-proxy.com", true, Some(95)),
            probed("hk.gh-proxy.org", true, Some(180)),
        ],
    });
    let names: Vec<_> = resolve_sources(url, &settings).into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["gh-proxy.com", "hk.gh-proxy.org", "GitHub", "gh-proxy.org", "ghproxy.net", "ghfast.top"]);
}

#[test]
fn fixed_mode_puts_chosen_site_first_and_keeps_ordered_fallbacks() {
    let url = "https://github.com/o/r/releases/download/v1/a.plugin";
    let settings = normalize_settings(GithubMirrorSettings {
        enabled: true,
        mode: MirrorMode::Fixed,
        fixed_id: Some("ghproxy.net".to_owned()),
        probed: vec![
            probed("gh-proxy.org", true, Some(120)),
            probed("GitHub", false, None),
        ],
    });
    let names: Vec<_> = resolve_sources(url, &settings).into_iter().map(|s| s.name).collect();
    assert_eq!(names[0], "ghproxy.net");
    assert_eq!(names[1], "gh-proxy.org");
    assert_eq!(*names.last().unwrap(), "GitHub");
    assert_eq!(names.len(), 6);
}

#[test]
fn unknown_fixed_site_falls_back_to_first_builtin_mirror() {
    let settings = normalize_settings(GithubMirrorSettings {
        enabled: true,
        mode: MirrorMode::Fixed,
        fixed_id: Some("evil.example.com".to_owned()),
        probed: Vec::new(),
    });
    assert_eq!(settings.fixed_id.as_deref(), Some("gh-proxy.org"));
}

#[test]
fn other_hosts_only_use_the_direct_source() {
    let defaults = GithubMirrorSettings::default();
    assert_eq!(resolve_sources("https://example.com/github.com/a", &defaults).len(), 1);
    assert_eq!(resolve_sources("http://github.com/o/r", &defaults).len(), 1);
    assert_eq!(resolve_sources("https://api.github.com/repos/o/r", &defaults).len(), 1);
}

#[test]
fn shipped_manifest_endpoints_are_covered_by_the_mirror_pool() {
    let config: serde_json::Value = serde_json::from_str(include_str!("../../../tauri.conf.json")).unwrap();
    let endpoints: Vec<String> = config["plugins"]["updater"]["endpoints"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|value| value.as_str().map(str::to_string))
        .collect();
    let github: Vec<String> = endpoints.iter().filter(|url| !url.starts_with("https://fuyu.tix.xin/")).cloned().collect();
    let pool: Vec<String> = resolve_sources(&github[0], &GithubMirrorSettings::default())
        .into_iter()
        .map(|source| source.url)
        .collect();
    for shipped in &github {
        assert!(pool.contains(shipped), "shipped endpoint {shipped} must remain in mirror pool");
    }
}

#[test]
fn apply_to_endpoints_preserves_site_and_applies_policy_to_github() {
    let configured: Vec<Url> = [
        "https://fuyu.tix.xin/api/update/stable/latest.json",
        "https://github.com/TixXin/Fuyu/releases/latest/download/latest.json",
        "https://ghfast.top/https://github.com/TixXin/Fuyu/releases/latest/download/latest.json",
    ]
    .iter()
    .map(|url| Url::parse(url).unwrap())
    .collect();

    let direct_only = apply_to_endpoints(&configured, &GithubMirrorSettings { enabled: false, ..Default::default() });
    let direct_urls: Vec<_> = direct_only.iter().map(Url::as_str).collect();
    assert_eq!(direct_urls, [
        "https://fuyu.tix.xin/api/update/stable/latest.json",
        "https://github.com/TixXin/Fuyu/releases/latest/download/latest.json",
    ]);

    let fixed = apply_to_endpoints(
        &configured,
        &GithubMirrorSettings {
            enabled: true,
            mode: MirrorMode::Fixed,
            fixed_id: Some("gh-proxy.org".to_owned()),
            probed: Vec::new(),
        },
    );
    assert_eq!(fixed[0].as_str(), "https://fuyu.tix.xin/api/update/stable/latest.json");
    assert_eq!(fixed[1].as_str(), "https://gh-proxy.org/https://github.com/TixXin/Fuyu/releases/latest/download/latest.json");
}

#[test]
fn settings_round_trip_through_disk_file() {
    let dir = std::env::temp_dir().join(format!("fuyu-mirrors-test-{}", std::process::id()));
    let path = dir.join(FILE_NAME);
    let saved = normalize_settings(GithubMirrorSettings {
        enabled: true,
        mode: MirrorMode::Fixed,
        fixed_id: Some("gh-proxy.com".to_owned()),
        probed: vec![probed("gh-proxy.com", true, Some(88))],
    });
    save_file(&path, &saved).unwrap();
    assert_eq!(load_file(&path), saved);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn site_downloads_stay_direct() {
    let url = "https://fuyu.tix.xin/files/2820eb98473c6456/Fuyu_0.3.11_x64-setup.exe";
    assert_eq!(resolve_sources(url, &GithubMirrorSettings::default()), vec![Source { name: SITE, url: url.to_string() }]);
}

#[test]
fn the_first_working_source_wins_and_failures_are_kept() {
    let url = "https://github.com/o/r/a";
    let result = tauri::async_runtime::block_on(first_success(url, |source| async move {
        if source.name == "gh-proxy.com" {
            Ok(source.url)
        } else if source.name == DIRECT {
            Err(Failure::new(FailureKind::Timeout, "timed out"))
        } else {
            Err(Failure::new(FailureKind::Unreachable, "refused"))
        }
    }));
    assert_eq!(result, Ok((format!("https://gh-proxy.com/{url}"), "gh-proxy.com")));
}

#[test]
fn exhaustion_reports_the_most_telling_failure() {
    let failed = tauri::async_runtime::block_on(first_success::<(), _, _>("https://github.com/o/r/a", |source| async move {
        let kind = if source.name == "ghfast.top" { FailureKind::Invalid } else { FailureKind::Timeout };
        Err(Failure::new(kind, "x"))
    }))
    .unwrap_err();
    assert_eq!(failed.kind(), FailureKind::Invalid);
    assert_eq!(failed.tried(), "GitHub, gh-proxy.org, gh-proxy.com, ghproxy.net, ghfast.top, hk.gh-proxy.org");
    assert_eq!(failed.to_user_error("InfLink-rs").code(), "download.checksum");
    let unreachable = Exhausted { attempts: vec![(DIRECT, Failure::new(FailureKind::Unreachable, "dns"))] };
    assert_eq!(unreachable.to_user_error("x").code(), "download.unreachable");
}
