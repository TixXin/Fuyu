mod common;

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use common::{
    BlobBackedFs, FailingClipboard, FailingNet, PLUGIN_TEST_CALLER, World, clipboard_text,
    json_state, ok_response, status_text, surface, trigger_upload_file, xml_error,
};
use fuyu_plugin::api::UserAct;
use fuyu_plugin::view::Action;
use fuyu_system_base::blob::Blob;
use fuyu_system_data::fs::FsV1;
use fuyu_system_input::clipboard::ClipboardV1;
use fuyu_system_net::net::{NetV1, Part};
use image_host::Act;
use image_host::model::{ACCESS_KEY_ID, FailureReason, SECRET_ACCESS_KEY};
use image_host::s3::sha256_hex;
use image_host::upload::{TEST_PNG, TIMEOUT_MS};
use serde_json::Value;

#[test]
fn uploads_screenshot_file_signs_with_sha256_copies_markdown_and_cleans_temp() {
    let world = World::configured();
    world.fs.put("C:/shots/shot.png", TEST_PNG.to_vec());
    world.net.answer(ok_response());

    let mut fake = world.start_ready();
    trigger_upload_file(&mut fake, "C:/shots/shot.png");

    let asked = world.net.asked();
    assert_eq!(asked.len(), 1);
    let req = &asked[0];
    assert_eq!(req.method, "PUT");
    assert_eq!(req.total_timeout_ms, TIMEOUT_MS);
    assert!(req.url.starts_with("http://127.0.0.1:9000/shots/fuyu/"));
    assert!(req.url.ends_with(".png"));
    assert_eq!(req.body, vec![Part::File { path: "upload-tmp.png".to_owned(), offset: 0, length: None, base64: false }]);

    let header = |name: &str| {
        req.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    };
    assert_eq!(header("content-type"), Some("image/png"));
    assert_eq!(header("x-amz-content-sha256"), Some(sha256_hex(&TEST_PNG).as_str()));
    assert!(header("authorization").unwrap().starts_with("AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/"));
    assert!(header("host").is_none());

    let last = fake.plugin().last.as_ref().expect("last upload");
    assert!(!last.test);
    assert!(last.url.starts_with("https://cdn.example.test/img/fuyu/"));
    assert_eq!(clipboard_text(&world).as_deref(), Some(format!("![]({})", last.url).as_str()));
    assert_eq!(fake.plugin().ui.last_message.as_deref(), Some("已上传，链接已复制"));
    assert!(world.fs.file("data/test-plugin/upload-tmp.png").is_none());
}

#[test]
fn uploads_5mb_image_via_blob_path_with_pacing_and_releases_blob() {
    let world = World::configured();
    let big = vec![0xABu8; 5 * 1024 * 1024];
    let expected_hash = sha256_hex(&big);
    world.fs.put("C:/shots/large.png", big);
    world.net.answer(ok_response());

    let blob_fs = Arc::new(BlobBackedFs {
        inner: world.fs.clone(),
        blobs: world.blobs.clone(),
        fake_oversize: AtomicBool::new(false),
    });
    let mut fake = world
        .fake()
        .serve::<FsV1>(blob_fs)
        .state(json_state(World::ready_config()))
        .start();

    trigger_upload_file(&mut fake, "C:/shots/large.png");

    let asked = world.net.asked();
    assert_eq!(asked.len(), 1);
    let blob_id = match asked[0].body.as_slice() {
        [Part::Blob { id, base64: false }] => *id,
        other => panic!("expected Part::Blob, got {other:?}"),
    };
    let hash_header = asked[0]
        .headers
        .iter()
        .find(|(k, _)| k == "x-amz-content-sha256")
        .map(|(_, v)| v.as_str());
    assert_eq!(hash_header, Some(expected_hash.as_str()));
    assert!(world.timer.waits().len() >= 15, "5 MB hashing must pace across turns");

    let rt = std::pin::pin!(world.blobs.size(
        fuyu_plugin::api::Caller::of(&Arc::from(PLUGIN_TEST_CALLER)),
        fuyu_system_base::blob::Id { id: blob_id }
    ));
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    let released = match rt.poll(&mut cx) {
        std::task::Poll::Ready(res) => res.is_err(),
        std::task::Poll::Pending => false,
    };
    assert!(released, "blob must be released after upload");
}

