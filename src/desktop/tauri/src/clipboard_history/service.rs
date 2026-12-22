use std::{fs, path::Path, time::Duration};

use fuyu_kernel::clipboard_history::history::{Captured, Inserted};

use super::clipboard_io::{
    quoted_path, read_clipboard_capture, write_clipboard_file, write_clipboard_files,
    write_clipboard_html, write_clipboard_image, write_clipboard_text, CaptureKinds,
    ClipboardCapture,
};
use super::hotkey::{request_hotkey_refresh, HOTKEY_EVENT};
use super::{
    current_unix_millis, ClipboardHistoryItemKind, ClipboardHistoryService, ClipboardHistorySettings,
    ClipboardHistorySnapshot, ClipboardSource, CopyAs,
};

const TEXT_FILE_KEEP: Duration = Duration::from_secs(60 * 60);

pub(super) fn remove_files_older_than(dir: &Path, age: Duration) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let old = entry.metadata().ok().filter(|meta| meta.is_file()).and_then(|meta| meta.modified().ok()).and_then(|time| time.elapsed().ok()).is_some_and(|elapsed| elapsed > age);
        if old {
            let _ = fs::remove_file(entry.path());
        }
    }
}

const PATH_CAPTURE_PAUSE: Duration = Duration::from_millis(800);

impl ClipboardHistoryService {
    pub(super) fn set_settings(
        &self,
        settings: ClipboardHistorySettings,
    ) -> Result<ClipboardHistorySnapshot, String> {
        let (snapshot, windows_before, windows_after) = self.core.apply_settings(settings)?;
        super::background::follow_prewarm(&self.app, windows_before, windows_after);

        self.core.emit_changed();
        request_hotkey_refresh();
        Ok(snapshot)
    }

    pub(super) fn copy_item(&self, id: &str) -> Result<ClipboardHistorySnapshot, String> {
        self.copy_item_as(id, CopyAs::Original)
    }

    pub(super) fn copy_item_as(&self, id: &str, copy_as: CopyAs) -> Result<ClipboardHistorySnapshot, String> {
        let item = self.core.find_item(id)?;

        match (&item.kind, copy_as) {
            (ClipboardHistoryItemKind::Text, copy_as) => {
                let text = item
                    .text
                    .clone()
                    .ok_or_else(|| "Clipboard text item has no text.".to_string())?;
                match (&item.html, copy_as) {
                    (_, CopyAs::TextFile) => write_clipboard_file(&self.write_text_file(&text, item.masked || item.private)?)?,
                    _ if item.masked || item.private => super::concealed::write_concealed_text(&text)?,
                    (Some(html), CopyAs::Original) => write_clipboard_html(html, &text)?,
                    _ => write_clipboard_text(&text)?,
                }
            }
            (ClipboardHistoryItemKind::Image | ClipboardHistoryItemKind::Files, CopyAs::Text) => {
                let text = item.ocr_text.clone().ok_or_else(|| "No text was read in this image.".to_string())?;
                write_clipboard_text(&text)?;
            }
            (ClipboardHistoryItemKind::Files, copy_as) => {
                let files = item.files.clone().unwrap_or_default();
                let by_path = copy_as == CopyAs::Plain || copy_as == CopyAs::Path;
                if !by_path && !files.is_empty() && files.iter().all(|path| !Path::new(path).exists()) {
                    return Err("The file for this entry is no longer there.".to_string());
                }
                if by_path {
                    super::suspend_clipboard_capture(PATH_CAPTURE_PAUSE);
                    let quoted: Vec<String> = files.iter().map(|path| quoted_path(Path::new(path))).collect();
                    write_clipboard_text(&quoted.join(" "))?;
                } else if let Some(rgba) = cfg!(windows).then(|| super::file_image::pixels(&files)).flatten() {
                    write_clipboard_image(rgba.width() as usize, rgba.height() as usize, &rgba)?;
                    write_clipboard_file(Path::new(&files[0]))?;
                } else {
                    write_clipboard_files(&files)?;
                }
            }
            (ClipboardHistoryItemKind::Image, copy_as) => {
                let image = item
                    .image
                    .as_ref()
                    .ok_or_else(|| "Clipboard image item has no image.".to_string())?;
                if copy_as == CopyAs::Path || copy_as == CopyAs::Plain {
                    super::suspend_clipboard_capture(PATH_CAPTURE_PAUSE);
                    write_clipboard_text(&quoted_path(Path::new(&image.original_path)))?;
                } else {
                    let rgba = image::open(&image.original_path)
                        .map_err(|error| format!("Failed to load clipboard image: {error}"))?
                        .to_rgba8();
                    write_clipboard_image(rgba.width() as usize, rgba.height() as usize, &rgba)?;
                    if copy_as == CopyAs::File {
                        write_clipboard_file(Path::new(&image.original_path))?;
                    }
                }
            }
        }

        self.core.note_copied(&item)
    }

