#[path = "notices/providers.rs"]
mod providers;

use std::sync::{OnceLock, atomic::{AtomicBool, Ordering}};

use app_kernel::Preferences;
use app_shell_core::arbiter::notices::{Mode, NOTICES, Notices};
use app_shell_settings::{Desk, NoticeEdit, NoticeSave, NoticeSaveError, NoticeSnapshot, NoticeSourceEdit, Source};
use tempfile::TempDir;
use tokio::runtime::Runtime;

struct Stored {
    desk: Desk,
    _runtime: Runtime,
    _folder: TempDir,
}

pub(super) struct Sample {
    empty: bool,
    scene: String,
    conflict: AtomicBool,
    stored: OnceLock<Result<Stored, NoticeSaveError>>,
}

impl Sample {
    pub(super) fn new(empty: bool) -> Self {
        let scene = std::env::var("FUYU_DEMO_NOTICES").unwrap_or_default();
        Self {
            empty: empty || scene == "empty",
            conflict: AtomicBool::new(scene == "conflict"),
            scene,
            stored: OnceLock::new(),
        }
    }

    fn open(&self) -> Result<Stored, Box<dyn std::error::Error>> {
        let mut values = Notices {
            paused: matches!(self.scene.as_str(), "paused" | "paused-panel"),
            mode: match self.scene.as_str() {
                "panel" | "paused-panel" => Mode::Panel,
                "line" => Mode::Line,
                _ => Mode::Banner,
            },
            ..Notices::default()
        };
        if !self.empty {
            values.set_source(providers::PINE, "end", Some(false));
            values.set_source(providers::CALENDAR, "start", Some(true));
        }
        let folder = tempfile::tempdir()?;
        let (kept, error) = Preferences::open(folder.path().join("notices.json"));
        if let Some(error) = error {
            return Err(error.into());
        }
        if self.scene == "invalid" {
            kept.set(NOTICES, &serde_json::json!({"mode": "invalid"}))?;
        } else {
            kept.set(NOTICES, &values)?;
        }
        if std::env::var_os("FUYU_STEPS").is_some() {
            kept.on_change(|key| println!("通知示例写入 {key}"));
        }
        let desk = Desk::new(kept);
        let runtime = providers::attach(&desk, folder.path(), self.empty)?;
        Ok(Stored { desk, _runtime: runtime, _folder: folder })
    }

    pub(super) fn desk(&self) -> Result<&Desk, NoticeSaveError> {
        if self.scene == "unread" {
            return Err(NoticeSaveError::Unavailable);
        }
        let stored = self.stored.get_or_init(|| self.open().map_err(|error| {
            eprintln!("通知示例初始化失败 {error}");
            NoticeSaveError::Unavailable
        }));
        stored.as_ref().map(|stored| &stored.desk).map_err(|error| *error)
    }

    pub(super) fn read(&self) -> (Notices, Option<String>) {
        match self.desk() {
            Ok(desk) => desk.notices(),
            Err(_) => (Notices::default(), Some(NOTICES.to_owned())),
        }
    }

    pub(super) fn snapshot(&self) -> Option<NoticeSnapshot> {
        self.desk().ok()?.notice_snapshot()
    }

    pub(super) fn edit(&self, original: &NoticeSnapshot, edit: &NoticeEdit) -> Result<NoticeSave, NoticeSaveError> {
        let desk = self.desk()?;
        if let Some((key, source)) = edit.sources.first_key_value()
            && let Some(wanted) = source.enabled
            && self.conflict.swap(false, Ordering::Relaxed)
        {
            let wishes = original.notices().0.wishes;
            let other = if !wishes.sources_on.contains(key) && wanted != Some(true) {
                Some(true)
            } else if !wishes.sources_off.contains(key) && wanted != Some(false) {
                Some(false)
            } else {
                None
            };
            let change = NoticeSourceEdit { enabled: Some(other), ..Default::default() };
            let earlier = NoticeEdit { sources: [(key.clone(), change)].into(), ..Default::default() };
            let saved = desk.edit_notices_from(original, &earlier)?;
            println!("通知示例在别处修改 {key:?} → {other:?} {saved:?}");
        }
        let saved = desk.edit_notices_from(original, edit);
        if std::env::var_os("FUYU_STEPS").is_some() {
            println!("通知示例提交 {edit:?} → {saved:?}");
        }
        saved
    }
}
