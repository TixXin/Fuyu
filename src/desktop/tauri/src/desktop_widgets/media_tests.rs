use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use image::{ImageBuffer, Rgba};
use sha2::{Digest, Sha256};

use super::{
    authorize_media_window, collect_grant_files, is_valid_grant_id, list_grant_for_plugin_in,
    list_grant_in, read_media_asset_in, register_grant_for_plugin_in, register_grant_in,
    remove_grant_for_plugin_in, remove_grant_in, DesktopMediaMode, SECRET_FILE,
};
use crate::desktop_widgets::media_host::{
    allow_media_pick, media_picker_title, BeginMediaPickOutcome, MediaPickCoordinator,
};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(1);

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "fuyu-desktop-media-{name}-{}-{}",
        std::process::id(),
        NEXT_DIR.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_png(path: &std::path::Path, width: u32, height: u32) {
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_pixel(width, height, Rgba([40, 120, 220, 255]));
    img.save(path).unwrap();
}

#[test]
fn window_authorization_allows_settings_main_and_desktop_canvases_only() {
    assert!(authorize_media_window("settings").is_ok());
    assert!(authorize_media_window("main").is_ok());
    assert!(authorize_media_window("desktop-widgets").is_ok());
    assert!(authorize_media_window("desktop-widgets-0").is_ok());
    assert!(authorize_media_window("plugin-window-1").is_err());
    assert!(authorize_media_window("plugin-try-0").is_err());
}