    fn write_text_file(&self, text: &str, sensitive: bool) -> Result<std::path::PathBuf, String> {
        let dir = self.core.image_dir().with_file_name("clipboard-text");
        fs::create_dir_all(&dir).map_err(|error| format!("Failed to create the text file folder: {error}"))?;
        remove_files_older_than(&dir, TEXT_FILE_KEEP);
        let path = dir.join(format!("{}.txt", text_file_name(text, sensitive)));
        fuyu_base::private_files::write(&path, text.as_bytes()).map_err(|error| format!("Failed to write the text file: {error}"))?;
        Ok(path)
    }

    pub(super) fn capture_current_clipboard(&self) {
        if super::clipboard_capture_suspended() {
            return;
        }
        if super::capture_pause::skips_capture(current_unix_millis()) {
            return;
        }

        let settings = match self.core.read(|state| state.settings.clone()) {
            Ok(settings) => settings,
            Err(error) => {
                eprintln!("failed to lock clipboard history state: {error}");
                return;
            }
        };

        if !settings.enabled {
            return;
        }
        let private_capture = super::system::is_marked_private();
        if settings.skip_sensitive && private_capture {
            return;
        }
        if settings.privacy.forget_cleared() && super::system::is_empty() {
            super::privacy::forget_if_cleared(&self.core);
            return;
        }

        let remote = super::system::is_remote();
        if remote && !settings.privacy.record_remote() {
            return;
        }
        let source = if remote { Some(super::privacy::other_device_source()) } else { source_app() };
        if source.as_ref().is_some_and(|source| is_excluded(&settings.excluded_apps, &source.path)) {
            return;
        }

        let kinds = CaptureKinds { images: settings.capture_images, files: settings.capture_files, html: settings.capture_html, text_limit: settings.privacy.max_text_bytes() };
        let capture = match read_clipboard_capture(kinds) {
            Ok(Some(capture)) => capture,
            Ok(None) => return,
            Err(error) => {
                eprintln!("failed to read clipboard: {error}");
                return;
            }
        };
        if private_capture && fuyu_kernel::clipboard_history::concealed::is_own_capture(&capture, current_unix_millis()) {
            return;
        }

        match self.core.capture(capture, source, private_capture, remote, settings.secrets) {
            Ok(Captured::Skipped) => {}
            Ok(Captured::Stored { inserted, shared }) => {
                self.follow_up(inserted);
                if let Some(text) = shared {
                    crate::sync::lan::clip::offer(&text);
                }
            }
            Err(error) => eprintln!("failed to store clipboard history item: {error}"),
        }
    }

    pub(super) fn insert_capture(&self, capture: ClipboardCapture, source: Option<ClipboardSource>, masked: bool) -> Result<(), String> {
        self.insert_capture_id(capture, source, masked).map(|_| ())
    }

    pub(super) fn insert_capture_id(&self, capture: ClipboardCapture, source: Option<ClipboardSource>, masked: bool) -> Result<Option<String>, String> {
        let inserted = self.core.insert_capture(capture, source, masked)?;
        let id = inserted.as_ref().map(|entry| entry.id.clone());
        self.follow_up(inserted);
        Ok(id)
    }

    fn follow_up(&self, inserted: Option<Inserted>) {
        let Some(inserted) = inserted else { return };
        super::copy_notice::notify_captured(&inserted.id);
        if inserted.file_image.is_some() {
            self.core.fill_file_images(inserted.file_image);
        }
        if let Some((id, path)) = inserted.ocr {
            spawn_ocr_job(id, path);
        }
    }

    pub(super) fn emit_shortcut(&self) {
        let settings = self.core.read(|state| state.settings.clone()).ok();
        if let Some(settings) = settings.filter(|settings| settings.open_in == super::OpenIn::Window) {
            if let Err(error) = super::popup::toggle(&self.app, &settings) {
                eprintln!("failed to open the clipboard window: {error}");
            }
            return;
        }
        let _ = crate::island::entry::open(&self.app, crate::island::entry::Reveal::Shortcut, HOTKEY_EVENT, ());
    }
}