#[test]
fn uploads_5mb_image_via_chunked_fs_fallback_with_pacing() {
    let world = World::configured();
    let big = vec![0x5Cu8; 5 * 1024 * 1024];
    let expected_hash = sha256_hex(&big);
    world.fs.put("C:/shots/large-fallback.png", big);
    world.net.answer(ok_response());

    let mut fake = world.start_ready();
    trigger_upload_file(&mut fake, "C:/shots/large-fallback.png");

    let asked = world.net.asked();
    assert_eq!(asked.len(), 1);
    let hash_header = asked[0]
        .headers
        .iter()
        .find(|(k, _)| k == "x-amz-content-sha256")
        .map(|(_, v)| v.as_str());
    assert_eq!(hash_header, Some(expected_hash.as_str()));
    assert!(world.timer.waits().len() >= 15);
    assert!(world.fs.file("data/test-plugin/upload-tmp.png").is_none());
}

#[test]
fn oversized_file_fails_cleanly_without_crashing_or_leaking_blob() {
    let world = World::configured();
    world.fs.put("C:/shots/huge.png", vec![1, 2, 3, 4]);
    let blob_fs = Arc::new(BlobBackedFs {
        inner: world.fs.clone(),
        blobs: world.blobs.clone(),
        fake_oversize: AtomicBool::new(true),
    });
    let mut fake = world
        .fake()
        .serve::<FsV1>(blob_fs)
        .state(json_state(World::ready_config()))
        .start();

    trigger_upload_file(&mut fake, "C:/shots/huge.png");

    assert_eq!(
        fake.plugin().ui.error.as_ref().map(|e| e.reason),
        Some(FailureReason::TooLarge)
    );
    assert!(world.net.asked().is_empty());
    assert!(status_text(&mut fake, "error").unwrap().contains("64 MB"));
    fake.audit(&surface());
}

#[test]
fn uploads_lent_blob_directly_without_releasing_it() {
    let world = World::configured();
    let id = world.blobs.put(PLUGIN_TEST_CALLER, TEST_PNG.to_vec());
    world.net.answer(ok_response());

    let mut fake = world.start_ready();
    fake.act(
        &surface(),
        UserAct {
            action: Action::of(&Act::UploadBlob(id)),
            ..UserAct::default()
        },
    );

    assert_eq!(world.net.asked().len(), 1);
    assert!(fake.plugin().last.is_some());
    assert!(fake.plugin().ui.error.is_none());
}

#[test]
fn upload_before_setup_opens_settings_and_reports_not_ready() {
    let world = World::default();
    let mut fake = world.fake().state(serde_json::json!({ "imported": true })).start();
    trigger_upload_file(&mut fake, "C:/shots/shot.png");

    assert_eq!(world.island.settings_asked(), vec![""]);
    assert_eq!(
        fake.plugin().ui.last_message.as_deref(),
        Some("还没设好图床，已打开设置")
    );
    assert!(world.net.asked().is_empty());
}

#[test]
fn upload_succeeds_even_when_clipboard_fails_and_returns_url() {
    let world = World::configured();
    world.fs.put("C:/shots/shot.png", TEST_PNG.to_vec());
    world.net.answer(ok_response());

    let mut fake = world
        .fake()
        .serve::<ClipboardV1>(Arc::new(FailingClipboard))
        .state(json_state(World::ready_config()))
        .start();
    trigger_upload_file(&mut fake, "C:/shots/shot.png");

    let url = fake.plugin().last.as_ref().unwrap().url.clone();
    assert_eq!(
        fake.plugin().ui.last_message.as_deref(),
        Some(format!("已上传 {url}").as_str())
    );
}

