use image_host::model::{
    CopyFormat, HostConfig, Missing, SavedKeys, bucket_valid, clean_endpoint, clean_key,
    clean_prefix, clean_public_base, clean_region, clip_text, format_clock, key_id_valid,
    missing_of, normalize_config_value, object_key, object_target, parse_endpoint,
    public_base_valid, public_url, test_key, uses_path_style,
};
use serde_json::json;

#[test]
fn normalizes_config_on_the_way_in() {
    let input = json!({
        "endpoint": " https://abc123.r2.cloudflarestorage.com/ignored/path?x=1 ",
        "region": "Not a region!",
        "bucket": "shots",
        "prefix": "\\a/../b//./c/",
        "publicBase": "https://cdn.example.test/img///",
        "copyAs": "html",
        "pathStyle": "yes",
    });
    let config = normalize_config_value(&input, &HostConfig::default());
    assert_eq!(
        config,
        HostConfig {
            endpoint: "https://abc123.r2.cloudflarestorage.com".to_owned(),
            region: "auto".to_owned(),
            bucket: "shots".to_owned(),
            path_style: false,
            prefix: "a/b/c/".to_owned(),
            public_base: "https://cdn.example.test/img".to_owned(),
            copy_as: CopyFormat::Url,
        }
    );
}

#[test]
fn endpoint_rules_accept_https_and_local_http_and_reject_userinfo() {
    assert_eq!(clean_endpoint("https://s3.us-east-1.amazonaws.com:443/path"), "https://s3.us-east-1.amazonaws.com");
    assert_eq!(clean_endpoint("http://localhost:9000/bucket"), "http://localhost:9000");
    assert_eq!(clean_endpoint("http://127.0.0.1:9000/"), "http://127.0.0.1:9000");
    assert!(parse_endpoint("http://example.test").is_none());
    assert!(parse_endpoint("https://user:pass@s3.example.test").is_none());
    assert!(parse_endpoint("ftp://s3.example.test").is_none());
    assert_eq!(clean_endpoint("http://example.test"), "http://example.test");
}

