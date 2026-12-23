use super::availability::{volume_root, Presence};
use super::store::*;
use super::{classify_action_paths, FileShelfItem, ResolvedPaths};

fn item(id: &str, path: &str) -> FileShelfItem {
    FileShelfItem {
        id: id.to_string(),
        path: path.to_string(),
        name: path.rsplit('\\').next().unwrap_or(path).to_string(),
        is_dir: false,
        size: 1,
        added_at: 0,
        pinned: false,
    }
}

fn ids(items: &[FileShelfItem]) -> Vec<&str> {
    items.iter().map(|item| item.id.as_str()).collect()
}

const DAY: i64 = 24 * 60 * 60 * 1_000;

fn aged(id: &str, path: &str, added_at: i64) -> FileShelfItem {
    FileShelfItem { added_at, ..item(id, path) }
}

#[test]
fn default_options_keep_everything_under_the_cap() {
    let items = vec![aged("a", r"C:\a.txt", 0), aged("b", r"C:\gone.txt", 0)];

    let kept = prune(items, FileShelfOptions::default(), 365 * DAY, |_| Presence::Missing);

    assert_eq!(ids(&kept), ["a", "b"]);
}

#[test]
fn entries_older_than_the_age_limit_are_dropped() {
    let now = 10 * DAY;
    let items = vec![aged("new", r"C:\new.txt", now - DAY), aged("old", r"C:\old.txt", now - 8 * DAY)];
    let options = FileShelfOptions { max_age_days: 7, ..FileShelfOptions::default() };

    assert_eq!(ids(&prune(items, options, now, |_| Presence::Present)), ["new"]);
}

#[test]
fn missing_files_are_dropped_only_when_asked() {
    let items = vec![item("a", r"C:\a.txt"), item("gone", r"C:\gone.txt")];
    let exists = |path: &str| if path.contains("gone") { Presence::Missing } else { Presence::Present };
    let options = FileShelfOptions { remove_missing: true, ..FileShelfOptions::default() };

    assert_eq!(ids(&prune(items.clone(), FileShelfOptions::default(), 0, exists)), ["a", "gone"]);
    assert_eq!(ids(&prune(items, options, 0, exists)), ["a"]);
}

#[test]
fn a_lower_cap_drops_the_oldest_and_the_cap_stays_in_range() {
    let items = (0..30).map(|index| item(&format!("{index}"), &format!(r"C:\{index}.txt"))).collect();
    let options = FileShelfOptions { max_items: 25, ..FileShelfOptions::default() };

    let kept = prune(items, options, 0, |_| Presence::Present);

    assert_eq!(kept.len(), 25);
    assert_eq!(kept[24].id, "24");
    let low = FileShelfOptions { max_items: 1, ..FileShelfOptions::default() }.normalized();
    let high = FileShelfOptions { max_items: 9_999, ..FileShelfOptions::default() }.normalized();
    assert_eq!((low.max_items, high.max_items), (MIN_MAX_ITEMS, MAX_MAX_ITEMS));
}

fn pinned(id: &str, path: &str) -> FileShelfItem {
    FileShelfItem { pinned: true, ..item(id, path) }
}

#[test]
fn pinned_entries_stay_on_top_and_skip_age_cleanup_and_the_cap() {
    let now = 40 * DAY;
    let mut items: Vec<FileShelfItem> = (0..25).map(|index| item(&format!("{index}"), &format!(r"C:\{index}.txt"))).collect();
    items.push(FileShelfItem { added_at: 0, ..pinned("old-pin", r"C:\pin.txt") });
    let options = FileShelfOptions { max_items: 20, max_age_days: 30, ..FileShelfOptions::default() };
    let items = items.into_iter().map(|item| FileShelfItem { added_at: if item.pinned { 0 } else { now }, ..item }).collect();

    let kept = prune(items, options, now, |_| Presence::Present);

    assert_eq!(kept[0].id, "old-pin");
    assert_eq!(kept.len(), 21);
}

