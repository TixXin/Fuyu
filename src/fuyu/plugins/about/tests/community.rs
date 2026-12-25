use std::sync::Arc;

use about::community::{
    COMMUNITY_COPY_KEY, COMMUNITY_PAGE_URL, CommunityPlatform, CommunitySource, community_url,
    groups_for_locale, is_expired, parse_community_list,
};
use about::{About, Act, COMMUNITY_PAGE, ImageStatus, ListStatus};
use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_plugin::api::UserAct;
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::Action;
use fuyu_plugin::{Plugin, Point, Surface};
use fuyu_system_base::blob::FakeBlob;
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_image::image::{FakeImage, Format, ImageV1};
use fuyu_system_input::clipboard::{ClipboardV1, Data, FakeClipboard};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_net::net::{Chunk, FakeNet, NetV1, Validators};
use serde_json::json;

const CARGO: &str = include_str!("../Cargo.toml");
const PNG_BYTES: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d];
const JPEG_BYTES: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46];

fn community_surface() -> Surface {
    Surface::new(Point::Settings, COMMUNITY_PAGE)
}

fn head(status: u16) -> Chunk {
    Chunk::Head {
        status,
        url: String::new(),
        headers: Vec::new(),
        not_modified: false,
        validators: Validators::default(),
    }
}

fn text_response(status: u16, body: &str) -> Vec<Chunk> {
    vec![head(status), Chunk::Text { text: body.to_owned() }, Chunk::End { bytes: body.len() as u64 }]
}

fn bytes_response(status: u16, raw: &[u8]) -> Vec<Chunk> {
    vec![
        head(status),
        Chunk::Bytes { data: STANDARD.encode(raw) },
        Chunk::End { bytes: raw.len() as u64 },
    ]
}

fn sample_list_json(expires_at: &str) -> String {
    json!({
        "version": 1,
        "groups": [
            {
                "id": "wechat-users",
                "platform": "wechat",
                "name": { "zh-CN": "Fuyu Users", "en": "Fuyu Users" },
                "qr": "wechat-group.png",
                "expiresAt": expires_at
            },
            {
                "id": "qq-users",
                "platform": "qq",
                "name": { "zh-CN": "Fuyu QQ", "en": "Fuyu QQ" },
                "qr": "qq-group.jpg",
                "number": "610594458",
                "link": "https://qm.qq.com/q/EDhCUUcPse"
            },
            {
                "id": "old-wechat",
                "platform": "wechat",
                "name": { "zh-CN": "Old Group", "en": "Old Group" },
                "qr": "old-group.png",
                "expiresAt": "2000-01-01"
            }
        ]
    })
    .to_string()
}

#[test]
fn texts_match_between_zh_and_en() {
    assert_texts(About::TEXT);
}

#[test]
fn parses_valid_community_list_and_drops_unsafe_entries() {
    let raw = json!({
        "version": 1,
        "groups": [
            { "id": "wechat", "platform": "wechat", "name": { "zh-CN": "Users", "en": "Users" }, "qr": "wechat-group.png", "expiresAt": "2026-11-25" },
            { "id": "escape", "platform": "wechat", "name": "Bad", "qr": "../../secret.png" },
            { "id": "http", "platform": "qq", "name": "Bad", "link": "http://example.com/join" },
            { "id": "script", "platform": "qq", "name": "Bad", "link": "javascript:alert(1)" },
            { "id": "nameless", "platform": "qq", "number": "123456" },
            { "id": "line-app", "platform": "line", "name": "Line", "link": "https://line.me/R/ti/g/abc", "locales": ["en"] },
            "junk"
        ]
    });
    let groups = parse_community_list(&raw).expect("valid version 1");
    let ids: Vec<&str> = groups.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(ids, ["wechat", "line-app"]);
    assert_eq!(groups[1].platform, CommunityPlatform::Other);
    assert_eq!(groups_for_locale(&groups, "zh-CN").len(), 1);
    assert_eq!(groups_for_locale(&groups, "en").len(), 2);
    assert!(parse_community_list(&json!({ "version": 2, "groups": [] })).is_none());
}

#[test]
fn expiry_stays_valid_through_day_and_expires_next_morning() {
    let groups = parse_community_list(&json!({
        "version": 1,
        "groups": [{ "id": "w", "platform": "wechat", "name": "Users", "qr": "w.png", "expiresAt": "2026-11-25" }]
    }))
    .unwrap();
    let end_of_day = 1_795_651_140_000u64;
    let next_morning = 1_795_651_200_000u64;
    assert!(!is_expired(&groups[0], end_of_day));
    assert!(is_expired(&groups[0], next_morning));
}

