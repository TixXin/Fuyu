use bookmarks::model::{
    Bookmark, Browser, MAX_DEPTH, MAX_ROWS, civil_from_days, chrome_time, fit_and_group, highlight_spans, host_of, is_profile_dir,
    is_web_link, markdown_link, profile_roots, search_indices,
};
use bookmarks::parse::parse_bookmarks_paced;
use fuyu_system_base::timer::{FakeTimer, Pace};
use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

const SAMPLE: &str = include_str!("samples/chrome-bookmarks.json");

fn parse_bookmarks(text: &str, browser: Browser, profile: &str) -> Vec<Bookmark> {
    let mut pace = Pace::new(Arc::new(FakeTimer::default()));
    let mut work = pin!(parse_bookmarks_paced(text.as_bytes(), browser, profile, &mut pace));
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(found) = work.as_mut().poll(&mut context) {
            return found;
        }
    }
}

fn search_bookmarks(items: &[Bookmark], query: &str) -> Vec<Bookmark> {
    search_indices(items, query).into_iter().map(|(idx, _)| items[idx].clone()).collect()
}

#[test]
fn parses_sample_chromium_file_and_skips_non_web_links() {
    let items = parse_bookmarks(SAMPLE, Browser::Chrome, "Default");
    let summary: Vec<(&str, &[String])> = items.iter().map(|b| (b.title.as_str(), b.folder.as_slice())).collect();
    assert_eq!(
        summary,
        vec![
            ("Fuyu docs", &[][..]),
            ("Issue tracker", &["Work".to_owned()][..]),
            ("https://www.example.com/x", &[][..]),
        ]
    );
    assert_eq!(items[0].id, "chrome:Default:a");
    let added = items[0].added_at.expect("chrome timestamp");
    assert_eq!(civil_from_days(added.div_euclid(86_400_000)), (2024, 9, 5));
}

#[test]
fn handles_children_before_name_and_unicode_escapes() {
    let raw = r#"{
        "roots": {
            "bookmark_bar": {
                "children": [
                    {
                        "children": [
                            {
                                "url": "https://rust-lang.org/",
                                "name": "\u4e2d\u6587 \uD83D\uDE80 \"Quote\"",
                                "type": "url",
                                "id": "42"
                            }
                        ],
                        "name": "\u5de5\u4f5c",
                        "type": "folder"
                    }
                ],
                "name": "Bookmarks bar",
                "type": "folder"
            }
        }
    }"#;
    let items = parse_bookmarks(raw, Browser::Edge, "Profile 1");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "中文 🚀 \"Quote\"");
    assert_eq!(items[0].folder, vec!["工作"]);
    assert_eq!(items[0].id, "edge:Profile 1:42");
}