#[test]
fn dropping_a_pinned_file_again_keeps_it_pinned() {
    let existing = vec![item("a", r"C:\a.txt"), pinned("p", r"C:\pin.txt")];
    let added = vec![item("p2", r"c:\PIN.txt"), item("n", r"C:\new.txt")];

    let items = insert_items(existing, added, MAX_ITEMS);

    assert_eq!(ids(&items), ["p2", "n", "a"]);
    assert!(items[0].pinned);
}

#[test]
fn unreachable_files_are_kept_even_when_missing_ones_are_removed() {
    let items = vec![item("share", r"\\nas\files\a.txt"), item("gone", r"C:\gone.txt")];
    let presence = |path: &str| if path.starts_with(r"\\") { Presence::Unreachable } else { Presence::Missing };
    let options = FileShelfOptions { remove_missing: true, ..FileShelfOptions::default() };

    assert_eq!(ids(&prune(items, options, 0, presence)), ["share"]);
}

#[test]
fn volume_roots_cover_drive_letters_and_shares() {
    assert_eq!(volume_root(r"C:\Users\Me\a.txt").as_deref(), Some(r"c:\"));
    assert_eq!(volume_root("d:/x/y").as_deref(), Some(r"d:\"));
    assert_eq!(volume_root(r"\\NAS\Files\docs\a.txt").as_deref(), Some(r"\\nas\files\"));
    assert_eq!(volume_root("/Volumes/External/docs/a.pdf").as_deref(), Some("/Volumes/External"));
    assert_eq!(volume_root("/Volumes/"), None);
    assert_eq!(volume_root("/Users/me/a.txt"), None);
    assert_eq!(volume_root(r"\\nas"), None);
    assert_eq!(volume_root("relative.txt"), None);
}

#[test]
fn action_path_classification_reports_missing_and_unreachable_cleanly() {
    assert_eq!(classify_action_paths(&[], |_| Presence::Present), ResolvedPaths::Missing);
    let paths = vec!["/Volumes/Disk/a.pdf".to_string(), "/tmp/gone.txt".to_string()];
    assert_eq!(
        classify_action_paths(&paths, |path| {
            if path.starts_with("/Volumes/") { Presence::Unreachable } else { Presence::Missing }
        }),
        ResolvedPaths::Unreachable
    );
    assert_eq!(
        classify_action_paths(&["/tmp/gone.txt".to_string()], |_| Presence::Missing),
        ResolvedPaths::Missing
    );
    assert_eq!(
        classify_action_paths(&paths, |path| {
            if path.starts_with("/Volumes/") { Presence::Present } else { Presence::Missing }
        }),
        ResolvedPaths::Ready(vec!["/Volumes/Disk/a.pdf".to_string()])
    );
}

#[test]
fn added_items_go_on_top_and_a_repeated_path_moves_up() {
    let existing = vec![item("a", r"C:\a.txt"), item("b", r"C:\b.txt")];
    let added = vec![item("c", r"C:\c.txt"), item("b2", r"c:/B.TXT")];

    let items = insert_items(existing, added, MAX_ITEMS);

    assert_eq!(ids(&items), ["c", "b2", "a"]);
}

#[test]
fn the_shelf_keeps_at_most_max_items_and_drops_the_oldest() {
    let existing = (0..MAX_ITEMS)
        .map(|index| item(&format!("old{index}"), &format!(r"C:\{index}.txt")))
        .collect();

    let items = insert_items(existing, vec![item("new", r"C:\new.txt")], MAX_ITEMS);

    assert_eq!(items.len(), MAX_ITEMS);
    assert_eq!(items[0].id, "new");
    assert!(!items.iter().any(|item| item.id == format!("old{}", MAX_ITEMS - 1)));
}

#[test]
fn stored_lists_skip_bad_entries_and_tolerate_older_fields() {
    let content = r#"{
        "items": [
            { "id": "a", "path": "C:\\a.txt", "name": "a.txt" },
            { "id": "b", "path": 42, "name": "broken" },
            { "id": "", "path": "C:\\empty-id.txt", "name": "x" },
            { "id": "c", "path": "C:\\A.txt", "name": "duplicate" }
        ]
    }"#;

    let items = parse_items(content.as_bytes()).expect("a readable list");

    assert_eq!(ids(&items), ["a"]);
    assert_eq!(items[0].size, 0);
    assert!(!items[0].is_dir);
}

#[test]
fn only_a_list_that_was_never_saved_reads_as_empty() {
    assert!(parse_items(b"not json").is_none());
    assert!(parse_items(b"[42]").is_none());
    assert!(parse_items(b"").is_none());
    assert_eq!(parse_items(b"{}"), Some(Vec::new()));
    assert!(load_items(&temp_dir("never-saved").join(FILE_SHELF_FILE_NAME)).expect("nothing saved yet").is_empty());
}

#[test]
fn saved_items_load_back_unchanged() {
    let directory = std::env::temp_dir().join(format!("fuyu-shelf-test-{}", std::process::id()));
    let path = directory.join(FILE_SHELF_FILE_NAME);
    let items = vec![item("a", r"C:\a.txt"), item("b", r"D:\folder")];

    save_items(&path, &items).expect("saving to a temp directory should work");
    let loaded = load_items(&path).expect("read the list");
    let _ = std::fs::remove_dir_all(&directory);

    assert_eq!(loaded, items);
}

#[test]
fn path_keys_ignore_case_and_slash_style() {
    assert_eq!(path_key(r"C:\Users\Me\File.TXT"), path_key("c:/users/me/file.txt"));
}

#[test]
fn drag_path_validation_requires_existing_absolute_paths_within_limit() {
    assert!(super::validate_drag_paths(&[]).is_err());
    let too_many: Vec<String> = (0..=super::MAX_PATHS).map(|n| format!("C:\\f{n}.txt")).collect();
    assert!(super::validate_drag_paths(&too_many).is_err());
    assert!(super::validate_drag_paths(&["relative.txt".to_string()]).is_err());
    let dir = std::env::temp_dir().join(format!("fuyu-shelf-drag-test-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("sample.txt");
    std::fs::write(&file, "ok").expect("write temp file");
    let valid = super::validate_drag_paths(&[file.to_string_lossy().into_owned()]).expect("existing file passes");
    assert_eq!(valid.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn target_image_format_and_quality_normalize_inputs() {
    use super::convert::{is_convertible_image, normalize_jpeg_quality, TargetImageFormat};
    use std::path::Path;

    assert_eq!(TargetImageFormat::parse("PNG"), Ok(TargetImageFormat::Png));
    assert_eq!(TargetImageFormat::parse("jpeg"), Ok(TargetImageFormat::Jpg));
    assert_eq!(TargetImageFormat::parse("jpg"), Ok(TargetImageFormat::Jpg));
    assert_eq!(TargetImageFormat::parse(" WebP "), Ok(TargetImageFormat::Webp));
    assert!(TargetImageFormat::parse("tiff").is_err());

    assert_eq!(normalize_jpeg_quality(None), 85);
    assert_eq!(normalize_jpeg_quality(Some(0)), 1);
    assert_eq!(normalize_jpeg_quality(Some(250)), 100);
    assert_eq!(normalize_jpeg_quality(Some(72)), 72);

    assert!(is_convertible_image(Path::new("photo.PNG")));
    assert!(is_convertible_image(Path::new("anim.gif")));
    assert!(is_convertible_image(Path::new("shot.webp")));
    assert!(!is_convertible_image(Path::new("vector.svg")));
    assert!(!is_convertible_image(Path::new("doc.pdf")));
}

#[test]
fn rgba_on_white_blends_transparent_pixels_cleanly() {
    use super::convert::composite_rgba_on_white;

    let rgba = [
        0, 0, 0, 0,
        20, 40, 60, 255,
        0, 0, 0, 128,
    ];
    let rgb = composite_rgba_on_white(&rgba);
    assert_eq!(rgb[0..3], [255, 255, 255]);
    assert_eq!(rgb[3..6], [20, 40, 60]);
    assert_eq!(rgb[6..9], [127, 127, 127]);
}

#[test]
fn unique_file_and_zip_entry_names_avoid_collisions() {
    use super::convert::{create_unique_file, default_zip_stem, unique_zip_entry_name};
    use std::collections::HashSet;

    let dir = std::env::temp_dir().join(format!("fuyu-shelf-unique-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");

    let (first, _) = create_unique_file(&dir, "shot", "png").expect("first unique file");
    let (second, _) = create_unique_file(&dir, "shot", "png").expect("second unique file");
    assert_eq!(first.file_name().and_then(|n| n.to_str()), Some("shot.png"));
    assert_eq!(second.file_name().and_then(|n| n.to_str()), Some("shot (1).png"));

    let dotted_dir = dir.join("release.v1");
    std::fs::create_dir_all(&dotted_dir).expect("create dotted dir");
    assert_eq!(default_zip_stem(std::slice::from_ref(&first)), "shot");
    assert_eq!(default_zip_stem(&[dotted_dir]), "release.v1");
    assert_eq!(default_zip_stem(&[first, second]), "archive");

    let mut used = HashSet::new();
    assert_eq!(unique_zip_entry_name("Note.txt", false, &mut used), "Note.txt");
    assert_eq!(unique_zip_entry_name("note.txt", false, &mut used), "note (1).txt");
    assert_eq!(unique_zip_entry_name("docs", true, &mut used), "docs");
    assert_eq!(unique_zip_entry_name("DOCS", true, &mut used), "DOCS (1)");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn convert_image_file_roundtrips_png_to_jpg_and_webp_without_clobbering() {
    use super::convert::{convert_image_file, TargetImageFormat};

    let dir = std::env::temp_dir().join(format!("fuyu-shelf-convert-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");

    let src = dir.join("badge.png");
    let mut img = image::RgbaImage::new(4, 4);
    for (x, y, pixel) in img.enumerate_pixels_mut() {
        *pixel = if x < 2 && y < 2 {
            image::Rgba([0, 0, 0, 0])
        } else {
            image::Rgba([30, 120, 220, 255])
        };
    }
    img.save(&src).expect("save source png");

    let existing_jpg = dir.join("badge.jpg");
    std::fs::write(&existing_jpg, b"keep-me").expect("seed existing jpg");

    let jpg_path = convert_image_file(&src, TargetImageFormat::Jpg, Some(90)).expect("convert to jpg");
    assert_eq!(jpg_path.file_name().and_then(|n| n.to_str()), Some("badge (1).jpg"));
    assert_eq!(std::fs::read(&existing_jpg).expect("read seeded jpg"), b"keep-me");
    let decoded_jpg = image::open(&jpg_path).expect("decode jpg").to_rgb8();
    let corner = decoded_jpg.get_pixel(0, 0);
    assert!(corner[0] > 230 && corner[1] > 230 && corner[2] > 230);

    let webp_path = convert_image_file(&src, TargetImageFormat::Webp, None).expect("convert to webp");
    assert_eq!(webp_path.file_name().and_then(|n| n.to_str()), Some("badge.webp"));
    let decoded_webp = image::open(&webp_path).expect("decode webp").to_rgba8();
    assert_eq!(decoded_webp.dimensions(), (4, 4));
    assert_eq!(decoded_webp.get_pixel(0, 0)[3], 0);

    let broken = dir.join("broken.png");
    std::fs::write(&broken, b"not an image").expect("write broken png");
    assert!(convert_image_file(&broken, TargetImageFormat::Jpg, None).is_err());
    assert!(!dir.join("broken.jpg").exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pack_paths_to_zip_archives_files_folders_and_deduplicates_top_names() {
    use super::convert::pack_paths_to_zip;
    use std::io::Read;

    let dir = std::env::temp_dir().join(format!("fuyu-shelf-zip-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let left = dir.join("left");
    let right = dir.join("right");
    let bundle = dir.join("bundle");
    let nested = bundle.join("sub");
    let empty_dir = bundle.join("empty");
    std::fs::create_dir_all(&left).expect("create left");
    std::fs::create_dir_all(&right).expect("create right");
    std::fs::create_dir_all(&nested).expect("create nested");
    std::fs::create_dir_all(&empty_dir).expect("create empty");

    let file_a = left.join("readme.txt");
    let file_b = right.join("readme.txt");
    let nested_file = nested.join("data.txt");
    std::fs::write(&file_a, b"from-left").expect("write left file");
    std::fs::write(&file_b, b"from-right").expect("write right file");
    std::fs::write(&nested_file, b"nested-payload").expect("write nested file");

    let packed = pack_paths_to_zip(&[file_a, file_b, bundle]).expect("pack zip");
    assert!(packed.left_out.is_empty());
    let zip_path = packed.path;
    assert_eq!(zip_path.parent(), Some(left.as_path()));
    assert_eq!(zip_path.file_name().and_then(|n| n.to_str()), Some("archive.zip"));

    let reader = std::fs::File::open(&zip_path).expect("open zip");
    let mut archive = zip::ZipArchive::new(reader).expect("read zip archive");
    let mut names = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).expect("zip entry");
        names.push(entry.name().expect("zip entry name").into_owned());
    }
    names.sort();
    assert_eq!(
        names,
        vec![
            "bundle/empty/".to_string(),
            "bundle/sub/data.txt".to_string(),
            "readme (1).txt".to_string(),
            "readme.txt".to_string(),
        ]
    );
    let mut content = String::new();
    archive
        .by_name("bundle/sub/data.txt")
        .expect("nested entry")
        .read_to_string(&mut content)
        .expect("read nested entry");
    assert_eq!(content, "nested-payload");

    assert!(pack_paths_to_zip(&[]).is_err());

    let _ = std::fs::remove_dir_all(&dir);
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-shelf-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn removing_after_a_drag_keeps_the_selected_files_that_were_not_dragged() {
    use super::FileShelfService;

    let dir = temp_dir("drag");
    let here = dir.join("here.txt");
    std::fs::write(&here, b"here").expect("write source");
    let gone = dir.join("gone.txt");
    let shelf_file = dir.join(FILE_SHELF_FILE_NAME);
    let seeded = [item("here", &here.to_string_lossy()), item("gone", &gone.to_string_lossy())];
    save_items(&shelf_file, &seeded).expect("seed shelf");

    let shelf = FileShelfService::new(shelf_file.clone());
    let dragged = shelf.existing_items(&["here".to_string(), "gone".to_string()]).expect("something to drag");
    shelf.finish_drag(&dragged, false).expect("cancelled drag");
    assert_eq!(ids(&load_items(&shelf_file).expect("read the list")), ["here", "gone"]);
    shelf.finish_drag(&dragged, true).expect("finished drag");

    assert_eq!(ids(&load_items(&shelf_file).expect("read the list")), ["gone"]);
    assert!(here.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_long_shelf_is_not_trimmed_before_the_settings_arrive() {
    use super::FileShelfService;

    let dir = temp_dir("startup");
    let shelf_file = dir.join(FILE_SHELF_FILE_NAME);
    let seeded: Vec<FileShelfItem> = (0..150).map(|index| item(&format!("{index}"), &format!(r"C:\{index}.txt"))).collect();
    save_items(&shelf_file, &seeded).expect("seed shelf");

    let shelf = FileShelfService::new(shelf_file.clone());
    shelf.update(|items| items).expect("read before settings");
    assert_eq!(load_items(&shelf_file).expect("read the list").len(), 150);

    shelf.set_options(FileShelfOptions { max_items: 120, ..FileShelfOptions::default() });
    shelf.update(|items| items).expect("read after settings");
    assert_eq!(load_items(&shelf_file).expect("read the list").len(), 120);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn photos_with_a_rotation_tag_stay_upright_in_conversions_and_thumbnails() {
    use super::convert::{convert_image_file, TargetImageFormat};
    use super::Thumbnails;
    use base64::Engine as _;
    use image::ImageEncoder;

    let dir = temp_dir("rotated");
    let photo = dir.join("photo.jpg");
    let rotated_right: Vec<u8> = [
        b"II*\0\x08\0\0\0\x01\0".as_slice(),
        b"\x12\x01\x03\0\x01\0\0\0\x06\0\0\0".as_slice(),
        b"\0\0\0\0".as_slice(),
    ]
    .concat();
    let mut bytes = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95);
    encoder.set_exif_metadata(rotated_right).expect("exif is supported");
    encoder
        .write_image(&[128; 32 * 16 * 3], 32, 16, image::ExtendedColorType::Rgb8)
        .expect("encode photo");
    std::fs::write(&photo, bytes).expect("write photo");

    let converted = convert_image_file(&photo, TargetImageFormat::Png, None).expect("convert photo");
    assert_eq!(image::image_dimensions(&converted).expect("converted size"), (16, 32));

    let preview = Thumbnails::default().preview(&photo.to_string_lossy()).expect("thumbnail");
    let encoded = preview.strip_prefix("data:image/png;base64,").expect("png data url");
    let png = base64::engine::general_purpose::STANDARD.decode(encoded).expect("decode data url");
    let thumbnail = image::load_from_memory(&png).expect("decode thumbnail");
    assert!(thumbnail.height() > thumbnail.width());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn images_whose_declared_size_is_over_the_memory_limit_are_refused_before_decoding() {
    use super::convert::{convert_image_file, decode_with_orientation, TargetImageFormat};
    use super::Thumbnails;

    let dir = temp_dir("oversized");
    let source = dir.join("huge.bmp");
    let mut bytes = b"BM".to_vec();
    for value in [54u32, 0, 54, 40, 30_000, 30_000] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&24u16.to_le_bytes());
    bytes.extend_from_slice(&[0; 24]);
    std::fs::write(&source, bytes).expect("write bmp header");

    let refused = decode_with_orientation(&source).expect_err("too large to decode");
    assert!(matches!(refused, image::ImageError::Limits(_)), "{refused:?}");
    assert!(convert_image_file(&source, TargetImageFormat::Png, None).is_err());
    assert!(!dir.join("huge.png").exists());
    assert!(Thumbnails::default().preview(&source.to_string_lossy()).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn zipped_programs_stay_runnable() {
    use super::convert::pack_paths_to_zip;
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("zip-mode");
    let bundle = dir.join("tools");
    std::fs::create_dir_all(&bundle).expect("create folder");
    for (name, mode) in [("run.sh", 0o755), ("notes.txt", 0o640)] {
        let file = bundle.join(name);
        std::fs::write(&file, b"#!/bin/sh\n").expect("write file");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).expect("set mode");
    }

    let zip_path = pack_paths_to_zip(&[bundle.join("run.sh"), bundle.clone()]).expect("pack zip").path;
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&zip_path).expect("open zip")).expect("read zip");
    let mut mode = |name: &str| archive.by_name(name).expect("zip entry").unix_mode().map(|mode| mode & 0o777);
    assert_eq!(mode("run.sh"), Some(0o755));
    assert_eq!(mode("tools/run.sh"), Some(0o755));
    assert_eq!(mode("tools/notes.txt"), Some(0o640));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn files_that_could_not_be_packed_are_named() {
    use super::convert::pack_paths_to_zip;

    let dir = temp_dir("zip-left-out");
    let here = dir.join("here.txt");
    std::fs::write(&here, b"here").expect("write source");

    let packed = pack_paths_to_zip(&[dir.join("gone").join("lost.txt"), here]).expect("pack zip");

    assert_eq!(packed.left_out, ["lost.txt"]);
    assert_eq!(packed.path.parent(), Some(dir.as_path()));
    let archive = zip::ZipArchive::new(std::fs::File::open(&packed.path).expect("open zip")).expect("read zip");
    assert_eq!(archive.len(), 1);
    assert!(pack_paths_to_zip(&[dir.join("lost.txt")]).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_selection_keeps_the_files_that_are_gone_so_they_can_be_named() {
    use super::FileShelfService;

    let dir = temp_dir("zip-picked");
    let here = dir.join("here.txt");
    std::fs::write(&here, b"here").expect("write source");
    let gone = dir.join("gone.txt");
    let shelf_file = dir.join(FILE_SHELF_FILE_NAME);
    let seeded = [item("here", &here.to_string_lossy()), item("gone", &gone.to_string_lossy())];
    save_items(&shelf_file, &seeded).expect("seed shelf");

    let picked = FileShelfService::new(shelf_file).picked_paths(&["here".to_string(), "gone".to_string()]).expect("read the shelf");

    assert_eq!(picked, [here, gone]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn packed_files_keep_the_time_they_were_changed() {
    use super::convert::pack_paths_to_zip;
    use chrono::{Datelike, Local, TimeZone, Timelike};

    let dir = temp_dir("zip-time");
    let file = dir.join("notes.txt");
    std::fs::write(&file, b"notes").expect("write source");
    let changed = Local.with_ymd_and_hms(2021, 3, 4, 15, 16, 18).single().expect("a time");
    std::fs::File::options()
        .write(true)
        .open(&file)
        .and_then(|open| open.set_modified(changed.into()))
        .expect("set the time");

    let packed = pack_paths_to_zip(&[file]).expect("pack zip");

    let mut archive = zip::ZipArchive::new(std::fs::File::open(&packed.path).expect("open zip")).expect("read zip");
    let stored = archive.by_index(0).expect("zip entry").last_modified().expect("a time");
    assert_eq!(
        (stored.year(), stored.month(), stored.day(), stored.hour(), stored.minute(), stored.second()),
        (2021, 3, 4, 15, 16, 18)
    );
    assert_eq!((changed.year(), changed.hour()), (2021, 15));
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn links_are_packed_as_links() {
    use super::convert::pack_paths_to_zip;
    use std::{io::Read, os::unix::fs::symlink};

    let dir = temp_dir("zip-links");
    let bundle = dir.join("App.app");
    std::fs::create_dir_all(bundle.join("Versions/A")).expect("create folders");
    std::fs::write(bundle.join("Versions/A/App"), b"binary").expect("write file");
    symlink("A", bundle.join("Versions/Current")).expect("link a folder");
    symlink("Versions/Current/App", bundle.join("App")).expect("link a file");

    let packed = pack_paths_to_zip(&[bundle]).expect("pack zip");

    assert!(packed.left_out.is_empty());
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&packed.path).expect("open zip")).expect("read zip");
    for (name, target) in [("App.app/Versions/Current", "A"), ("App.app/App", "Versions/Current/App")] {
        let mut entry = archive.by_name(name).expect("link entry");
        assert!(entry.is_symlink());
        let mut stored = String::new();
        entry.read_to_string(&mut stored).expect("read the link");
        assert_eq!(stored, target);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn links_that_lead_out_of_the_folder_are_named_and_a_picked_link_brings_its_content() {
    use super::convert::pack_paths_to_zip;
    use std::{io::Read, os::unix::fs::symlink};

    let dir = temp_dir("zip-links-out");
    let outside = dir.join("outside");
    let folder = dir.join("folder");
    std::fs::create_dir_all(&outside).expect("create folder");
    std::fs::create_dir_all(&folder).expect("create folder");
    std::fs::write(outside.join("report.txt"), b"report").expect("write file");
    std::fs::write(folder.join("notes.txt"), b"notes").expect("write file");
    symlink(outside.join("report.txt"), folder.join("absolute")).expect("link");
    symlink("../outside/report.txt", folder.join("relative")).expect("link");
    symlink("absolute", folder.join("twice")).expect("link");
    symlink("notes.txt", folder.join("inside")).expect("link");
    let picked = dir.join("picked.txt");
    symlink(outside.join("report.txt"), &picked).expect("link");

    let packed = pack_paths_to_zip(&[folder, picked.clone()]).expect("pack zip");

    assert_eq!(packed.left_out, ["folder/absolute", "folder/relative", "folder/twice"]);
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&packed.path).expect("open zip")).expect("read zip");
    assert!(archive.by_name("folder/inside").expect("inside link").is_symlink());
    let mut content = String::new();
    let mut entry = archive.by_name("picked.txt").expect("picked link");
    assert!(!entry.is_symlink());
    entry.read_to_string(&mut content).expect("read content");
    assert_eq!(content, "report");
    drop(entry);

    std::fs::remove_file(outside.join("report.txt")).expect("lose the target");
    assert!(pack_paths_to_zip(&[picked]).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
