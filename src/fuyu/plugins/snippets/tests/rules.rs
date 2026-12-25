use snippets::{Rules, expand, file_name, label, normalize, offered, parse, sites};

const AT: i64 = 1_794_233_100_000;

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|one| (*one).to_owned()).collect()
}

#[test]
fn addresses_get_a_scheme_and_only_web_ones_count() {
    assert_eq!(normalize("example.com/a").as_deref(), Some("https://example.com/a"));
    assert_eq!(normalize(" https://GitHub.com/x ").as_deref(), Some("https://github.com/x"));
    assert_eq!(normalize("http://localhost:5173/").as_deref(), Some("http://localhost:5173/"));
    for bad in ["ftp://example.com", "not a link", "intranet/page", "", "http://[::1]/"] {
        assert_eq!(normalize(bad), None, "{bad}");
    }
    assert_eq!(normalize(&format!("https://a.com/{}", "x".repeat(3_000))), None);
}

#[test]
fn the_same_address_written_two_ways_becomes_one() {
    for (written, kept) in [
        ("HTTPS://Example.com", "https://example.com/"),
        ("https://example.com:443/a", "https://example.com/a"),
        ("http://example.com:80", "http://example.com/"),
        ("https://example.com:8443/", "https://example.com:8443/"),
        ("https://example.com/a/./b/../c", "https://example.com/a/c"),
        ("https://example.com/中 ", "https://example.com/%E4%B8%AD"),
        ("https://example.com?q=中#段", "https://example.com/?q=%E4%B8%AD#%E6%AE%B5"),
        ("https://me@example.com/a%20b", "https://me@example.com/a%20b"),
    ] {
        assert_eq!(normalize(written).as_deref(), Some(kept), "{written}");
    }
}

#[test]
fn sites_keep_only_the_host() {
    let written = words(&["https://www.Google.com/search?q=1", "*.github.com", "user@host.io:8080", "google.com", " "]);
    assert_eq!(sites(&written), ["google.com", "github.com", "host.io"]);
    let line = words(&["https://www.GitHub.com/x, *.example.org；a.io\n a.io"]);
    assert_eq!(sites(&line), ["github.com", "example.org", "a.io"]);
}

#[test]
fn copied_links_are_offered_unless_a_rule_says_no() {
    let any = Rules::default();
    assert_eq!(offered("https://news.example.org/1", &any).as_deref(), Some("https://news.example.org/1"));
    assert_eq!(offered(" example.org/a ", &any).as_deref(), Some("https://example.org/a"));
    assert!(offered("example.com:8080/x", &any).is_some());
    for text in ["hello", "hello world.com", "localhost", "http://localhost", "readme.md", "1.2.3", "a_b.com", ""] {
        assert_eq!(offered(text, &any), None, "{text}");
    }
    let web = Rules { web_only: true, ..Rules::default() };
    assert_eq!(offered("example.org/a", &web), None);
    assert!(offered("HTTP://example.org/a", &web).is_some());
    let blocked = Rules { blocked: words(&["google.com"]), ..Rules::default() };
    assert_eq!(offered("https://mail.google.com/x", &blocked), None);
    assert_eq!(offered("https://www.google.com/x", &blocked), None);
    assert!(offered("https://notgoogle.com", &blocked).is_some());
    let only = Rules { only: words(&["a.com"]), ..Rules::default() };
    assert_eq!(offered("https://b.com", &only), None);
    assert!(offered("https://x.a.com", &only).is_some());
}

#[test]
fn a_link_is_named_by_its_host_and_path() {
    assert_eq!(label("https://www.github.com/"), "github.com");
    assert_eq!(label("https://github.com/TixXin/fuyu/issues/1?tab=x"), "github.com › TixXin/fuyu › issues/1");
}

#[test]
fn variables_are_filled_in() {
    assert_eq!(expand("{date} {time} {weekday} [{clipboard}] {{date}}", AT, "x"), "2026-11-09 14:05 周一 [x] {date}");
    assert_eq!(expand("{datetime}", AT, ""), "2026-11-09 14:05");
    assert_eq!(expand("{clipboard}", AT, "{date}"), "{date}");
    assert_eq!(expand("{{ {clipboard} }}", AT, "a\u{0}b\u{1}{{"), "{ a\u{0}b\u{1}{{ }");
    assert_eq!(expand("no vars", AT, ""), "no vars");
    assert_eq!(expand("{date} {weekday}", 0, ""), "1970-01-01 周四");
}

#[test]
fn imports_read_our_export_a_bare_list_or_plain_lines() {
    let pair = |url: &str, title: &str| (url.to_owned(), title.to_owned());
    let ours = parse(r#"{"app":"fuyu-links","links":[{"url":"https://a.com","title":"A"}]}"#);
    assert_eq!(ours, [pair("https://a.com", "A")]);
    let list = parse(r#"["https://b.com", {"url":"https://c.com"}]"#);
    assert_eq!(list, [pair("https://b.com", ""), pair("https://c.com", "")]);
    let lines = parse("https://d.com\n  not a link\nhttp://e.com/x  \n");
    assert_eq!(lines, [pair("https://d.com", ""), pair("http://e.com/x", "")]);
    assert!(parse("nothing here").is_empty());
}

#[test]
fn exported_files_are_named_by_the_local_time() {
    assert_eq!(file_name(AT, 1), "fuyu-links-2026-11-09-1405.json");
    assert_eq!(file_name(AT, 2), "fuyu-links-2026-11-09-1405 (2).json");
}
