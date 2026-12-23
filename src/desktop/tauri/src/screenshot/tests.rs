use super::session::{crop, PixelRect};

fn picture() -> Vec<u8> {
    (0..3u8).flat_map(|y| (0..4u8).flat_map(move |x| [x, y, 0, 255])).collect()
}

#[test]
fn a_selection_is_cut_out_row_by_row() {
    let (width, height, pixels) = crop(&picture(), 4, 3, PixelRect { x: 1, y: 1, width: 2, height: 2 }).expect("inside");
    assert_eq!((width, height), (2, 2));
    assert_eq!(pixels, [1, 1, 0, 255, 2, 1, 0, 255, 1, 2, 0, 255, 2, 2, 0, 255]);
}

#[test]
fn a_selection_past_the_edge_is_clipped_and_one_outside_is_nothing() {
    let (width, height, _) = crop(&picture(), 4, 3, PixelRect { x: 3, y: 2, width: 10, height: 10 }).expect("one pixel left");
    assert_eq!((width, height), (1, 1));
    assert!(crop(&picture(), 4, 3, PixelRect { x: 4, y: 0, width: 1, height: 1 }).is_none());
    assert!(crop(&picture(), 4, 3, PixelRect { x: 0, y: 0, width: 0, height: 3 }).is_none());
    assert!(crop(&picture()[..8], 4, 3, PixelRect { x: 0, y: 0, width: 1, height: 1 }).is_none());
}

#[test]
fn annotated_pixels_are_laid_over_the_selection_only_where_they_fit() {
    use super::output::{lay_over, Picture};
    let mut shot = Picture { width: 4, height: 3, rgba: picture() };
    let patch = [9u8; 2 * 4];
    assert!(lay_over(&mut shot, PixelRect { x: 1, y: 2, width: 2, height: 1 }, &patch));
    assert_eq!(&shot.rgba[(2 * 4 + 1) * 4..(2 * 4 + 3) * 4], &patch);
    assert_eq!(&shot.rgba[(2 * 4) * 4..(2 * 4 + 1) * 4], &[0, 2, 0, 255]);
    let before = shot.rgba.clone();
    assert!(!lay_over(&mut shot, PixelRect { x: 3, y: 0, width: 2, height: 1 }, &patch), "past the right edge");
    assert!(!lay_over(&mut shot, PixelRect { x: 0, y: 0, width: 1, height: 1 }, &patch), "wrong size");
    assert!(!lay_over(&mut shot, PixelRect { x: u32::MAX, y: 0, width: 2, height: 1 }, &patch), "overflowing");
    assert_eq!(shot.rgba, before);
}

#[test]
fn the_clipboard_bitmap_is_bgra_bottom_up_behind_its_header() {
    use super::output::{dib, Picture};
    let bitmap = dib(&Picture { width: 4, height: 3, rgba: picture() });
    assert_eq!(bitmap.len(), 40 + 4 * 3 * 4);
    assert_eq!(&bitmap[..4], &40u32.to_le_bytes());
    assert_eq!(&bitmap[4..12], &[4, 0, 0, 0, 3, 0, 0, 0]);
    assert_eq!(&bitmap[14..16], &32u16.to_le_bytes());
    assert_eq!(&bitmap[40..48], &[0, 2, 0, 255, 0, 2, 1, 255]);
}

#[test]
fn composed_pixels_must_match_their_size() {
    use super::pixels_fit;
    assert!(pixels_fit(2 * 3 * 4, 2, 3));
    assert!(!pixels_fit(2 * 3 * 4 - 1, 2, 3));
    assert!(!pixels_fit(0, 0, 3));
    assert!(!pixels_fit(usize::MAX, u32::MAX, u32::MAX));
}

#[test]
fn targets_are_clipped_to_each_monitor_and_moved_into_its_pixels() {
    use super::targets::{localize, target};
    let targets = [target(0, false, (-100, 50, 300, 450)), target(0, true, (10, 60, 90, 80)), target(1, false, (2000, 0, 2100, 100))];
    let json = |target| serde_json::to_value(target).expect("serializes");
    let right = localize(&targets, (0, 0), (2560, 1440), 1.0);
    assert_eq!(right.len(), 3);
    assert_eq!(json(right[0]), serde_json::json!({ "window": 0, "element": false, "x": 0, "y": 50, "width": 300, "height": 400 }));
    assert_eq!(json(right[1])["element"], true);
    let left = localize(&targets, (-1920, 0), (1920, 1080), 1.0);
    assert_eq!(left.len(), 1);
    assert_eq!(json(left[0]), serde_json::json!({ "window": 0, "element": false, "x": 1820, "y": 50, "width": 100, "height": 400 }));
}

#[test]
fn folder_names_and_actions_come_through_headers() {
    use super::{percent_decode, Action};
    assert_eq!(percent_decode("%E6%B5%AE%E5%B1%BF%E6%88%AA%E5%9B%BE").as_deref(), Some("浮屿截图"));
    assert_eq!(percent_decode(r"D%3A%5CShots").as_deref(), Some(r"D:\Shots"));
    assert_eq!(percent_decode("plain").as_deref(), Some("plain"));
    assert!(percent_decode("%E6%B5").is_none());
    assert!(percent_decode("%4").is_none());
    assert_eq!(Action::parse("pin"), Some(Action::Pin));
    assert_eq!(Action::parse("copy"), Some(Action::Copy));
    assert_eq!(Action::parse("save"), Some(Action::Save));
    assert_eq!(Action::parse("text"), Some(Action::Text));
    assert_eq!(Action::parse("translate"), Some(Action::Translate));
    assert_eq!(Action::parse("upload"), None);
}

#[test]
fn a_zoomed_pin_keeps_the_point_under_the_pointer() {
    use super::pin::zoomed;
    assert_eq!(zoomed((1000, 500), (200, 100), (200, 100), 2.0, (0.5, 0.5)), (900, 450, 400, 200));
    assert_eq!(zoomed((1000, 500), (200, 100), (200, 100), 0.5, (0.0, 0.0)), (1000, 500, 100, 50));
    assert_eq!(zoomed((0, 0), (20, 20), (20, 20), 0.01, (0.0, 0.0)).2, 16);
    assert_eq!(zoomed((0, 0), (10, 10), (10, 10), 100.0, (0.0, 0.0)).2, 80);
    assert_eq!(zoomed((0, 0), (20, 20), (20, 20), f64::NAN, (0.0, 0.0)).2, 20);
}

#[test]
fn a_pin_brought_back_knows_how_far_it_was_zoomed() {
    use super::pin::shown_scale;
    assert_eq!(shown_scale((420, 220), 10, (200, 100)), 2.0);
    assert_eq!(shown_scale((120, 220), 10, (200, 400)), 0.5);
    assert_eq!(shown_scale((221, 121), 10, (200, 100)), 1.0, "a rounded pixel is still its own size");
    assert_eq!(shown_scale((0, 0), 10, (0, 0)), 0.1);
}

#[test]
fn only_the_newest_hundred_screenshots_within_the_kept_days_stay() {
    use super::output::stale;
    use std::{path::PathBuf, time::{Duration, SystemTime}};
    let now = SystemTime::now();
    let day = Duration::from_secs(24 * 60 * 60);
    let mut files: Vec<(SystemTime, PathBuf)> = (0..102u64).map(|minute| (now - Duration::from_secs(minute * 60), PathBuf::from(format!("{minute}.png")))).collect();
    files.push((now - 8 * day, PathBuf::from("old.png")));
    let mut gone = stale(&mut files, now, 7 * day);
    gone.sort();
    assert_eq!(gone, [PathBuf::from("100.png"), PathBuf::from("101.png"), PathBuf::from("old.png")]);
    let mut week_old = vec![(now - 8 * day, PathBuf::from("old.png"))];
    assert!(stale(&mut week_old, now, 30 * day).is_empty(), "kept for 30 days, an 8-day-old one stays");
    assert_eq!(stale(&mut week_old, now, day).len(), 1);
}