#[test]
fn bucket_region_prefix_and_public_base_rules() {
    assert!(bucket_valid("shots"));
    assert!(bucket_valid("my.dotted-bucket-1"));
    assert!(!bucket_valid("ab"));
    assert!(!bucket_valid("Bad_Bucket"));
    assert!(!bucket_valid("a..b"));
    assert!(!bucket_valid("-abc"));
    assert!(!bucket_valid("abc-"));
    assert!(!bucket_valid(&"a".repeat(64)));

    assert_eq!(clean_region("AP-Northeast-1"), "ap-northeast-1");
    assert_eq!(clean_region(""), "auto");
    assert_eq!(clean_region("bad region!"), "auto");

    assert_eq!(clean_prefix(""), "");
    assert_eq!(clean_prefix("/.././"), "");
    assert_eq!(clean_prefix(r"\shots\\2026\"), "shots/2026/");
    let long_prefix = clean_prefix(&"a".repeat(150));
    assert_eq!(long_prefix.len(), 121);
    assert!(long_prefix.ends_with('/'));

    assert_eq!(clean_public_base("https://cdn.example.test/img///?q=1"), "https://cdn.example.test/img");
    assert_eq!(clean_public_base("http://localhost:9000/pub/"), "http://localhost:9000/pub");
    assert!(public_base_valid(""));
    assert!(public_base_valid("https://cdn.example.test"));
    assert!(public_base_valid("http://127.0.0.1:9000/pub"));
    assert!(!public_base_valid("not-a-url"));
}

#[test]
fn builds_virtual_host_path_style_and_auto_path_style_for_dotted_buckets() {
    let base = HostConfig {
        endpoint: "https://abc123.r2.cloudflarestorage.com".to_owned(),
        region: "auto".to_owned(),
        bucket: "shots".to_owned(),
        path_style: false,
        prefix: "fuyu/".to_owned(),
        public_base: "https://cdn.example.test/img".to_owned(),
        copy_as: CopyFormat::Url,
    };

    assert!(!uses_path_style(&base));
    let vh = object_target(&base, "x/截图 1.png").unwrap();
    assert_eq!(vh.url, "https://shots.abc123.r2.cloudflarestorage.com/x/%E6%88%AA%E5%9B%BE%201.png");
    assert_eq!(vh.host, "shots.abc123.r2.cloudflarestorage.com");

    let ps = object_target(&HostConfig { path_style: true, ..base.clone() }, "x/a.png").unwrap();
    assert_eq!(ps.url, "https://abc123.r2.cloudflarestorage.com/shots/x/a.png");

    let local = object_target(&HostConfig { endpoint: "http://localhost:9000".to_owned(), ..base.clone() }, "x/a.png").unwrap();
    assert_eq!(local.url, "http://localhost:9000/shots/x/a.png");

    let dotted = HostConfig { bucket: "team.shots".to_owned(), path_style: false, ..base.clone() };
    assert!(uses_path_style(&dotted));
    let dotted_target = object_target(&dotted, "x/a.png").unwrap();
    assert_eq!(dotted_target.url, "https://abc123.r2.cloudflarestorage.com/team.shots/x/a.png");

    assert_eq!(public_url(&base, "x/a b.png").as_deref(), Some("https://cdn.example.test/img/x/a%20b.png"));
    assert_eq!(
        public_url(&HostConfig { public_base: String::new(), ..base.clone() }, "x/a.png").as_deref(),
        Some("https://shots.abc123.r2.cloudflarestorage.com/x/a.png")
    );
    assert_eq!(
        public_url(&HostConfig { public_base: "bad-url".to_owned(), ..base }, "x/a.png").as_deref(),
        Some("https://shots.abc123.r2.cloudflarestorage.com/x/a.png")
    );
}

#[test]
fn missing_keys_cleaning_object_key_and_clip_text() {
    assert_eq!(
        missing_of(&HostConfig::default(), SavedKeys::default()),
        vec![Missing::Endpoint, Missing::Bucket, Missing::Keys]
    );
    assert_eq!(
        missing_of(
            &HostConfig {
                endpoint: "http://example.test".to_owned(),
                bucket: "shots".to_owned(),
                ..HostConfig::default()
            },
            SavedKeys { access_key_id: true, secret_access_key: true }
        ),
        vec![Missing::Endpoint]
    );
    assert_eq!(
        missing_of(
            &HostConfig {
                endpoint: "https://s3.example.test".to_owned(),
                bucket: "Bad_Bucket".to_owned(),
                ..HostConfig::default()
            },
            SavedKeys { access_key_id: true, secret_access_key: false }
        ),
        vec![Missing::Bucket, Missing::Keys]
    );

    assert_eq!(clean_key(" \u{feff}AK\u{200b}ID\r\n\t\u{2060}123\u{0007} "), "AKID123");
    assert!(key_id_valid("AKID123!~"));
    assert!(!key_id_valid(""));
    assert!(!key_id_valid("AKID中文"));
    assert!(!key_id_valid("AKID 123"));

    let local_ms = 1_795_165_507_000;
    assert_eq!(object_key("fuyu/", local_ms, "a1b2c3"), "fuyu/2026/11/20261120-090507-a1b2c3.png");
    assert_eq!(format_clock(local_ms), "11/20 09:05");
    assert_eq!(test_key("fuyu/"), "fuyu/fuyu-image-host-test.png");
    assert_eq!(test_key(""), "fuyu-image-host-test.png");

    assert_eq!(clip_text(CopyFormat::Url, "https://a.test/1.png"), "https://a.test/1.png");
    assert_eq!(clip_text(CopyFormat::Markdown, "https://a.test/1.png"), "![](https://a.test/1.png)");
}
