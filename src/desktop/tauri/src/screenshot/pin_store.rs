use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex, PoisonError,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::{output, output::Picture, pin};

const FOLDER: &str = "screenshot-pins";
const LIST_FILE: &str = "pins.json";
const VERSION: u32 = 1;
const SAVE_DELAY: Duration = Duration::from_millis(800);

static ENABLED: AtomicBool = AtomicBool::new(false);
static RESTORED: AtomicBool = AtomicBool::new(false);
static LIST_KNOWN: AtomicBool = AtomicBool::new(false);
static PENDING: AtomicBool = AtomicBool::new(false);
static FROZEN: AtomicBool = AtomicBool::new(false);
static RESTORING: AtomicUsize = AtomicUsize::new(0);
static TURN: AtomicU64 = AtomicU64::new(0);
static SWITCH: Mutex<()> = Mutex::new(());
static FILES: Mutex<()> = Mutex::new(());
static PUTTING_AWAY: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SavedPin {
    pub(super) file: String,
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) margin: u32,
    pub(super) density: f64,
    pub(super) opacity: f64,
}

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct SavedPins {
    version: u32,
    pins: Vec<SavedPin>,
}

pub(super) struct StoreItem {
    pub(super) label: String,
    pub(super) picture: Arc<Picture>,
    pub(super) file: Option<String>,
    pub(super) saved: SavedPin,
}

fn folder(app: &AppHandle) -> Option<PathBuf> {
    crate::home_dir::fuyu_home(app.path()).ok().map(|home| home.join(FOLDER))
}

fn parse_list(text: &str) -> Option<Vec<SavedPin>> {
    serde_json::from_str::<SavedPins>(text)
        .ok()
        .filter(|list| list.version == VERSION)
        .map(|list| list.pins.into_iter().filter(valid).collect())
}

fn valid(pin: &SavedPin) -> bool {
    let file_ok = !pin.file.is_empty() && pin.file.ends_with(".png") && !pin.file.contains(['/', '\\']) && !pin.file.contains("..");
    file_ok && pin.width > 0 && pin.height > 0 && pin.density.is_finite() && pin.density > 0.0 && pin.opacity.is_finite()
}

pub(super) fn turn() -> u64 {
    TURN.load(Ordering::SeqCst)
}

pub(super) fn set_enabled(app: &AppHandle, enabled: bool, asked_in: u64) {
    let writing = PUTTING_AWAY.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(writing) = writing {
        let _ = writing.join();
    }
    let (was, restoring) = {
        let _switch = SWITCH.lock().unwrap_or_else(PoisonError::into_inner);
        if enabled && turn() != asked_in {
            return;
        }
        let restoring = (enabled && !RESTORED.swap(true, Ordering::SeqCst)).then(Restoring::begin);
        if restoring.is_some() {
            LIST_KNOWN.store(false, Ordering::SeqCst);
        }
        if enabled {
            FROZEN.store(false, Ordering::SeqCst);
        }
        (ENABLED.swap(enabled, Ordering::SeqCst), restoring)
    };
    if !enabled {
        let _files = FILES.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(dir) = folder(app) {
            let _ = fs::remove_dir_all(dir);
        }
    } else if let Some(restoring) = restoring {
        restore(app, asked_in, restoring);
    } else if !was {
        request_save(app);
    }
}

pub(super) fn put_away(app: &AppHandle) {
    let items = saving_allowed().then(|| pin::store_items(app));
    {
        let _switch = SWITCH.lock().unwrap_or_else(PoisonError::into_inner);
        FROZEN.store(true, Ordering::SeqCst);
        TURN.fetch_add(1, Ordering::SeqCst);
        RESTORED.store(false, Ordering::SeqCst);
    }
    let Some(items) = items else { return };
    let app = app.clone();
    let writing = thread::spawn(move || {
        let _files = FILES.lock().unwrap_or_else(PoisonError::into_inner);
        if !ENABLED.load(Ordering::SeqCst) {
            return;
        }
        if let Err(error) = write(&app, items) {
            eprintln!("failed to remember the pins: {error}");
        }
    });
    *PUTTING_AWAY.lock().unwrap_or_else(PoisonError::into_inner) = Some(writing);
}

fn saving_allowed() -> bool {
    ENABLED.load(Ordering::SeqCst) && !FROZEN.load(Ordering::SeqCst) && RESTORING.load(Ordering::SeqCst) == 0 && LIST_KNOWN.load(Ordering::SeqCst)
}

pub(super) fn request_save(app: &AppHandle) {
    if !saving_allowed() || PENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(SAVE_DELAY);
        PENDING.store(false, Ordering::SeqCst);
        if saving_allowed() {
            if let Err(error) = save(&app) {
                eprintln!("failed to remember the pins: {error}");
            }
        }
    });
}

fn save(app: &AppHandle) -> Result<(), String> {
    let started_in = turn();
    let items = pin::store_items(app);
    let _files = FILES.lock().unwrap_or_else(PoisonError::into_inner);
    if turn() != started_in || !saving_allowed() {
        return Ok(());
    }
    write(app, items)
}