#[test]
fn classifies_file_missing_clock_auth_bucket_server_timeout_blocked_and_network_errors() {
    let world = World::configured();
    let mut fake = world.start_ready();

    trigger_upload_file(&mut fake, "C:/shots/missing.png");
    assert_eq!(fake.plugin().ui.error.as_ref().map(|e| e.reason), Some(FailureReason::File));
    assert_eq!(status_text(&mut fake, "error").as_deref(), Some("读不到截图文件。"));

    world.fs.put("C:/shots/shot.png", TEST_PNG.to_vec());

    world.net.answer(xml_error(403, "RequestTimeTooSkewed", "secret-should-never-appear"));
    trigger_upload_file(&mut fake, "C:/shots/shot.png");
    assert_eq!(fake.plugin().ui.error.as_ref().map(|e| e.reason), Some(FailureReason::Clock));
    let clock_msg = status_text(&mut fake, "error").unwrap();
    assert!(clock_msg.contains("校准系统时间") && !clock_msg.contains("secret-should-never-appear"));

    world.net.answer(xml_error(403, "SignatureDoesNotMatch", "raw-body"));
    trigger_upload_file(&mut fake, "C:/shots/shot.png");
    assert_eq!(fake.plugin().ui.error.as_ref().map(|e| e.reason), Some(FailureReason::Auth));
    assert!(status_text(&mut fake, "error").unwrap().contains("检查密钥"));

    world.net.answer(xml_error(404, "NoSuchBucket", "raw-body"));
    trigger_upload_file(&mut fake, "C:/shots/shot.png");
    assert_eq!(fake.plugin().ui.error.as_ref().map(|e| e.reason), Some(FailureReason::Bucket));
    assert!(status_text(&mut fake, "error").unwrap().contains("找不到这个桶"));

    world.net.answer(xml_error(503, "SlowDown", "internal-body"));
    trigger_upload_file(&mut fake, "C:/shots/shot.png");
    assert_eq!(fake.plugin().ui.error.as_ref().map(|e| e.reason), Some(FailureReason::Server));
    let server_msg = status_text(&mut fake, "error").unwrap();
    assert_eq!(server_msg, "上传失败（HTTP 503，SlowDown）。");
    assert!(!server_msg.contains("internal-body"));

    trigger_upload_file(&mut fake, "C:/shots/shot.png");
    assert_eq!(fake.plugin().ui.error.as_ref().map(|e| e.reason), Some(FailureReason::Network));
    assert!(status_text(&mut fake, "error").unwrap().contains("连不上服务地址"));

    let timeout_world = World::configured();
    timeout_world.fs.put("C:/shots/shot.png", TEST_PNG.to_vec());
    let mut timeout_fake = timeout_world
        .fake()
        .serve::<NetV1>(Arc::new(FailingNet { code: "timeout", message: "timed out" }))
        .state(json_state(World::ready_config()))
        .start();
    trigger_upload_file(&mut timeout_fake, "C:/shots/shot.png");
    assert_eq!(timeout_fake.plugin().ui.error.as_ref().map(|e| e.reason), Some(FailureReason::Timeout));
    assert!(status_text(&mut timeout_fake, "error").unwrap().contains("上传超时"));

    let blocked_world = World::configured();
    blocked_world.fs.put("C:/shots/shot.png", TEST_PNG.to_vec());
    let mut blocked_fake = blocked_world
        .fake()
        .serve::<NetV1>(Arc::new(FailingNet { code: "undeclared-network", message: "blocked" }))
        .state(json_state(World::ready_config()))
        .start();
    trigger_upload_file(&mut blocked_fake, "C:/shots/shot.png");
    assert_eq!(blocked_fake.plugin().ui.error.as_ref().map(|e| e.reason), Some(FailureReason::Blocked));
}

#[test]
fn non_ascii_access_key_id_reports_auth_error_not_network() {
    let world = World::default();
    world.secrets.put(PLUGIN_TEST_CALLER, ACCESS_KEY_ID, "AKID\u{4E2D}\u{6587}");
    world.secrets.put(PLUGIN_TEST_CALLER, SECRET_ACCESS_KEY, "s3cr3t");
    let mut fake = world.start_ready();

    fake.fill(&surface(), "test", Value::Null);

    assert_eq!(fake.plugin().ui.error.as_ref().map(|e| e.reason), Some(FailureReason::Auth));
    assert!(world.net.asked().is_empty());
}

#[test]
fn test_upload_uses_fixed_key_and_does_not_overwrite_clipboard() {
    let world = World::configured();
    world.net.answer(ok_response());
    let mut fake = world.start_ready();

    fake.fill(&surface(), "test", Value::Null);

    let asked = world.net.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].url, "http://127.0.0.1:9000/shots/fuyu/fuyu-image-host-test.png");
    let last = fake.plugin().last.as_ref().expect("last");
    assert!(last.test);
    assert_eq!(last.url, "https://cdn.example.test/img/fuyu/fuyu-image-host-test.png");
    assert!(clipboard_text(&world).is_none());
}