#[test]
fn folder_grant_filters_extensions_sorts_entries_and_downsamples_oversized_images() {
    let root = temp_dir("folder");
    let home = root.join("home");
    let pictures = root.join("pics");
    fs::create_dir_all(&pictures).unwrap();
    write_png(&pictures.join("b.png"), 64, 64);
    write_png(&pictures.join("a-large.png"), 2000, 1000);
    fs::write(pictures.join("notes.txt"), b"ignore me").unwrap();
    fs::write(pictures.join("empty.png"), b"").unwrap();

    let grant = register_grant_in(&home, DesktopMediaMode::Folder, &pictures).unwrap();
    assert!(is_valid_grant_id(&grant.grant_id));
    assert_eq!(grant.count, 2);
    assert_eq!(grant.paths.len(), 2);

    let listed = list_grant_in(&home, &grant.grant_id).unwrap();
    assert_eq!(listed.count, 2);

    let (mime_large, bytes_large) = read_media_asset_in(&home, &grant.grant_id, 0).unwrap();
    assert_eq!(mime_large, "image/png");
    let decoded = image::load_from_memory(&bytes_large).unwrap();
    assert_eq!(decoded.width(), 1280);
    assert_eq!(decoded.height(), 640);

    let (mime_small, bytes_small) = read_media_asset_in(&home, &grant.grant_id, 1).unwrap();
    assert_eq!(mime_small, "image/png");
    let decoded_small = image::load_from_memory(&bytes_small).unwrap();
    assert_eq!(decoded_small.width(), 64);

    assert!(read_media_asset_in(&home, &grant.grant_id, 2).is_none());
    assert!(remove_grant_in(&home, &grant.grant_id).unwrap());
    assert!(read_media_asset_in(&home, &grant.grant_id, 0).is_none());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn single_file_grant_rejects_unsupported_extension() {
    let root = temp_dir("single");
    let home = root.join("home");
    let text = root.join("readme.md");
    fs::write(&text, b"# hello").unwrap();
    assert!(collect_grant_files(DesktopMediaMode::File, &text).is_empty());
    assert!(register_grant_in(&home, DesktopMediaMode::File, &text).is_err());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn grant_ids_use_per_install_secret_hmac_not_unsalted_sha256() {
    let root = temp_dir("hmac-install");
    let home_a = root.join("home-a");
    let home_b = root.join("home-b");
    let image = root.join("wallpaper.png");
    write_png(&image, 64, 64);

    let grant_a = register_grant_in(&home_a, DesktopMediaMode::File, &image).unwrap();
    let grant_b = register_grant_in(&home_b, DesktopMediaMode::File, &image).unwrap();
    assert_ne!(grant_a.grant_id, grant_b.grant_id);
    assert!(home_a.join(SECRET_FILE).is_file());
    assert!(home_b.join(SECRET_FILE).is_file());

    let canonical = fs::canonicalize(&image).unwrap();
    let mut unsalted = Sha256::new();
    unsalted.update(b"file\0");
    unsalted.update(canonical.to_string_lossy().as_bytes());
    let digest = unsalted.finalize();
    let legacy_id: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    assert_ne!(grant_a.grant_id, legacy_id);
    assert_ne!(grant_b.grant_id, legacy_id);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn media_grants_are_bound_per_plugin_and_legacy_grants_stay_readable_only_to_foundation_and_protocol() {
    let root = temp_dir("plugin-binding");
    let home = root.join("home");
    let image = root.join("photo.png");
    write_png(&image, 64, 64);

    let grant_a = register_grant_for_plugin_in(&home, "@ann/alpha", DesktopMediaMode::File, &image).unwrap();
    let grant_b = register_grant_for_plugin_in(&home, "@ann/beta", DesktopMediaMode::File, &image).unwrap();
    assert_ne!(grant_a.grant_id, grant_b.grant_id);

    assert!(list_grant_for_plugin_in(&home, &grant_a.grant_id, Some("@ann/alpha"), false).is_ok());
    assert!(list_grant_for_plugin_in(&home, &grant_a.grant_id, Some("@ann/beta"), false).is_err());
    assert!(!remove_grant_for_plugin_in(&home, &grant_a.grant_id, Some("@ann/beta"), false).unwrap());
    assert!(list_grant_for_plugin_in(&home, &grant_a.grant_id, Some("@ann/alpha"), false).is_ok());
    assert!(list_grant_for_plugin_in(&home, &grant_a.grant_id, Some("desktop-widgets"), true).is_ok());

    let legacy_id = "0123456789abcdef";
    let canonical = fs::canonicalize(&image).unwrap();
    let legacy_json = serde_json::json!({
        "grants": {
            legacy_id: {
                "id": legacy_id,
                "mode": "file",
                "rootPath": canonical.to_string_lossy(),
                "label": "photo.png"
            }
        }
    });
    fs::write(
        home.join("desktop-widget-media.json"),
        serde_json::to_vec_pretty(&legacy_json).unwrap(),
    )
    .unwrap();

    assert!(list_grant_for_plugin_in(&home, legacy_id, Some("@ann/alpha"), false).is_err());
    assert!(!remove_grant_for_plugin_in(&home, legacy_id, Some("@ann/alpha"), false).unwrap());
    assert!(list_grant_in(&home, legacy_id).is_ok());
    assert!(list_grant_for_plugin_in(&home, legacy_id, Some("@fuyu/base-desktop-widgets"), true).is_ok());
    assert!(read_media_asset_in(&home, legacy_id, 0).is_some());
    assert!(remove_grant_for_plugin_in(&home, legacy_id, Some("desktop-widgets"), true).unwrap());
    assert!(read_media_asset_in(&home, legacy_id, 0).is_none());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn media_pick_coordinator_enforces_single_dialog_rate_limit_timeout_and_title_attribution() {
    let mut history = BTreeMap::new();
    assert!(allow_media_pick(&mut history, "@ann/a", 1_000));
    assert!(allow_media_pick(&mut history, "@ann/a", 2_000));
    assert!(allow_media_pick(&mut history, "@ann/a", 5_000));
    assert!(!allow_media_pick(&mut history, "@ann/a", 10_999));
    assert!(allow_media_pick(&mut history, "@ann/b", 10_999));
    assert!(allow_media_pick(&mut history, "@ann/a", 11_001));

    let mut coord = MediaPickCoordinator::new();
    let req1 = match coord.begin("@ann/a", 1_000) {
        BeginMediaPickOutcome::Started { request_id } => request_id,
        other => panic!("expected Started, got {other:?}"),
    };
    assert_eq!(coord.begin("@ann/b", 1_500), BeginMediaPickOutcome::AlreadyActive);
    assert_eq!(coord.begin("@ann/a", 1_500), BeginMediaPickOutcome::AlreadyActive);

    assert_eq!(coord.expire(req1), Some("@ann/a".to_owned()));
    assert_eq!(coord.complete(req1), None);

    let req2 = match coord.begin("@ann/a", 2_000) {
        BeginMediaPickOutcome::Started { request_id } => request_id,
        other => panic!("expected Started, got {other:?}"),
    };
    assert_eq!(coord.complete(req2), Some("@ann/a".to_owned()));

    let req3 = match coord.begin("@ann/a", 3_000) {
        BeginMediaPickOutcome::Started { request_id } => request_id,
        other => panic!("expected Started, got {other:?}"),
    };
    assert_eq!(coord.complete(req3), Some("@ann/a".to_owned()));
    assert_eq!(coord.begin("@ann/a", 4_000), BeginMediaPickOutcome::RateLimited);

    let zh_title = media_picker_title("zh-CN", DesktopMediaMode::File, "@evil/spoof", Some("浮屿\n官方\u{202E}组件"));
    assert!(zh_title.contains("@evil/spoof"));
    assert!(zh_title.contains("浮屿 官方组件"));
    assert!(!zh_title.contains('\n'));
    assert!(!zh_title.contains('\u{202E}'));

    let en_title = media_picker_title("en", DesktopMediaMode::Folder, "@ann/gallery", None);
    assert!(en_title.contains("@ann/gallery"));
    assert!(en_title.contains("Choose Image Folder"));
}
