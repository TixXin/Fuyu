use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use image::{ImageBuffer, Rgba};

use super::{
    authorize_media_window, collect_grant_files, is_valid_grant_id, list_grant_in,
    read_media_asset_in, register_grant_in, remove_grant_in, DesktopMediaMode,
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