#[test]
fn saved_files_get_a_time_in_their_name_and_never_overwrite() {
    use super::output::{file_name_in, sanitized_name};
    use chrono::TimeZone;
    let folder = std::env::temp_dir().join(format!("fuyu-screenshot-test-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("temp folder");
    let at = chrono::Local.with_ymd_and_hms(2026, 11, 12, 10, 30, 15).single().expect("a time");
    let stem = super::file_name::stem(None, at, None);
    let first = file_name_in(&folder, &stem, "png");
    assert_eq!(first.file_name().and_then(|name| name.to_str()), Some("Fuyu_2026-11-12_10-30-15.png"));
    std::fs::write(&first, b"").expect("write");
    let second = file_name_in(&folder, &stem, "png");
    assert_eq!(second.file_name().and_then(|name| name.to_str()), Some("Fuyu_2026-11-12_10-30-15_2.png"));
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(sanitized_name("浮屿截图"), "浮屿截图");
    assert_eq!(sanitized_name("a/b:c*."), "abc");
    assert_eq!(sanitized_name(" ?? "), "Fuyu");
}

#[cfg(windows)]
#[test]
fn a_chosen_save_folder_must_be_a_full_path_without_parent_steps() {
    use super::output::chosen_folder;
    assert!(chosen_folder(r"D:\Screenshots").is_ok());
    assert!(chosen_folder(r"\\nas\shots").is_ok());
    assert!(chosen_folder("Screenshots").is_err());
    assert!(chosen_folder(r"D:\Screenshots\..\Windows").is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn a_chosen_save_folder_on_the_mac_must_be_a_full_path_without_parent_steps() {
    use super::output::chosen_folder;
    assert!(chosen_folder("/Users/me/Pictures/Fuyu").is_ok());
    assert_eq!(chosen_folder("Pictures").err().map(|error| error.code()), Some("screenshot.saveFolder"));
    assert!(chosen_folder("/Users/me/../Shared").is_err());
}

#[test]
fn a_retina_selection_lands_at_its_point_on_the_screen() {
    use super::session::offset;
    assert_eq!(offset((1710, 0), (200, 101), 2.0), (1810, 51));
    assert_eq!(offset((-1920, 0), (200, 101), 1.0), (-1720, 101));
    assert_eq!(super::pin::shown_size((3000, 1001), 2.0), (1500, 501));
    assert_eq!(super::pin::shown_size((3000, 1001), 1.0), (3000, 1001));
}

#[test]
fn the_history_lists_newest_first_with_thumbnails_and_only_hands_out_its_own_files() {
    use super::history::{history_file, list};
    use super::output::{encode_png, Picture};
    let dir = std::env::temp_dir().join(format!("fuyu-screenshot-history-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp folder");
    let png = encode_png(&Picture { width: 4, height: 2, rgba: vec![255; 4 * 2 * 4] }).expect("png");
    std::fs::write(dir.join("a.png"), &png).expect("write a");
    std::thread::sleep(std::time::Duration::from_millis(30));
    std::fs::write(dir.join("b.png"), &png).expect("write b");
    std::fs::write(dir.join("note.txt"), b"x").expect("write txt");
    let items = list(&dir);
    assert_eq!(items.iter().map(|item| item.path.rsplit(['\\', '/']).next().unwrap_or_default()).collect::<Vec<_>>(), ["b.png", "a.png"]);
    assert!(items.iter().all(|item| item.thumbnail.as_deref().is_some_and(|data| data.starts_with("data:image/png;base64,"))));
    assert!(items[0].taken_at >= items[1].taken_at);
    assert!(history_file(&dir, &items[0].path).is_ok());
    assert!(history_file(&dir, &dir.join("note.txt").display().to_string()).is_err());
    assert!(history_file(&dir, &dir.join("missing.png").display().to_string()).is_err());
    assert!(history_file(&dir, &std::env::temp_dir().join("b.png").display().to_string()).is_err());
    assert!(dir.join("a.thumb.txt").is_file() && dir.join("b.thumb.txt").is_file(), "a thumbnail made once is kept beside its screenshot");
    std::fs::write(dir.join("a.thumb.txt"), "data:image/png;base64,kept").expect("write thumbnail");
    super::history::remember_thumbnail(&dir.join("a.png"), "data:image/png;base64,kept");
    assert_eq!(list(&dir)[1].thumbnail.as_deref(), Some("data:image/png;base64,kept"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pin_from_the_history_opens_round_the_pointer_and_stays_on_its_monitor() {
    use super::history::pin_origin;
    let monitor = (-1920, 0, 1920, 1080);
    assert_eq!(pin_origin(Some((-960, 540)), monitor, (200, 100)), (-1060, 490));
    assert_eq!(pin_origin(Some((-1910, 10)), monitor, (200, 100)), (-1920, 0));
    assert_eq!(pin_origin(Some((-5, 1075)), monitor, (200, 100)), (-200, 980));
    assert_eq!(pin_origin(None, monitor, (200, 100)), (-1060, 490));
    assert_eq!(pin_origin(Some((-960, 540)), monitor, (4000, 3000)), (-1920, 0));
}

#[test]
fn kept_days_take_only_the_offered_choices() {
    use super::history::{keep_for, set_keep_days};
    let day = std::time::Duration::from_secs(24 * 60 * 60);
    set_keep_days(30);
    assert_eq!(keep_for(), 30 * day);
    set_keep_days(5);
    assert_eq!(keep_for(), 7 * day);
    set_keep_days(0);
    assert_eq!(keep_for(), std::time::Duration::ZERO);
    let now = std::time::SystemTime::now();
    let mut old = vec![(now - day, std::path::PathBuf::from("old.png"))];
    assert!(super::output::stale(&mut old, now, keep_for()).is_empty());
    let folder = std::env::temp_dir().join(format!("fuyu-screenshot-off-{}", std::process::id()));
    assert_eq!(super::output::keep_in(&folder, "shot", b"png"), Ok(None));
    assert!(!folder.exists());
    set_keep_days(1);
    let kept = super::output::keep_in(&folder, "shot", b"png").expect("kept").expect("a file");
    assert_eq!(std::fs::read(&kept).expect("written"), b"png");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&kept).expect("written").permissions().mode() & 0o777, 0o600);
    }
    let _ = std::fs::remove_dir_all(folder);
    set_keep_days(7);
}

#[cfg(unix)]
#[test]
fn history_text_and_thumbnails_are_readable_by_the_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let folder = std::env::temp_dir().join(format!("fuyu-screenshot-private-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("temp folder");
    let png = folder.join("shot.png");
    std::fs::write(&png, b"png").expect("picture");
    super::history_text::write(&png, &[]).expect("text");
    super::history::remember_thumbnail(&png, "data:image/png;base64,AA==");
    for file in [super::history_text::words_file(&png), png.with_extension("thumb.txt")] {
        assert_eq!(std::fs::metadata(&file).expect("written").permissions().mode() & 0o777, 0o600, "{}", file.display());
    }
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn words_read_from_a_selection_come_back_in_screen_pixels() {
    use crate::platform::ocr::OcrWord;
    let word = |text: &str, x: f32| OcrWord { text: text.to_string(), x, y: 2.0, width: 10.0, height: 8.0 };
    let moved = super::offset_words(vec![vec![word("a", 1.0), word("b", 20.0)]], 100, 50);
    assert_eq!(moved, vec![vec![OcrWord { y: 52.0, ..word("a", 101.0) }, OcrWord { y: 52.0, ..word("b", 120.0) }]]);
}

fn page_row(width: u32, seed: u32) -> Vec<u8> {
    (0..width).flat_map(|x| {
        let v = ((x.wrapping_mul(7) ^ seed.wrapping_mul(2_654_435_761)) >> 3) as u8;
        [v, v.wrapping_add(seed as u8), 200, 255]
    }).collect()
}

fn view(width: u32, header: u32, body: u32, footer: u32, scroll: u32) -> Vec<u8> {
    let mut out = Vec::new();
    for y in 0..header { out.extend(page_row(width, 1_000_000 + y)); }
    for y in 0..body { out.extend(page_row(width, scroll + y)); }
    for y in 0..footer { out.extend(page_row(width, 2_000_000 + y)); }
    out
}

#[test]
fn scrolled_frames_stitch_into_the_whole_page_keeping_one_header_and_footer() {
    use super::stitch::{Step, Stitcher};
    let (width, header, body, footer) = (120, 30, 200, 20);
    let height = header + body + footer;
    let mut stitcher = Stitcher::new(width, height, view(width, header, body, footer, 0));
    for (scroll, step) in [(57, 57), (114, 57), (171, 57), (240, 69)] {
        assert_eq!(stitcher.push(view(width, header, body, footer, scroll)), Step::Added(step));
    }
    assert_eq!(stitcher.push(view(width, header, body, footer, 240)), Step::Unchanged);
    let (w, h, rgba) = stitcher.finish();
    assert_eq!((w, h), (width, header + 240 + body + footer));
    let mut expected = Vec::new();
    for y in 0..header { expected.extend(page_row(width, 1_000_000 + y)); }
    for y in 0..240 + body { expected.extend(page_row(width, y)); }
    for y in 0..footer { expected.extend(page_row(width, 2_000_000 + y)); }
    assert!(rgba == expected, "the stitched page matches the original row for row");
}

fn with_overlay_scrollbar(width: u32, body: u32, scroll: u32, page: u32, mut frame: Vec<u8>) -> Vec<u8> {
    let thumb = body * body / page;
    let top = scroll * body / page;
    for y in top..(top + thumb).min(body) {
        for x in width - 26..width - 4 {
            let at = ((y * width + x) * 4) as usize;
            frame[at..at + 4].copy_from_slice(&[90, 90, 90, 255]);
        }
    }
    frame
}

#[test]
fn a_retina_overlay_scrollbar_moving_with_the_page_does_not_break_the_stitch() {
    use super::stitch::{Step, Stitcher};
    let (width, body, page) = (400, 300, 900);
    let frame = |scroll: u32| with_overlay_scrollbar(width, body, scroll, page, view(width, 0, body, 0, scroll));
    let mut stitcher = Stitcher::new(width, body, view(width, 0, body, 0, 0)).with_density(2.0);
    assert_eq!(stitcher.push(frame(0)), Step::Unchanged, "the scrollbar fading in alone is not a scroll");
    assert_eq!(stitcher.push(frame(60)), Step::Added(60));
    assert_eq!(stitcher.push(frame(120)), Step::Added(60));
}

#[test]
fn a_page_that_does_not_move_or_jumps_too_far_stops_the_capture() {
    use super::stitch::{Step, Stitcher};
    let (width, body) = (100, 160);
    let mut still = Stitcher::new(width, body, view(width, 0, body, 0, 0));
    assert_eq!(still.push(view(width, 0, body, 0, 0)), Step::Unchanged);
    assert_eq!(still.finish().1, body, "nothing scrolled: the single frame comes back");
    let mut jumped = Stitcher::new(width, body, view(width, 0, body, 0, 0));
    assert_eq!(jumped.push(view(width, 0, body, 0, 5_000)), Step::Lost);
    assert_eq!(jumped.push(vec![0; 4]), Step::Lost);
}

#[test]
fn the_live_preview_shows_the_newest_part_of_the_long_picture_scaled_to_its_width() {
    use super::stitch::{Step, Stitcher};
    let (width, header, body, footer) = (120, 30, 200, 20);
    let mut stitcher = Stitcher::new(width, header + body + footer, view(width, header, body, footer, 0));
    assert_eq!(stitcher.band(), header + body + footer);
    assert_eq!(stitcher.push(view(width, header, body, footer, 57)), Step::Added(57));
    assert_eq!(stitcher.band(), body);
    let (w, h, rgba) = stitcher.tail_preview(60, 40);
    assert_eq!((w, h), (60, 40));
    assert_eq!(rgba.len(), 60 * 40 * 4);
    let footer_row = page_row(width, 2_000_000 + footer - 1);
    assert_eq!(&rgba[rgba.len() - 4..], &footer_row[footer_row.len() - 4..], "the last preview row is the footer's last row");
    let (_, whole, _) = stitcher.tail_preview(60, 10_000);
    assert_eq!(whole, 154, "307 rows at half size, rounded");
}

#[test]
fn the_control_bar_catches_the_pointer_and_scrolling_speeds_up_when_steps_are_small() {
    use super::long::{contains, next_notches};
    let bar = (100.0, 50.0, 200.0, 40.0);
    assert!(contains(bar, (100.0, 50.0)));
    assert!(contains(bar, (300.0, 90.0)));
    assert!(!contains(bar, (99.0, 60.0)));
    assert!(!contains(bar, (150.0, 91.0)));
    assert_eq!(next_notches(3, 40, 600), 4);
    assert_eq!(next_notches(3, 300, 600), 3);
    assert_eq!(next_notches(8, 10, 600), 8);
}

#[test]
fn the_shortcuts_and_windows_are_the_background_listed_for_screenshot() {
    let catalog = crate::plugin_kernel::builtins::catalog();
    let screenshot = catalog.iter().find(|plugin| plugin.id == super::PLUGIN_ID).expect("screenshot is a built-in plugin");
    let names = [super::background::SHORTCUTS.to_owned(), super::background::WINDOWS.to_owned()];
    assert_eq!(screenshot.background.as_deref(), Some(&names[..]));
}

#[test]
fn history_text_is_kept_in_units_of_the_picture_and_goes_with_its_screenshot() {
    use super::history_text::{normalized, orphans, read, remove, words_file, write};
    use crate::platform::ocr::OcrWord;
    let word = |text: &str, x: f32, y: f32| OcrWord { text: text.to_string(), x, y, width: 50.0, height: 20.0 };
    let lines = normalized(vec![vec![word("Hello", 0.0, 10.0), word(" ", 60.0, 10.0), word("世界", 300.0, 10.0)], vec![word("  ", 0.0, 0.0)]], 200, 100);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].iter().map(|word| word.text.as_str()).collect::<Vec<_>>(), ["Hello", "世界"]);
    assert_eq!((lines[0][0].x, lines[0][0].y, lines[0][0].width, lines[0][0].height), (0.0, 0.1, 0.25, 0.2));
    assert_eq!(lines[0][1].x, 1.0);
    assert!(normalized(vec![vec![word("x", 0.0, 0.0)]], 0, 10).is_empty());

    let dir = std::env::temp_dir().join(format!("fuyu-screenshot-text-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp folder");
    let png = dir.join("a.png");
    std::fs::write(&png, b"png").expect("write png");
    write(&png, &lines).expect("write words");
    assert_eq!(words_file(&png), dir.join("a.words.json"));
    assert_eq!(read(&png), Some(lines.clone()));
    std::fs::write(dir.join("gone.words.json"), b"[]").expect("write orphan");
    assert_eq!(orphans(&dir), vec![dir.join("gone.words.json")]);
    assert!(super::history::list(&dir).iter().all(|item| item.path.ends_with(".png")));
    remove(&png);
    assert_eq!(read(&png), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pruning_the_history_takes_the_text_of_old_screenshots_and_strays_with_it() {
    use super::history_text::{read, write};
    let dir = std::env::temp_dir().join(format!("fuyu-screenshot-prune-text-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp folder");
    let png = dir.join("kept.png");
    std::fs::write(&png, b"png").expect("write png");
    write(&png, &[]).expect("write words");
    std::fs::write(dir.join("stray.words.json"), b"[]").expect("write stray");
    std::fs::write(dir.join("kept.thumb.txt"), b"data:image/png;base64,x").expect("write thumbnail");
    std::fs::write(dir.join("stray.thumb.txt"), b"data:image/png;base64,x").expect("write stray thumbnail");
    super::output::prune(&dir);
    assert_eq!(read(&png), Some(Vec::new()));
    assert!(!dir.join("stray.words.json").exists());
    assert!(dir.join("kept.thumb.txt").exists());
    assert!(!dir.join("stray.thumb.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_source_window_is_tidied_and_only_real_web_addresses_are_kept() {
    use super::source::{tidy, Source};
    let source = |app: &str, title: Option<&str>, url: Option<&str>| Source { app: app.to_string(), title: title.map(str::to_string), url: url.map(str::to_string) };
    assert_eq!(tidy("chrome", " Pull  requests\n· GitHub ", Some("github.com/pulls")), Some(source("chrome", Some("Pull requests · GitHub"), Some("https://github.com/pulls"))));
    assert_eq!(tidy("Safari", "Docs", Some("http://localhost/a")), Some(source("Safari", Some("Docs"), Some("http://localhost/a"))));
    assert_eq!(tidy("Code", "Code", Some("搜索或输入网址")), Some(source("Code", None, None)), "a title that only repeats the app, and a placeholder in the address bar, are dropped");
    assert_eq!(tidy("Finder", "", Some("file:///Users/me")), Some(source("Finder", None, None)));
    assert_eq!(tidy("  ", "Title", None), None, "no app name, no source");
    assert_eq!(tidy("app", &"x".repeat(500), None).and_then(|source| source.title).map(|title| title.chars().count()), Some(300));
}

#[test]
fn a_kept_screenshot_is_copied_out_of_the_history_and_only_kept_files_are_handed_out() {
    use super::kept::{folder, keep, kept_file};
    let dir = std::env::temp_dir().join(format!("fuyu-screenshot-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp folder");
    let shot = dir.join("a.png");
    std::fs::write(&shot, b"png").expect("write shot");
    let first = keep(&dir, &shot).expect("keep");
    let second = keep(&dir, &shot).expect("keep again");
    assert_eq!((first.clone(), second.clone()), (folder(&dir).join("a.png"), folder(&dir).join("a_2.png")));
    assert_eq!(keep(&dir, &first).expect("already kept"), first, "keeping a kept picture again makes no copy");
    std::fs::remove_file(&shot).expect("drop from history");
    super::output::prune(&dir);
    assert!(first.is_file(), "pruning the history leaves kept pictures alone");
    assert!(super::history::list(&dir).is_empty(), "kept pictures are not in the history");
    assert!(kept_file(&dir, &first.display().to_string()).is_ok());
    assert!(kept_file(&dir, &shot.display().to_string()).is_err());
    assert!(kept_file(&dir, &folder(&dir).join("missing.png").display().to_string()).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn imported_todo_images_convert_formats_into_kept_pngs_and_reject_bad_inputs() {
    use super::kept::{folder, import_bytes, kept_file, read_allowed_picture, ImportError};
    use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;

    let dir = std::env::temp_dir().join(format!("fuyu-todo-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp folder");

    let sample = RgbaImage::from_pixel(24, 16, Rgba([40, 120, 220, 255]));
    let mut jpeg = Vec::new();
    DynamicImage::ImageRgba8(sample.clone())
        .to_rgb8()
        .write_to(&mut Cursor::new(&mut jpeg), ImageFormat::Jpeg)
        .expect("encode jpeg");

    let first = import_bytes(&dir, &jpeg, Some("../../群消息截图.jpg"), false).expect("import jpeg");
    assert_eq!(std::path::Path::new(&first.path), folder(&dir).join("群消息截图.png"));
    assert!(first.thumbnail.as_deref().is_some_and(|thumb| thumb.starts_with("data:image/png;base64,")));
    assert!(kept_file(&dir, &first.path).is_ok());

    let mut webp = Vec::new();
    DynamicImage::ImageRgba8(sample)
        .write_to(&mut Cursor::new(&mut webp), ImageFormat::WebP)
        .expect("encode webp");
    let second = import_bytes(&dir, &webp, Some("群消息截图.webp"), false).expect("import webp");
    assert_eq!(std::path::Path::new(&second.path), folder(&dir).join("群消息截图_2.png"));

    assert_eq!(import_bytes(&dir, b"", Some("empty.png"), false), Err(ImportError::EmptyOrTooLarge));
    assert_eq!(import_bytes(&dir, b"not an image", Some("notes.txt"), false), Err(ImportError::UnsupportedFormat));
    assert_eq!(import_bytes(&dir, b"\x89PNG\r\n\x1a\nbroken", Some("bad.png"), false), Err(ImportError::Corrupt));

    let outside = std::env::temp_dir().join(format!("fuyu-outside-{}.png", std::process::id()));
    std::fs::copy(&first.path, &outside).expect("copy outside");
    assert!(read_allowed_picture(&dir, &first.path).is_ok());
    assert!(read_allowed_picture(&dir, &outside.display().to_string()).is_err());

    use super::kept::remove_kept_file;
    let history_shot = dir.join("Fuyu_history.png");
    std::fs::copy(&first.path, &history_shot).expect("copy history shot");
    let non_png = folder(&dir).join("note.txt");
    std::fs::write(&non_png, b"keep").expect("write txt");
    let traversal = folder(&dir).join("..").join("Fuyu_history.png");

    assert!(remove_kept_file(&dir, "").is_err());
    assert!(remove_kept_file(&dir, "群消息截图.png").is_err());
    assert!(remove_kept_file(&dir, &outside.display().to_string()).is_err());
    assert!(outside.is_file());
    assert!(remove_kept_file(&dir, &history_shot.display().to_string()).is_err());
    assert!(history_shot.is_file());
    assert!(remove_kept_file(&dir, &traversal.display().to_string()).is_err());
    assert!(history_shot.is_file());
    assert!(remove_kept_file(&dir, &non_png.display().to_string()).is_err());
    assert!(non_png.is_file());

    #[cfg(unix)]
    {
        let link = folder(&dir).join("linked.png");
        std::os::unix::fs::symlink(&outside, &link).expect("create symlink");
        assert!(remove_kept_file(&dir, &link.display().to_string()).is_err());
        assert!(outside.is_file());
        let _ = std::fs::remove_file(&link);
    }

    assert_eq!(remove_kept_file(&dir, &first.path), Ok(true));
    assert!(!std::path::Path::new(&first.path).exists());
    assert_eq!(remove_kept_file(&dir, &first.path), Ok(false));

    let _ = std::fs::remove_file(&outside);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_frame_handed_out_in_parts_is_the_whole_frame_in_order() {
    use super::session::{frame_part, FRAME_PART_BYTES};

    let frame: Vec<u8> = (0..FRAME_PART_BYTES * 2 + 12).map(|at| (at / 4096 + at) as u8).collect();
    let parts: Vec<Vec<u8>> = (0..).map(|part| frame_part(&frame, part)).take_while(|part| !part.is_empty()).collect();
    assert_eq!(parts.iter().map(Vec::len).collect::<Vec<_>>(), [FRAME_PART_BYTES, FRAME_PART_BYTES, 12]);
    assert!(parts.concat() == frame);
    assert!(frame_part(&[], 0).is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn macos_bgra_to_rgba_swaps_channels_across_padded_rows_and_unaligned_slices() {
    use crate::macos::{page_buffer::PageBuffer, screen_capture::bgra_to_rgba};

    let width = 5;
    let height = 3;
    let row = 28;
    let mut padded = vec![0xaa_u8; 1 + row * height];
    for y in 0..height {
        for x in 0..width {
            let offset = 1 + y * row + x * 4;
            let b = (x * 17 + y * 5) as u8;
            let g = (x * 31 + y * 11) as u8;
            let r = (x * 43 + y * 19) as u8;
            padded[offset..offset + 4].copy_from_slice(&[b, g, r, 0x10]);
        }
    }
    let unaligned = &padded[1..];
    let mut aligned = vec![0_u8; row * height];
    aligned.copy_from_slice(unaligned);

    let out_aligned: Vec<u8> = bgra_to_rgba(&aligned, width, height, row).expect("aligned convert");
    let out_unaligned: Vec<u8> = bgra_to_rgba(unaligned, width, height, row).expect("unaligned convert");
    assert_eq!(out_aligned, out_unaligned);
    let in_pages: PageBuffer = bgra_to_rgba(&aligned, width, height, row).expect("page convert");
    assert_eq!(&in_pages[..], &out_aligned[..]);
    for y in 0..height {
        for x in 0..width {
            let at = (y * width + x) * 4;
            let b = (x * 17 + y * 5) as u8;
            let g = (x * 31 + y * 11) as u8;
            let r = (x * 43 + y * 19) as u8;
            assert_eq!(&out_aligned[at..at + 4], &[r, g, b, 255]);
        }
    }
    assert_eq!(bgra_to_rgba::<Vec<u8>>(&aligned[..row * height - 1], width, height, row), None);
    assert_eq!(bgra_to_rgba::<Vec<u8>>(&aligned, 0, height, row), None);
    assert_eq!(bgra_to_rgba::<Vec<u8>>(&aligned, width, height, width * 4 - 4), None);
}

#[test]
fn a_save_in_another_format_is_that_format_with_its_extension_and_png_stays_as_it_was() {
    use super::output::{encode_png, Picture};
    use super::save_format::{on_white, SaveFormat};
    assert_eq!(SaveFormat::parse(Some("jpeg")), SaveFormat::Jpeg);
    assert_eq!(SaveFormat::parse(Some("webp")), SaveFormat::Webp);
    assert_eq!(SaveFormat::parse(Some("tiff")), SaveFormat::Png, "an unknown format saves a PNG as before");
    assert_eq!(SaveFormat::parse(None), SaveFormat::Png);
    let picture = Picture { width: 2, height: 1, rgba: vec![255, 0, 0, 255, 0, 0, 255, 0] };
    let png = encode_png(&picture).expect("png");
    assert_eq!(SaveFormat::Png.bytes(&picture, &png).expect("png bytes").as_ref(), png.as_slice());
    let jpeg = SaveFormat::Jpeg.bytes(&picture, &png).expect("jpeg");
    assert_eq!(image::guess_format(&jpeg).ok(), Some(image::ImageFormat::Jpeg));
    let webp = SaveFormat::Webp.bytes(&picture, &png).expect("webp");
    let decoded = image::load_from_memory(&webp).expect("decode webp").into_rgba8().into_raw();
    assert_eq!((&decoded[..4], decoded[7]), (&picture.rgba[..4], 0), "WebP is lossless and keeps transparency");
    assert_eq!(on_white(&[255, 0, 0, 255, 0, 0, 255, 0, 0, 0, 0, 128]), vec![255, 0, 0, 255, 255, 255, 127, 127, 127], "JPEG has no transparency, so see-through pixels go onto white");
    assert_eq!((SaveFormat::Png.extension(), SaveFormat::Jpeg.extension(), SaveFormat::Webp.extension()), ("png", "jpg", "webp"));
}

#[test]
fn a_file_name_template_fills_in_the_time_app_and_title_and_stays_a_safe_name() {
    use super::file_name::stem;
    use super::source::Source;
    use chrono::TimeZone;
    let at = chrono::Local.with_ymd_and_hms(2026, 12, 5, 9, 4, 7).single().expect("a time");
    let source = Source { app: "Microsoft Edge".into(), title: Some("Fuyu: issues / pull requests".into()), url: None };
    assert_eq!(stem(None, at, Some(&source)), "Fuyu_2026-12-05_09-04-07", "no template keeps the old name");
    assert_eq!(stem(Some("  "), at, Some(&source)), "Fuyu_2026-12-05_09-04-07");
    assert_eq!(stem(Some("{app}_{date}_{time}"), at, Some(&source)), "Microsoft Edge_2026-12-05_09-04-07");
    assert_eq!(stem(Some("{title} {date}"), at, Some(&source)), "Fuyu issues pull requests 2026-12-05", "characters a file name cannot hold are dropped and runs of spaces closed up");
    assert_eq!(stem(Some("{app}_{title}_{time}"), at, None), "09-04-07", "a pin has no app or title, so their separators go too");
    assert_eq!(stem(Some("{app}"), at, None), "Fuyu_2026-12-05_09-04-07", "a template that comes out empty falls back to the old name");
    assert_eq!(stem(Some("con"), at, None), "con_", "Windows device names get a suffix");
    assert_eq!(stem(Some(&"截".repeat(200)), at, None).chars().count(), 120);
}

#[test]
fn a_sideways_page_stitches_by_turning_each_frame_and_turning_the_result_back() {
    use super::stitch::{transpose, Step, Stitcher};
    let pixel = |n: u8| [n, n, n, 255];
    let wide: Vec<u8> = (1..=6).flat_map(pixel).collect();
    let tall = transpose(3, 2, &wide);
    assert_eq!(tall, [1, 4, 2, 5, 3, 6].into_iter().flat_map(pixel).collect::<Vec<u8>>(), "a 3 × 2 picture turns into 2 × 3, column by column");
    assert_eq!(transpose(2, 3, &tall), wide);
    let (thickness, length) = (90, 200);
    let sideways = |scroll: u32| transpose(thickness, length, &view(thickness, 0, length, 0, scroll));
    let mut stitcher = Stitcher::new(thickness, length, transpose(length, thickness, &sideways(0)));
    for scroll in [60, 120] {
        assert_eq!(stitcher.push(transpose(length, thickness, &sideways(scroll))), Step::Added(60));
    }
    let (w, h, rgba) = stitcher.finish();
    let picture = transpose(w, h, &rgba);
    assert_eq!((h, w), (length + 120, thickness), "turned back, the page is as wide as it scrolled and as tall as the selection");
    assert!(picture == transpose(thickness, length + 120, &view(thickness, 0, length + 120, 0, 0)), "and it matches the page column by column");
}

#[test]
fn recognised_lines_are_joined_into_paragraphs_only_when_they_wrap() {
    use super::ocr_layout::lay_out;
    use crate::platform::ocr::OcrWord;
    let word = |text: &str, x: f32, y: f32, width: f32| OcrWord { text: text.to_string(), x, y, width, height: 20.0 };
    let line = |y: f32, parts: &[(&str, f32, f32)]| parts.iter().map(|(text, x, width)| word(text, *x, y, *width)).collect::<Vec<_>>();
    let english = vec![
        line(0.0, &[("The", 0.0, 60.0), ("quick", 70.0, 100.0), ("brown", 180.0, 100.0), ("fox", 290.0, 60.0), ("jum-", 360.0, 80.0)]),
        line(28.0, &[("ped", 0.0, 60.0), ("over", 70.0, 80.0), ("the", 160.0, 60.0), ("lazy", 230.0, 80.0), ("dog.", 320.0, 80.0)]),
        line(56.0, &[("End.", 0.0, 80.0)]),
        line(110.0, &[("Next", 0.0, 80.0), ("paragraph", 90.0, 180.0)]),
    ];
    assert_eq!(lay_out(&english), "The quick brown fox jumped over the lazy dog. End.\nNext paragraph", "wrapped lines join, a hyphen at the end of a line goes, a wide gap starts a new paragraph");
    let chinese = vec![
        line(0.0, &"浮屿是一个悬浮岛效率工具它把常用".chars().enumerate().map(|(i, c)| (Box::leak(c.to_string().into_boxed_str()) as &str, i as f32 * 22.0, 20.0)).collect::<Vec<_>>()),
        line(26.0, &[("的", 0.0, 20.0), ("东", 22.0, 20.0), ("西", 44.0, 20.0), ("放", 66.0, 20.0), ("在", 88.0, 20.0), ("一", 110.0, 20.0), ("起", 132.0, 20.0), ("。", 154.0, 20.0)]),
        line(52.0, &[("1.", 0.0, 20.0), ("截", 24.0, 20.0), ("图", 46.0, 20.0)]),
        line(78.0, &[("2.", 0.0, 20.0), ("翻", 24.0, 20.0), ("译", 46.0, 20.0)]),
    ];
    assert_eq!(lay_out(&chinese), "浮屿是一个悬浮岛效率工具它把常用的东西放在一起。\n1.截图\n2.翻译", "Chinese joins without spaces and numbered items stay on their own lines");
    let short = vec![line(0.0, &[("张三", 0.0, 40.0)]), line(26.0, &[("李四", 0.0, 40.0)])];
    assert_eq!(lay_out(&short), "张三\n李四", "short lines such as a list of names are never run together");
    let columns = vec![
        line(0.0, &[("Left", 0.0, 80.0), ("column", 90.0, 120.0), ("text", 220.0, 80.0), ("goes", 310.0, 80.0)]),
        line(0.0, &[("Right", 600.0, 100.0), ("column", 710.0, 120.0), ("text", 840.0, 80.0), ("here", 930.0, 80.0)]),
    ];
    assert_eq!(lay_out(&columns), "Left column text goes\nRight column text here", "lines side by side in two columns are not joined");
}

fn srgb_u8_to_linear(channel: u8) -> f32 {
    let x = f32::from(channel) / 255.0;
    if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
}

fn f32_to_f16_bits(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let mant = bits & 0x007f_ffff;
    if exp == 255 {
        return if mant == 0 { sign | 0x7c00 } else { sign | 0x7e00 };
    }
    let unbias = exp - 127 + 15;
    if unbias >= 31 {
        return sign | 0x7c00;
    }
    if unbias <= 0 {
        if unbias < -10 {
            return sign;
        }
        let full_mant = mant | 0x0080_0000;
        let shift = (14 - unbias) as u32;
        let rounded = (full_mant + (1 << (shift - 1))) >> shift;
        return sign | (rounded as u16);
    }
    let rounded_mant = mant + 0x0000_1000;
    if rounded_mant & 0x0080_0000 != 0 {
        let next_exp = unbias + 1;
        if next_exp >= 31 {
            return sign | 0x7c00;
        }
        return sign | ((next_exp as u16) << 10);
    }
    sign | ((unbias as u16) << 10) | ((rounded_mant >> 13) as u16)
}

fn pack_fp16_pixel([r, g, b]: [f32; 3], a: f32) -> [u8; 8] {
    let [rb, gb, bb, ab] = [r, g, b, a].map(f32_to_f16_bits);
    [
        (rb & 0xff) as u8,
        (rb >> 8) as u8,
        (gb & 0xff) as u8,
        (gb >> 8) as u8,
        (bb & 0xff) as u8,
        (bb >> 8) as u8,
        (ab & 0xff) as u8,
        (ab >> 8) as u8,
    ]
}

#[test]
fn hdr_display_config_flags_and_abi_layouts_match_windows_headers() {
    use std::mem::{align_of, offset_of, size_of};
    use super::hdr::{
        display_abi::{
            nul_trimmed, DeviceInfoHeader, GetAdvancedColorInfo, GetAdvancedColorInfo2, Luid, ModeInfo, PathInfo,
            PathSourceInfo, PathTargetInfo, SdrWhiteLevel, SourceDeviceName,
        },
        is_hdr_color_info, is_hdr_color_info_v2, sdr_white_scale,
    };

    assert!(!is_hdr_color_info(0b0001), "supported but disabled is SDR");
    assert!(is_hdr_color_info(0b0011), "advancedColorEnabled without wideColorEnforced or forceDisabled is HDR");
    assert!(!is_hdr_color_info(0b0111), "wideColorEnforced (ACM/WCG without HDR) stays on SDR path");
    assert!(!is_hdr_color_info(0b1011), "forceDisabled stays on SDR path");

    assert!(!is_hdr_color_info_v2(0b0011, 0), "mode 0 is SDR");
    assert!(!is_hdr_color_info_v2(0b0011, 1), "mode 1 is WCG/ACM, not HDR");
    assert!(is_hdr_color_info_v2(0b0011, 2), "mode 2 with advancedColorActive is HDR");
    assert!(!is_hdr_color_info_v2(0b0001, 2), "inactive advancedColor stays SDR");

    assert!((sdr_white_scale(6000) - 6.0).abs() < 1e-5);
    assert!((sdr_white_scale(1000) - 1.0).abs() < 1e-5);
    assert!((sdr_white_scale(0) - 1.0).abs() < 1e-5);

    assert_eq!(size_of::<Luid>(), 8);
    assert_eq!(size_of::<DeviceInfoHeader>(), 20);
    assert_eq!(offset_of!(DeviceInfoHeader, adapter_id), 8);
    assert_eq!(offset_of!(DeviceInfoHeader, id), 16);
    assert_eq!(size_of::<SourceDeviceName>(), 84);
    assert_eq!(offset_of!(SourceDeviceName, view_gdi_device_name), 20);
    assert_eq!(size_of::<GetAdvancedColorInfo>(), 32);
    assert_eq!(offset_of!(GetAdvancedColorInfo, value), 20);
    assert_eq!(size_of::<GetAdvancedColorInfo2>(), 36);
    assert_eq!(offset_of!(GetAdvancedColorInfo2, active_color_mode), 32);
    assert_eq!(size_of::<SdrWhiteLevel>(), 24);
    assert_eq!(offset_of!(SdrWhiteLevel, sdr_white_level), 20);
    assert_eq!(size_of::<PathSourceInfo>(), 20);
    assert_eq!(size_of::<PathTargetInfo>(), 48);
    assert_eq!(size_of::<PathInfo>(), 72);
    assert_eq!(offset_of!(PathInfo, target_info), 20);
    assert_eq!(offset_of!(PathInfo, flags), 68);
    assert_eq!(size_of::<ModeInfo>(), 64);
    assert_eq!(align_of::<ModeInfo>(), 8);
    assert_eq!(nul_trimmed(&[b'D' as u16, b'1' as u16, 0, b'X' as u16]), &[b'D' as u16, b'1' as u16]);
}

#[test]
fn hdr_scrgb_fp16_pixels_at_boosted_sdr_white_restore_browser_colors_and_roll_off_highlights() {
    use super::hdr::{
        f16_to_f32, resolve_window_white_scale, scrgb_fp16_rect_to_rgba, scrgb_fp16_to_rgba, sdr_white_scale,
        tone_map_rgb, Fp16View,
    };

    assert_eq!(f16_to_f32(0x0000), 0.0);
    assert_eq!(f16_to_f32(0x3c00), 1.0);
    assert_eq!(f16_to_f32(0x4600), 6.0);
    assert!(f16_to_f32(0x7c00).is_infinite());
    assert!(f16_to_f32(0x7e00).is_nan());

    let white_scale = sdr_white_scale(6000);
    let cases: [([u8; 3], [u8; 3], u8); 7] = [
        ([51, 51, 51], [51, 51, 51], 1),
        ([102, 102, 102], [102, 102, 102], 1),
        ([243, 243, 243], [243, 243, 243], 0),
        ([244, 244, 244], [244, 244, 244], 1),
        ([124, 58, 237], [124, 58, 237], 1),
        ([64, 169, 255], [64, 169, 255], 1),
        ([255, 255, 255], [255, 255, 255], 0),
    ];

    let row_pitch = cases.len() * 8 + 16;
    let mut buffer = vec![0xcd_u8; row_pitch * 2];
    for (index, (src_rgb, _, _)) in cases.iter().enumerate() {
        let scrgb = src_rgb.map(|c| srgb_u8_to_linear(c) * 6.0);
        let packed = pack_fp16_pixel(scrgb, 1.0);
        for row in 0..2 {
            let offset = row * row_pitch + index * 8;
            buffer[offset..offset + 8].copy_from_slice(&packed);
        }
    }

    let view = Fp16View { bytes: &buffer, row_pitch, x: 0, y: 0, width: cases.len(), height: 2 };
    assert!((resolve_window_white_scale(view, white_scale, None) - 6.0).abs() < 1e-5);
    let rgba = scrgb_fp16_to_rgba(&buffer, cases.len(), 2, row_pitch, white_scale).expect("converts pitched fp16");
    assert_eq!(rgba.len(), cases.len() * 2 * 4);
    for (index, (_, expected, tolerance)) in cases.iter().enumerate() {
        let got = &rgba[index * 4..index * 4 + 4];
        assert_eq!(got[3], 255);
        for ch in 0..3 {
            let diff = got[ch].abs_diff(expected[ch]);
            assert!(diff <= *tolerance, "case {index} channel {ch}: got {:?}, expected {:?}", &got[..3], expected);
        }
    }

    let sub = scrgb_fp16_rect_to_rgba(
        Fp16View { bytes: &buffer, row_pitch, x: 2, y: 1, width: 2, height: 1 },
        white_scale,
    )
    .expect("converts cropped fp16 subrect");
    assert_eq!(sub, [243, 243, 243, 255, 244, 244, 244, 255]);

    assert_eq!(tone_map_rgb([6.0, 6.0, 6.0], white_scale), [255, 255, 255]);
    assert_eq!(tone_map_rgb([18.0, 18.0, 18.0], white_scale), [255, 255, 255]);

    let hdr_blue = tone_map_rgb([0.2 * 6.0, 1.5 * 6.0, 3.0 * 6.0], white_scale);
    assert!(
        hdr_blue[0] < hdr_blue[1] && hdr_blue[1] + 20 < hdr_blue[2] && hdr_blue[2] == 255,
        "colored HDR highlight keeps blue well above green instead of clipping to cyan: {hdr_blue:?}"
    );

    assert_eq!(tone_map_rgb([-2.0, f32::NAN, f32::INFINITY], white_scale), [0, 0, 255]);
    assert!(scrgb_fp16_to_rgba(&buffer, 0, 2, row_pitch, white_scale).is_none());
    assert!(scrgb_fp16_to_rgba(&buffer, cases.len(), 2, cases.len() * 8 - 1, white_scale).is_none());
    assert!(scrgb_fp16_to_rgba(&buffer[..row_pitch], cases.len(), 2, row_pitch, white_scale).is_none());
}

#[test]
fn hdr_window_white_scale_handles_dark_boosted_pages_low_sliders_and_unboosted_sdr_windows() {
    use super::hdr::{resolve_window_white_scale, scrgb_fp16_rect_to_rgba, Fp16View};

    let dark_page: [[u8; 3]; 4] = [[13, 17, 23], [30, 30, 30], [51, 51, 51], [102, 102, 102]];
    let mut dark_boosted_fp16 = Vec::new();
    let mut dark_reference = Vec::new();
    for rgb in dark_page {
        let scrgb = rgb.map(|c| srgb_u8_to_linear(c) * 6.0);
        assert!(scrgb.iter().all(|&v| v <= 1.0), "all dark-page scRGB channels stay <= 1.0 even at 6.0x");
        dark_boosted_fp16.extend_from_slice(&pack_fp16_pixel(scrgb, 1.0));
        dark_reference.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    let dark_view = Fp16View { bytes: &dark_boosted_fp16, row_pitch: 32, x: 0, y: 0, width: 4, height: 1 };
    assert!(
        (resolve_window_white_scale(dark_view, 6.0, Some((4, 1, &dark_reference))) - 6.0).abs() < 1e-5,
        "boosted dark webpage with no channel > 1.0 still resolves to 6.0x"
    );
    assert!(
        (resolve_window_white_scale(dark_view, 6.0, None) - 6.0).abs() < 1e-5,
        "without reference, dark window still defaults to monitor scale rather than washing out"
    );
    let restored = scrgb_fp16_rect_to_rgba(dark_view, 6.0).expect("restores dark page");
    assert_eq!(restored, dark_reference);

    let mut occluded_ref = dark_reference.clone();
    occluded_ref[0..8].copy_from_slice(&[255, 255, 255, 255, 255, 255, 255, 255]);
    assert!(
        (resolve_window_white_scale(dark_view, 6.0, Some((4, 1, &occluded_ref))) - 6.0).abs() < 1e-5,
        "partially occluded window ignores covered pixels and keeps 6.0x"
    );

    let mid_gray = [128u8, 128, 128];
    let low_slider_fp16 = pack_fp16_pixel(mid_gray.map(|c| srgb_u8_to_linear(c) * 1.5), 1.0);
    let low_slider_ref = [128u8, 128, 128, 255];
    let low_view = Fp16View { bytes: &low_slider_fp16, row_pitch: 8, x: 0, y: 0, width: 1, height: 1 };
    assert!((resolve_window_white_scale(low_view, 1.5, Some((1, 1, &low_slider_ref))) - 1.5).abs() < 1e-5);

    let mut unboosted_fp16 = Vec::new();
    for rgb in dark_page {
        unboosted_fp16.extend_from_slice(&pack_fp16_pixel(rgb.map(srgb_u8_to_linear), 1.0));
    }
    let unboosted_view = Fp16View { bytes: &unboosted_fp16, row_pitch: 32, x: 0, y: 0, width: 4, height: 1 };
    assert!(
        (resolve_window_white_scale(unboosted_view, 6.0, Some((4, 1, &dark_reference))) - 1.0).abs() < 1e-5,
        "unboosted 8-bit SDR window surface resolves to 1.0x against monitor reference"
    );
}

#[test]
fn hdr_monitor_and_area_capture_pick_fp16_only_for_hdr_screens_and_fall_back_safely() {
    use std::cell::Cell;
    use super::hdr::{capture_area, hdr_slices_in_area, pick_monitor, HdrAreaSlice, MonitorHdrSlice};

    let overexposed_gdi = vec![255, 255, 255, 255];
    let corrected_hdr = vec![51, 51, 51, 255];
    let fallback_wgc = vec![90, 90, 90, 255];

    let hdr_called = Cell::new(false);
    let sdr_shot = pick_monitor(
        None,
        false,
        |_| {
            hdr_called.set(true);
            Some(corrected_hdr.clone())
        },
        || Some(overexposed_gdi.clone()),
        || Some(fallback_wgc.clone()),
    );
    assert_eq!(sdr_shot.as_deref(), Some(overexposed_gdi.as_slice()));
    assert!(!hdr_called.get(), "SDR monitors never start FP16 WGC capture");

    let gdi_called = Cell::new(false);
    let hdr_shot = pick_monitor(
        Some(6.0),
        false,
        |scale| {
            assert!((scale - 6.0).abs() < 1e-5);
            Some(corrected_hdr.clone())
        },
        || {
            gdi_called.set(true);
            Some(overexposed_gdi.clone())
        },
        || Some(fallback_wgc.clone()),
    );
    assert_eq!(hdr_shot.as_deref(), Some(corrected_hdr.as_slice()));
    assert!(!gdi_called.get(), "HDR monitors bypass GDI BitBlt when FP16 capture succeeds");

    let degraded = pick_monitor(
        Some(6.0),
        false,
        |_| None,
        || Some(overexposed_gdi.clone()),
        || Some(fallback_wgc.clone()),
    );
    assert_eq!(degraded.as_deref(), Some(overexposed_gdi.as_slice()), "failed FP16 capture falls back to standard path");

    let monitors = [
        MonitorHdrSlice { rect: (0, 0, 100, 100), white_scale: Some(6.0) },
        MonitorHdrSlice { rect: (100, 0, 200, 100), white_scale: None },
    ];
    assert_eq!(hdr_slices_in_area((110, 10, 20, 20), &monitors), []);
    assert_eq!(
        hdr_slices_in_area((99, 0, 2, 1), &monitors),
        [HdrAreaSlice { rect: (99, 0, 1, 1), white_scale: 6.0 }]
    );

    let gdi_area_calls = Cell::new(0usize);
    let stream_frames = Cell::new(0u8);
    for expected_v in [51u8, 60, 72] {
        let single_hdr = capture_area(
            (10, 10, 2, 1),
            &monitors,
            |_| {
                gdi_area_calls.set(gdi_area_calls.get() + 1);
                Some(vec![255; 8])
            },
            |rect, scale| {
                assert_eq!(rect, (10, 10, 2, 1));
                assert!((scale - 6.0).abs() < 1e-5);
                stream_frames.set(stream_frames.get() + 1);
                Some(vec![expected_v, expected_v, expected_v, 255, 102, 102, 102, 255])
            },
        );
        assert_eq!(single_hdr.as_deref(), Some(&[expected_v, expected_v, expected_v, 255, 102, 102, 102, 255][..]));
    }
    assert_eq!(stream_frames.get(), 3);
    assert_eq!(gdi_area_calls.get(), 0);

    let cross = capture_area(
        (99, 0, 2, 1),
        &monitors,
        |rect| {
            assert_eq!(rect, (99, 0, 2, 1));
            Some(vec![255, 255, 255, 255, 244, 244, 244, 255])
        },
        |rect, scale| {
            assert_eq!(rect, (99, 0, 1, 1));
            assert!((scale - 6.0).abs() < 1e-5);
            Some(vec![51, 51, 51, 255])
        },
    );
    assert_eq!(
        cross.as_deref(),
        Some(&[51, 51, 51, 255, 244, 244, 244, 255][..]),
        "cross-monitor region replaces the HDR half while keeping the SDR half"
    );
}

#[test]
fn a_leftover_selection_window_is_reused_only_where_windows_are_parked_and_unmoved() {
    use super::session::reusable;

    let at = (0, 0, 3840, 2160, 1.0_f64.to_bits());
    let placed = vec![("screenshot-0".to_string(), at)];
    assert!(reusable(true, &placed, "screenshot-0", at));
    assert!(!reusable(true, &placed, "screenshot-0", (0, 0, 2560, 1440, 1.0_f64.to_bits())));
    assert!(!reusable(true, &placed, "screenshot-1", at));
    assert!(!reusable(false, &placed, "screenshot-0", at), "the Mac destroys its selection windows, so one that is still there is on its way out");
}

#[test]
fn a_press_dropped_while_the_last_screenshot_was_closing_is_replayed_only_when_it_closed_right_after() {
    use super::session::{replayable, Mode};
    use std::time::{Duration, Instant};

    let pressed = Instant::now();
    let closing = Duration::from_millis(250);
    assert_eq!(replayable(Some((pressed, Mode::Region)), pressed + Duration::from_millis(20), closing), Some(Mode::Region));
    assert_eq!(replayable(Some((pressed, Mode::Text)), pressed + Duration::from_millis(250), closing), Some(Mode::Text));
    assert_eq!(replayable(Some((pressed, Mode::Region)), pressed + Duration::from_millis(900), closing), None, "the selection stayed up, so the press was a stray one");
    assert_eq!(replayable(None, pressed, closing), None);
    assert_eq!(
        replayable(Some((pressed, Mode::Region)), pressed + Duration::from_millis(900), Duration::from_secs(1)),
        Some(Mode::Region),
        "an Esc cancelled the screenshot while its windows were still being built, so a press made then opens the next one once they are"
    );
}

#[test]
fn transpose_rejects_short_buffers_without_panicking() {
    assert!(super::stitch::transpose(4, 4, &[0u8; 8]).is_empty());
}

#[test]
fn stitcher_handles_zero_dimensions_without_panicking() {
    let stitcher = super::stitch::Stitcher::new(0, 0, Vec::new());
    assert_eq!(stitcher.height(), 0);
    assert_eq!(stitcher.tail_preview(120, 360), (0, 0, Vec::new()));
    assert_eq!(stitcher.finish(), (0, 0, Vec::new()));
}

#[test]
fn screenshot_output_guards_zero_and_short_pictures_without_panicking() {
    use super::output::{dib, lay_over, thumbnail, Picture};
    use super::session::PixelRect;

    let zero_wide = Picture { width: 0, height: 10, rgba: Vec::new() };
    assert_eq!(thumbnail(&zero_wide), None);
    assert!(dib(&zero_wide).is_empty());

    let mut short_canvas = Picture { width: 4, height: 4, rgba: vec![0; 4] };
    assert!(!lay_over(&mut short_canvas, PixelRect { x: 0, y: 0, width: 2, height: 2 }, &[1u8; 16]));
}