#[test]
fn enforces_depth_limit_40_and_excludes_root_names() {
    let mut json = String::from(r#"{"roots":{"bookmark_bar":{"type":"folder","name":"Root","children":["#);
    for level in 1..=41 {
        json.push_str(&format!(
            r#"{{"type":"folder","name":"L{level}","children":[{{"type":"url","guid":"u{level}","name":"At{level}","url":"https://example.com/{level}"}},"#
        ));
    }
    json.push_str(r#"{"type":"url","guid":"u42","name":"TooDeep","url":"https://example.com/42"}"#);
    for _ in 1..=41 {
        json.push_str("]}");
    }
    json.push_str("]}}}");

    let items = parse_bookmarks(&json, Browser::Chrome, "Default");
    let titles: Vec<&str> = items.iter().map(|b| b.title.as_str()).collect();
    assert!(titles.contains(&"At1"));
    assert!(titles.contains(&"At39"));
    assert!(!titles.contains(&"At40"));
    assert!(!titles.contains(&"TooDeep"));
    let deepest = items.iter().find(|b| b.title == "At39").expect("depth 40 bookmark");
    assert_eq!(deepest.folder.len(), MAX_DEPTH - 1);
    assert_eq!(deepest.folder[0], "L1");
    assert_eq!(deepest.folder[38], "L39");
}

#[test]
fn rejects_invalid_json_and_trailing_garbage() {
    assert!(parse_bookmarks("{not json", Browser::Edge, "Default").is_empty());
    assert!(parse_bookmarks("[]", Browser::Edge, "Default").is_empty());
    assert!(parse_bookmarks(r#"{"roots":{}} trailing"#, Browser::Edge, "Default").is_empty());
    assert!(parse_bookmarks(r#"{"roots":{"bookmark_bar":{"children":[{"type":"url","url":"https://a.com",}]}}}"#, Browser::Chrome, "Default").is_empty());
}

#[test]
fn validates_web_links_and_extracts_hosts() {
    assert!(is_web_link("https://example.com"));
    assert!(is_web_link("http://localhost:3000/a?b=1#c"));
    assert!(is_web_link("HTTPS://www.Example.COM:8443/path"));
    assert!(is_web_link("http://[::1]:8080/test"));
    assert!(!is_web_link("javascript:alert(1)"));
    assert!(!is_web_link("chrome://settings"));
    assert!(!is_web_link("file:///C:/secret.txt"));
    assert!(!is_web_link("ftp://files.example.com"));
    assert!(!is_web_link("https://"));
    assert!(!is_web_link("https://bad host.com"));
    assert!(!is_web_link("https://example.com:99999/x"));
    assert!(!is_web_link("https://example.com:abc/x"));

    assert_eq!(host_of("https://www.example.com/x"), "example.com");
    assert_eq!(host_of("http://WWW.Docs.Example.com:8080/p"), "docs.example.com:8080");
    assert_eq!(host_of("https://user@www.site.org/a"), "site.org");
}

#[test]
fn profile_roots_and_profile_dir_rules() {
    let win = profile_roots("windows", Some("C:\\Users\\a"), Some("C:\\Users\\a\\AppData\\Local"));
    assert_eq!(win.len(), 3);
    assert_eq!(win[0], (Browser::Chrome, "C:/Users/a/AppData/Local/Google/Chrome/User Data".into()));
    assert_eq!(win[1], (Browser::Edge, "C:/Users/a/AppData/Local/Microsoft/Edge/User Data".into()));
    assert_eq!(win[2], (Browser::Brave, "C:/Users/a/AppData/Local/BraveSoftware/Brave-Browser/User Data".into()));

    assert!(profile_roots("windows", Some("C:/Users/a"), None).is_empty());

    let mac = profile_roots("macos", Some("/Users/a"), None);
    assert_eq!(mac.len(), 3);
    assert_eq!(mac[0], (Browser::Chrome, "/Users/a/Library/Application Support/Google/Chrome".into()));
    assert_eq!(mac[1], (Browser::Edge, "/Users/a/Library/Application Support/Microsoft Edge".into()));
    assert_eq!(mac[2], (Browser::Brave, "/Users/a/Library/Application Support/BraveSoftware/Brave-Browser".into()));

    assert!(profile_roots("linux", Some("/home/a"), Some("/home/a/.local")).is_empty());

    assert!(is_profile_dir("Default"));
    assert!(is_profile_dir("Profile 1"));
    assert!(is_profile_dir("Profile 23"));
    assert!(!is_profile_dir("System Profile"));
    assert!(!is_profile_dir("Guest Profile"));
    assert!(!is_profile_dir("Profile "));
    assert!(!is_profile_dir("Profile a"));
}

#[test]
fn search_ranks_title_first_and_requires_every_word() {
    let items = parse_bookmarks(SAMPLE, Browser::Chrome, "Default");
    let titles = |q: &str| search_bookmarks(&items, q).into_iter().map(|b| b.title).collect::<Vec<_>>();
    assert_eq!(titles("issue"), vec!["Issue tracker"]);
    assert_eq!(titles("fuyu"), vec!["Fuyu docs", "Issue tracker"]);
    assert_eq!(titles("work tracker"), vec!["Issue tracker"]);
    assert!(titles("nothing here").is_empty());

    let tie = vec![
        Bookmark {
            id: "1".into(),
            title: "Docs old".into(),
            url: "https://a.example".into(),
            folder: vec![],
            browser: Browser::Chrome,
            profile: "Default".into(),
            added_at: Some(1_000),
        },
        Bookmark {
            id: "2".into(),
            title: "Docs new".into(),
            url: "https://b.example".into(),
            folder: vec![],
            browser: Browser::Chrome,
            profile: "Default".into(),
            added_at: Some(2_000),
        },
    ];
    assert_eq!(search_bookmarks(&tie, "docs")[0].id, "2");
}

#[test]
fn fit_and_group_caps_rows_skips_huge_and_orders_browsers() {
    let mut all = Vec::new();
    let huge_url = format!("https://huge.example/{}", "x".repeat(300_000));
    all.push(Bookmark {
        id: "huge".into(),
        title: "Huge".into(),
        url: huge_url,
        folder: vec![],
        browser: Browser::Chrome,
        profile: "Default".into(),
        added_at: Some(9_999_999),
    });
    for i in 0..320 {
        let browser = match i % 3 {
            0 => Browser::Brave,
            1 => Browser::Edge,
            _ => Browser::Chrome,
        };
        all.push(Bookmark {
            id: format!("b{i}"),
            title: format!("Item {i}"),
            url: format!("https://example.com/{i}"),
            folder: vec![],
            browser,
            profile: "Default".into(),
            added_at: Some(1_000 + i as i64),
        });
    }
    let ranked = search_indices(&all, "");
    let fitted = fit_and_group(&all, &ranked);
    assert_eq!(fitted.order.len(), MAX_ROWS);
    assert!(fitted.capped);
    assert!(!fitted.order.iter().any(|&idx| all[idx].id == "huge"));
    let browsers: Vec<Browser> = fitted.groups.iter().map(|(b, _)| *b).collect();
    assert_eq!(browsers, vec![Browser::Chrome, Browser::Edge, Browser::Brave]);
    let sum: u32 = fitted.groups.iter().map(|(_, n)| *n).sum();
    assert_eq!(sum as usize, fitted.order.len());
}

#[test]
fn markdown_link_strips_brackets_and_escapes_parens() {
    let normal = Bookmark {
        id: "1".into(),
        title: "[Docs] Rust [Guide]".into(),
        url: "https://doc.rust-lang.org/book/".into(),
        folder: vec![],
        browser: Browser::Chrome,
        profile: "Default".into(),
        added_at: None,
    };
    assert_eq!(markdown_link(&normal), "[Docs Rust Guide](https://doc.rust-lang.org/book/)");

    let wiki = Bookmark {
        id: "2".into(),
        title: "Rust (language)".into(),
        url: "https://en.wikipedia.org/wiki/Rust_(programming_language)".into(),
        folder: vec![],
        browser: Browser::Chrome,
        profile: "Default".into(),
        added_at: None,
    };
    assert_eq!(markdown_link(&wiki), "[Rust (language)](https://en.wikipedia.org/wiki/Rust_%28programming_language%29)");
}

#[test]
fn chrome_time_and_calendar_days() {
    assert_eq!(chrome_time("0"), None);
    assert_eq!(chrome_time(""), None);
    assert_eq!(chrome_time("abc"), None);
    let nov20 = 1_795_132_800_000_i64;
    assert_eq!(civil_from_days(nov20 / 86_400_000), (2026, 11, 20));
}

#[test]
fn duplicate_urls_keep_unique_ids_and_highlight_handles_cjk() {
    let raw = r#"{"roots":{"bookmark_bar":{"type":"folder","name":"Bar","children":[
        {"type":"url","name":"One","url":"https://dup.example/a"},
        {"type":"url","name":"Two","url":"https://dup.example/a"}
    ]}}}"#;
    let items = parse_bookmarks(raw, Browser::Chrome, "Default");
    assert_eq!(items.len(), 2);
    assert_ne!(items[0].id, items[1].id);

    let spans = highlight_spans("浮屿 Fuyu 文档", "fuyu 文档");
    let rebuilt: String = spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(rebuilt, "浮屿 Fuyu 文档");
    assert!(spans.iter().any(|s| s.mark && s.text == "Fuyu"));
    assert!(spans.iter().any(|s| s.mark && s.text == "文档"));
}