fn spawn_ocr_job(id: String, path: String) {
    std::thread::spawn(move || {
        if let Some(text) = read_image_text(&path) {
            if let Ok(core) = super::history() {
                core.set_ocr_text(&id, text);
            }
        }
    });
}

fn load_ocr_image(path: &str) -> Result<(image::RgbaImage, f32, f32), String> {
    let image = image::open(path).map_err(|error| format!("Failed to load the image: {error}"))?;
    let (orig_w, orig_h) = (image.width().max(1), image.height().max(1));
    let (width, height) = crate::ocr_language::readable_size(orig_w, orig_h);
    let image = if (width, height) == (orig_w, orig_h) {
        image
    } else {
        image.resize_exact(width, height, image::imageops::FilterType::Triangle)
    };
    let rgba = image.to_rgba8();
    let (w, h) = (rgba.width().max(1), rgba.height().max(1));
    Ok((rgba, orig_w as f32 / w as f32, orig_h as f32 / h as f32))
}

pub(super) fn read_image_words(path: &str) -> Result<Vec<Vec<crate::platform::ocr::OcrWord>>, String> {
    let (rgba, scale_x, scale_y) = load_ocr_image(path)?;
    let mut lines = crate::platform::ocr::recognize_words(rgba.width(), rgba.height(), rgba.as_raw()).unwrap_or_default();
    if (scale_x - 1.0).abs() > f32::EPSILON || (scale_y - 1.0).abs() > f32::EPSILON {
        for line in &mut lines {
            for word in line {
                word.x *= scale_x;
                word.y *= scale_y;
                word.width *= scale_x;
                word.height *= scale_y;
            }
        }
    }
    Ok(lines)
}

pub(super) fn read_image_text(path: &str) -> Option<String> {
    let (rgba, _, _) = load_ocr_image(path).ok()?;
    match crate::platform::ocr::recognize_words(rgba.width(), rgba.height(), rgba.as_raw()) {
        Some(lines) => {
            let text = crate::screenshot::ocr_layout::lay_out(&lines);
            (!text.trim().is_empty()).then_some(text)
        }
        None => super::system::recognize_text(rgba.width(), rgba.height(), rgba.as_raw()),
    }
}

fn source_app() -> Option<ClipboardSource> {
    let path = super::system::source_app_path()?;
    let name = Path::new(&path).file_stem()?.to_string_lossy().into_owned();
    Some(ClipboardSource { path, name })
}

pub(super) fn text_file_stem(text: &str) -> String {
    let stem: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control())
        .take(40)
        .collect();
    let stem = stem.trim().trim_end_matches('.').to_string();
    if stem.is_empty() { "clipboard".to_string() } else { stem }
}

pub(super) fn text_file_name(text: &str, sensitive: bool) -> String {
    if sensitive || super::secrets::looks_like_secret(text) {
        let hash = super::store::hash_bytes(text.as_bytes());
        return format!("clipboard-{}", &hash[..12]);
    }
    text_file_stem(text)
}

#[cfg(test)]
#[test]
fn text_files_are_named_by_their_first_words() {
    assert_eq!(text_file_name("hello world", false), "hello world");
    assert!(text_file_name("hunter2 is my password", true).starts_with("clipboard-"));
    assert!(!text_file_name("ghp_aBcDeFgHiJkLmNoPqRsTuVwXyZ012345", false).contains("ghp_"));
    assert_eq!(text_file_stem("  hello: world?\nsecond line"), "hello world second line");
    assert_eq!(text_file_stem("..."), "clipboard");
    assert_eq!(text_file_stem(&"字".repeat(60)).chars().count(), 40);
}

pub(super) fn is_excluded(excluded: &[String], path: &str) -> bool {
    let name = Path::new(path).file_name().map(|name| name.to_string_lossy().to_lowercase());
    name.is_some_and(|name| excluded.contains(&name))
}

#[cfg(test)]
#[test]
fn excluded_apps_match_by_executable_name() {
    let path = |parts: &[&str]| parts.iter().collect::<std::path::PathBuf>().to_string_lossy().into_owned();
    let excluded = vec!["keepass.exe".to_string(), "1password.app".to_string()];
    assert!(is_excluded(&excluded, &path(&["Program Files", "KeePass", "KeePass.exe"])));
    assert!(!is_excluded(&excluded, &path(&["Windows", "notepad.exe"])));
    assert!(is_excluded(&excluded, "/Applications/1Password.app"));
}