#[test]
fn fetches_from_raw_first_and_skips_expired_qr_images() {
    let net = Arc::new(FakeNet::default());
    let fs = Arc::new(FakeFs::default());
    net.answer(text_response(200, &sample_list_json("2099-12-31")));
    net.answer(bytes_response(200, PNG_BYTES));
    net.answer(bytes_response(200, JPEG_BYTES));

    let mut fake = Fake::<About>::new()
        .manifest(CARGO)
        .serve::<NetV1>(net.clone())
        .serve::<FsV1>(fs.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();

    let surface = community_surface();
    fake.show(&surface);

    assert_eq!(fake.plugin().list_status, ListStatus::Ready);
    assert_eq!(fake.plugin().live_source, Some(CommunitySource::Raw));
    let urls: Vec<String> = net.asked().into_iter().map(|req| req.url).collect();
    assert_eq!(
        urls,
        [
            community_url(CommunitySource::Raw, "community.json"),
            community_url(CommunitySource::Raw, "wechat-group.png"),
            community_url(CommunitySource::Raw, "qq-group.jpg"),
        ]
    );
    assert_eq!(fs.file("data/test-plugin/qr/wechat-group.png").as_deref(), Some(PNG_BYTES));
    assert_eq!(fs.file("data/test-plugin/qr/qq-group.jpg").as_deref(), Some(JPEG_BYTES));
    assert!(fs.file("data/test-plugin/qr/old-group.png").is_none());
}

#[test]
fn falls_back_to_api_then_site_and_never_uses_mirrors() {
    let net = Arc::new(FakeNet::default());
    let fs = Arc::new(FakeFs::default());
    net.answer(text_response(503, "down"));
    net.answer(text_response(403, "rate limited"));
    net.answer(text_response(
        200,
        &json!({
            "version": 1,
            "groups": [{ "id": "w", "platform": "wechat", "name": "Users", "qr": "wechat-group-abc.png", "expiresAt": "2099-12-31" }]
        })
        .to_string(),
    ));
    net.answer(bytes_response(200, PNG_BYTES));

    let mut fake = Fake::<About>::new()
        .manifest(CARGO)
        .serve::<NetV1>(net.clone())
        .serve::<FsV1>(fs.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    fake.show(&community_surface());

    assert_eq!(fake.plugin().live_source, Some(CommunitySource::Site));
    let asked = net.asked();
    assert_eq!(asked.len(), 4);
    assert!(asked[0].url.starts_with("https://raw.githubusercontent.com/"));
    assert!(asked[1].url.starts_with("https://api.github.com/"));
    assert!(asked[1].headers.iter().any(|(k, v)| k == "Accept" && v == "application/vnd.github.raw+json"));
    assert_eq!(asked[2].url, "https://fuyu.tix.xin/lists/community/community.json");
    assert_eq!(asked[3].url, "https://fuyu.tix.xin/lists/community/wechat-group-abc.png");
}

#[test]
fn raw_image_failure_falls_back_to_api_and_html_never_replaces_cached_qr() {
    let net = Arc::new(FakeNet::default());
    let fs = Arc::new(FakeFs::default());
    let list_json = json!({
        "version": 1,
        "groups": [{ "id": "w", "platform": "wechat", "name": "Users", "qr": "wechat-group.png", "expiresAt": "2099-12-31" }]
    })
    .to_string();
    net.answer(text_response(200, &list_json));
    net.answer(text_response(502, "bad gateway"));
    net.answer(bytes_response(200, PNG_BYTES));

    let mut fake = Fake::<About>::new()
        .manifest(CARGO)
        .serve::<NetV1>(net.clone())
        .serve::<FsV1>(fs.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    let surface = community_surface();
    fake.show(&surface);
    assert_eq!(fs.file("data/test-plugin/qr/wechat-group.png").as_deref(), Some(PNG_BYTES));

    net.answer(text_response(200, &list_json));
    net.answer(text_response(200, "<html>sign in</html>"));
    net.answer(text_response(200, "<html>sign in</html>"));
    fake.command("refresh");

    assert_eq!(fs.file("data/test-plugin/qr/wechat-group.png").as_deref(), Some(PNG_BYTES));
    let group = &fake.plugin().active_groups()[0];
    assert!(matches!(
        fake.plugin().image_status("wechat-group.png", group),
        ImageStatus::Ready { cached_at: Some(_) }
    ));
}

#[test]
fn offline_cache_persists_across_restart_and_invalidates_on_new_expiry() {
    let net = Arc::new(FakeNet::default());
    let fs = Arc::new(FakeFs::default());
    net.answer(text_response(200, &sample_list_json("2028-01-10")));
    net.answer(bytes_response(200, PNG_BYTES));
    net.answer(bytes_response(200, JPEG_BYTES));

    let mut first = Fake::<About>::new()
        .manifest(CARGO)
        .serve::<NetV1>(net.clone())
        .serve::<FsV1>(fs.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    let surface = community_surface();
    first.show(&surface);
    let saved = first.stop();

    let offline_net = Arc::new(FakeNet::default());
    let mut second = Fake::<About>::new()
        .manifest(CARGO)
        .state(saved)
        .serve::<NetV1>(offline_net.clone())
        .serve::<FsV1>(fs.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    second.show(&surface);

    assert_eq!(second.plugin().list_status, ListStatus::Ready);
    assert!(second.plugin().offline_saved_at().is_some());
    let texts = second.texts(&surface).join(" ");
    assert!(texts.contains("上次更新于"), "{texts}");

    offline_net.answer(text_response(
        200,
        &json!({
            "version": 1,
            "groups": [{ "id": "wechat-users", "platform": "wechat", "name": "Fuyu Users", "qr": "wechat-group.png", "expiresAt": "2028-01-20" }]
        })
        .to_string(),
    ));
    second.command("refresh");
    assert!(fs.file("data/test-plugin/qr/wechat-group.png").is_none());
    assert!(fs.file("data/test-plugin/qr/qq-group.jpg").is_none());
    let group = &second.plugin().active_groups()[0];
    assert!(second.plugin().cache.as_ref().unwrap().image_for(group).is_none());
}

#[test]
fn imports_legacy_community_copy_and_uses_it_offline() {
    let legacy = Arc::new(FakeLegacy::default());
    let data_url = format!("data:image/png;base64,{}", STANDARD.encode(PNG_BYTES));
    legacy.put(
        COMMUNITY_COPY_KEY,
        &json!({
            "version": 1,
            "savedAt": 1_790_000_000_000u64,
            "list": {
                "version": 1,
                "groups": [{ "id": "wechat", "platform": "wechat", "name": "Users", "qr": "wechat-group.png", "expiresAt": "2099-12-31" }]
            },
            "images": {
                "wechat-group.png": { "data": data_url, "expiresAt": "2099-12-31", "savedAt": 1_790_000_001_000u64 }
            }
        })
        .to_string(),
    );
    let fs = Arc::new(FakeFs::default());
    let mut fake = Fake::<About>::new()
        .manifest(CARGO)
        .serve::<NetV1>(Arc::new(FakeNet::default()))
        .serve::<FsV1>(fs.clone())
        .serve::<LegacyV1>(legacy)
        .start();
    let surface = community_surface();
    fake.show(&surface);

    assert!(fake.plugin().legacy_imported);
    assert_eq!(fake.plugin().list_status, ListStatus::Ready);
    assert_eq!(fs.file("data/test-plugin/qr/wechat-group.png").as_deref(), Some(PNG_BYTES));
}

#[test]
fn zoom_viewer_copy_number_copy_images_and_open_links() {
    let net = Arc::new(FakeNet::default());
    let fs = Arc::new(FakeFs::default());
    let blob = Arc::new(FakeBlob::default());
    let image = Arc::new(FakeImage::keeping(blob.clone()));
    let clipboard = Arc::new(FakeClipboard::default());
    let shell = Arc::new(FakeShellIntegration::default());

    net.answer(text_response(200, &sample_list_json("2099-12-31")));
    net.answer(bytes_response(200, PNG_BYTES));
    net.answer(bytes_response(200, JPEG_BYTES));

    let mut fake = Fake::<About>::new()
        .manifest(CARGO)
        .serve::<NetV1>(net)
        .serve::<FsV1>(fs)
        .serve::<fuyu_system_base::blob::BlobV1>(blob)
        .serve::<ImageV1>(image.clone())
        .serve::<ClipboardV1>(clipboard.clone())
        .serve::<ShellIntegrationV1>(shell.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();

    let surface = community_surface();
    fake.show(&surface);

    fake.click(&surface, "复制群号");
    assert_eq!(clipboard.content().text, Some(Data::Inline("610594458".to_owned())));
    let toast_id = fake.plugin().toast.as_ref().expect("toast").id.clone();
    fake.expire(&surface, &toast_id);
    assert!(fake.plugin().toast.is_none());

    fake.click(&surface, "打开链接");
    assert_eq!(shell.opened(), ["https://qm.qq.com/q/EDhCUUcPse"]);

    fake.press_image(&surface, "Fuyu Users的二维码");
    assert_eq!(fake.plugin().viewing.as_deref(), Some("wechat-users"));
    assert!(fake.texts(&surface).contains(&"1 / 2".to_owned()));

    fake.click(&surface, "复制图片");
    assert_eq!(clipboard.content().image, Some(Data::Inline(STANDARD.encode(PNG_BYTES))));

    fake.click(&surface, "下一个群");
    assert_eq!(fake.plugin().viewing.as_deref(), Some("qq-users"));
    assert!(fake.texts(&surface).contains(&"2 / 2".to_owned()));

    fake.click(&surface, "复制图片");
    assert_eq!(image.runs().len(), 1);
    assert_eq!(image.runs()[0].format, Some(Format::Png));
    assert!(matches!(clipboard.content().image, Some(Data::Blob(_))));

    fake.click(&surface, "返回列表");
    assert!(fake.plugin().viewing.is_none());
}

#[test]
fn failed_state_opens_official_community_page_and_oversized_qr_does_not_crash() {
    let shell = Arc::new(FakeShellIntegration::default());
    let net = Arc::new(FakeNet::default());
    let fs = Arc::new(FakeFs::default());
    let mut fake = Fake::<About>::new()
        .manifest(CARGO)
        .serve::<NetV1>(net.clone())
        .serve::<FsV1>(fs)
        .serve::<ShellIntegrationV1>(shell.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    let surface = community_surface();
    fake.show(&surface);
    assert_eq!(fake.plugin().list_status, ListStatus::Failed);
    fake.click(&surface, "去网页看");
    assert_eq!(shell.opened(), [COMMUNITY_PAGE_URL]);

    net.answer(text_response(
        200,
        &json!({
            "version": 1,
            "groups": [{ "id": "huge", "platform": "wechat", "name": "Huge QR", "qr": "huge.png", "expiresAt": "2099-12-31" }]
        })
        .to_string(),
    ));
    let mut huge_chunks = vec![head(200)];
    let chunk_raw = vec![0x89u8; 512 * 1024];
    let encoded = STANDARD.encode(&chunk_raw);
    for _ in 0..10 {
        huge_chunks.push(Chunk::Bytes { data: encoded.clone() });
    }
    huge_chunks.push(Chunk::End { bytes: 5 * 1024 * 1024 });
    net.answer(huge_chunks);

    fake.click(&surface, "重试");
    let group = &fake.plugin().active_groups()[0];
    assert_eq!(fake.plugin().image_status("huge.png", group), ImageStatus::TooLarge);
    assert!(fake.texts(&surface).iter().any(|t| t.contains("太大")));

    shell.refuse(&[".exe"]);
    fake.act(
        &surface,
        UserAct { action: Action::of(&Act::OpenUrl("http://insecure.example/x".to_owned())), ..UserAct::default() },
    );
    assert!(fake.texts(&surface).iter().any(|t| t.contains("打不开")));

    fake.act(
        &surface,
        UserAct { action: Action::of(&Act::ReloadImage("huge".to_owned())), ..UserAct::default() },
    );
    let group = &fake.plugin().active_groups()[0];
    assert_eq!(fake.plugin().image_status("huge.png", group), ImageStatus::Failed);
}

#[test]
fn audit_community_all_states_in_zh_and_en() {
    let surface = community_surface();
    for locale in LOCALES {
        let mut empty_app = Fake::<About>::new()
            .manifest(CARGO)
            .locale(locale)
            .serve::<NetV1>(Arc::new(FakeNet::default()))
            .serve::<FsV1>(Arc::new(FakeFs::default()))
            .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
            .start();
        empty_app.audit(&surface);
        empty_app.show(&surface);
        empty_app.audit(&surface);

        let net = Arc::new(FakeNet::default());
        let fs = Arc::new(FakeFs::default());
        net.answer(text_response(200, &sample_list_json("2099-12-31")));
        net.answer(bytes_response(200, PNG_BYTES));
        net.answer(bytes_response(200, JPEG_BYTES));

        let mut live_app = Fake::<About>::new()
            .manifest(CARGO)
            .locale(locale)
            .serve::<NetV1>(net.clone())
            .serve::<FsV1>(fs.clone())
            .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
            .start();
        live_app.show(&surface);
        live_app.audit(&surface);

        live_app.act(
            &surface,
            UserAct { action: Action::of(&Act::Zoom("wechat-users".to_owned())), ..UserAct::default() },
        );
        live_app.audit(&surface);

        let saved = live_app.stop();
        let mut offline_app = Fake::<About>::new()
            .manifest(CARGO)
            .locale(locale)
            .state(saved)
            .serve::<NetV1>(Arc::new(FakeNet::default()))
            .serve::<FsV1>(fs)
            .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
            .start();
        offline_app.show(&surface);
        offline_app.audit(&surface);
    }
}
