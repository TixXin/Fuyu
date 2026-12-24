use github_issues::model::{interval_minutes, issues_url, labels, parse_repo, read_page, time_ms};

#[test]
fn a_repository_is_read_from_its_name_or_a_github_link() {
    for written in [
        "TixXin/fuyu",
        "  TixXin/fuyu/ ",
        "https://github.com/TixXin/fuyu.git",
        "github.com/TixXin/fuyu/issues/3?q=1",
        "HTTPS://WWW.GitHub.com/TixXin/fuyu#readme",
    ] {
        assert_eq!(parse_repo(written).as_deref(), Some("TixXin/fuyu"), "{written}");
    }
    for written in ["", "fuyu", "a/b/c", "../..", "a/..", "中/文", "https://example.com/a/b", "a b/c"] {
        assert_eq!(parse_repo(written), None, "{written}");
    }
}

#[test]
fn labels_and_the_request_address_are_escaped() {
    assert_eq!(labels(" bug, help wanted ,Bug,, "), ["bug", "help wanted"]);
    let url = issues_url("a/b", "updated", &labels("help wanted,中"), 2);
    assert_eq!(
        url,
        "https://api.github.com/repos/a/b/issues?state=open&sort=updated&direction=desc&per_page=50&labels=help%20wanted,%E4%B8%AD&page=2"
    );
}

#[test]
fn twenty_repositories_slow_the_interval_to_stay_within_the_hourly_budget() {
    assert_eq!(interval_minutes(15, 1), 15);
    assert_eq!(interval_minutes(15, 20), 24);
    assert_eq!(interval_minutes(1, 1), 5);
}

#[test]
fn github_times_and_pull_requests_are_read() {
    assert_eq!(time_ms("1970-01-01T00:00:01Z"), Some(1_000));
    assert_eq!(time_ms("2026-03-01T00:00:00Z"), Some(1_772_323_200_000));
    assert_eq!(time_ms("yesterday"), None);
    let page = read_page(
        r#"[{"number":2,"title":"t","user":null,"updated_at":"","comments":1,"html_url":"u","pull_request":{"url":"x"},
            "repository_url":"https://api.github.com/repos/New/Name"}]"#,
    )
    .unwrap();
    assert!(page.issues[0].pull);
    assert_eq!(page.repo.as_deref(), Some("New/Name"));
}