fn write(app: &AppHandle, items: Vec<StoreItem>) -> Result<(), String> {
    let dir = folder(app).ok_or_else(|| "No home folder.".to_string())?;
    if items.is_empty() {
        let _ = fs::remove_dir_all(&dir);
        return Ok(());
    }
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let mut pins = Vec::with_capacity(items.len());
    for item in items {
        let file = match item.file.filter(|file| dir.join(file).is_file()) {
            Some(file) => file,
            None => {
                let file = format!("{}-{}.png", item.label, unique_suffix());
                fs::write(dir.join(&file), output::encode_png(&item.picture)?).map_err(|error| error.to_string())?;
                pin::mark_stored(&item.label, &item.picture, &file);
                file
            }
        };
        pins.push(SavedPin { file, ..item.saved });
    }
    let text = serde_json::to_vec_pretty(&SavedPins { version: VERSION, pins: pins.clone() }).map_err(|error| error.to_string())?;
    crate::fs_write::replace_file(&dir.join(LIST_FILE), &text).map_err(|error| error.to_string())?;
    remove_unlisted(&dir, &pins);
    Ok(())
}

fn unique_suffix() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.as_millis()).unwrap_or(0)
}

fn remove_unlisted(dir: &Path, pins: &[SavedPin]) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".png") && !pins.iter().any(|pin| pin.file == name) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

struct Restoring;

impl Restoring {
    fn begin() -> Self {
        RESTORING.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for Restoring {
    fn drop(&mut self) {
        RESTORING.fetch_sub(1, Ordering::SeqCst);
    }
}

fn bring_back(saved: Vec<SavedPin>, mut place: impl FnMut(SavedPin)) {
    let _restoring = Restoring::begin();
    for pin in saved {
        place(pin);
    }
}

fn read_list(dir: &Path) -> Result<Vec<SavedPin>, String> {
    match fs::read_to_string(dir.join(LIST_FILE)) {
        Ok(text) => parse_list(&text).ok_or_else(|| "the list is damaged or from another version".to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.to_string()),
    }
}

fn list_read(asked_in: u64, known: bool) {
    let _switch = SWITCH.lock().unwrap_or_else(PoisonError::into_inner);
    if turn() != asked_in {
        return;
    }
    if known {
        LIST_KNOWN.store(true, Ordering::SeqCst);
    } else {
        RESTORED.store(false, Ordering::SeqCst);
    }
}

fn restore(app: &AppHandle, asked_in: u64, restoring: Restoring) {
    let read = folder(app).ok_or_else(|| "No home folder.".to_string()).and_then(|dir| Ok((read_list(&dir)?, dir)));
    list_read(asked_in, read.is_ok());
    let (saved, dir) = match read {
        Ok(read) => read,
        Err(error) => {
            eprintln!("failed to read the remembered pins, leaving them as they are: {error}");
            return;
        }
    };
    let app = app.clone();
    thread::spawn(move || {
        bring_back(saved, |pin| {
            if turn() != asked_in {
                return;
            }
            let Ok(bytes) = fs::read(dir.join(&pin.file)) else { return };
            let Ok(image) = image::load_from_memory(&bytes) else { return };
            let image = image.to_rgba8();
            let picture = Picture { width: image.width(), height: image.height(), rgba: image.into_raw() };
            match pin::restore(&app, picture, &pin) {
                Ok(window) if turn() != asked_in => pin::close(&window),
                Ok(_) => {}
                Err(error) => eprintln!("failed to bring a pin back: {error}"),
            }
        });
        drop(restoring);
        request_save(&app);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(file: &str) -> SavedPin {
        SavedPin { file: file.into(), x: -1200, y: 40, width: 320, height: 200, margin: 15, density: 1.0, opacity: 0.6 }
    }

    #[test]
    fn the_list_round_trips_and_keeps_position_size_and_opacity() {
        let list = SavedPins { version: VERSION, pins: vec![saved("pin-3-1.png")] };
        let text = serde_json::to_string(&list).unwrap();
        assert!(text.contains("\"opacity\":0.6") && text.contains("\"x\":-1200"));
        assert_eq!(parse_list(&text), Some(list.pins));
    }

    #[test]
    fn the_list_is_not_rewritten_until_every_pin_is_back() {
        ENABLED.store(true, Ordering::SeqCst);
        LIST_KNOWN.store(true, Ordering::SeqCst);
        let mut placed = Vec::new();
        bring_back(vec![saved("a.png"), saved("b.png")], |pin| placed.push((pin.file, saving_allowed())));
        assert_eq!(placed, [("a.png".to_string(), false), ("b.png".to_string(), false)]);
        assert!(saving_allowed());
        ENABLED.store(false, Ordering::SeqCst);
    }

    #[test]
    fn broken_or_foreign_entries_are_skipped() {
        assert!(parse_list("not json").is_none());
        assert!(parse_list(r#"{"version":99,"pins":[]}"#).is_none());
        let list = SavedPins { version: VERSION, pins: vec![saved("../evil.png"), saved("a/b.png"), saved("note.txt"), SavedPin { width: 0, ..saved("x.png") }, saved("ok.png")] };
        let kept = parse_list(&serde_json::to_string(&list).unwrap()).unwrap();
        assert_eq!(kept.into_iter().map(|pin| pin.file).collect::<Vec<_>>(), vec!["ok.png".to_string()]);
    }
}
