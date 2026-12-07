use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::fs_write::replace_file;

pub(crate) const CLASSIC_OSD_CLASS: &str = "NativeHWNDHost";
#[cfg(windows)]
pub(crate) const CLASSIC_OSD_CHILD_CLASS: &str = "DirectUIHWND";
pub(crate) const XAML_OSD_CLASS: &str = "XamlExplorerHostIslandWindow";
#[cfg(windows)]
pub(crate) const XAML_BRIDGE_CHILD_CLASS: &str = "Windows.UI.Composition.DesktopWindowContentBridge";
#[cfg(windows)]
pub(crate) const STATE_FILE_NAME: &str = "native-osd-state.json";

const MAX_CLASSIC_WIDTH: i32 = 640;
const MAX_CLASSIC_HEIGHT: i32 = 480;
const MIN_XAML_WIDTH: i32 = 40;
const MAX_XAML_WIDTH: i32 = 520;
const MIN_XAML_HEIGHT: i32 = 24;
const MAX_XAML_HEIGHT: i32 = 260;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum OsdWindowKind {
    ClassicNativeHost,
    XamlExplorerIsland,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OsdWindowCandidate {
    pub hwnd: isize,
    pub pid: u32,
    pub process_name: String,
    pub class_name: String,
    pub title: String,
    pub width: i32,
    pub height: i32,
    pub is_topmost: bool,
    pub is_no_activate: bool,
    pub is_tool_window: bool,
    pub direct_ui_child: Option<isize>,
    pub has_xaml_bridge_child: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HiddenOsdRecord {
    pub hwnd: isize,
    pub child_hwnd: Option<isize>,
    pub kind: OsdWindowKind,
    pub class_name: String,
    pub pid: u32,
    pub process_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersistedOsdState {
    pub active: bool,
    pub records: Vec<HiddenOsdRecord>,
}

pub(crate) trait OsdBackend {
    fn find_osd_windows(&self) -> Vec<OsdWindowCandidate>;
    fn hide_window(&self, record: &HiddenOsdRecord) -> bool;
    fn verify_window(&self, record: &HiddenOsdRecord) -> bool;
    fn restore_window(&self, record: &HiddenOsdRecord);
    fn restore_orphaned_classic_children(&self);
}

pub(crate) fn is_osd_host_process(process_name: &str) -> bool {
    let base = process_name
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(process_name)
        .trim();
    base.eq_ignore_ascii_case("explorer.exe") || base.eq_ignore_ascii_case("shellexperiencehost.exe")
}

pub(crate) fn classify_osd_window(candidate: &OsdWindowCandidate) -> Option<OsdWindowKind> {
    if candidate.hwnd == 0 || candidate.pid == 0 || !is_osd_host_process(&candidate.process_name) {
        return None;
    }
    let title = candidate.title.trim();
    if candidate.class_name == CLASSIC_OSD_CLASS {
        if !title.is_empty() || candidate.direct_ui_child.is_none() {
            return None;
        }
        if candidate.width < 0 || candidate.height < 0 {
            return None;
        }
        if (candidate.width > 0 || candidate.height > 0)
            && (candidate.width > MAX_CLASSIC_WIDTH || candidate.height > MAX_CLASSIC_HEIGHT)
        {
            return None;
        }
        return Some(OsdWindowKind::ClassicNativeHost);
    }
    if candidate.class_name == XAML_OSD_CLASS {
        let title_ok = title.is_empty() || title.eq_ignore_ascii_case("HardwareConfirmator");
        if !title_ok || !candidate.has_xaml_bridge_child {
            return None;
        }
        if !candidate.is_no_activate || !candidate.is_topmost {
            return None;
        }
        let size_ok = (MIN_XAML_WIDTH..=MAX_XAML_WIDTH).contains(&candidate.width)
            && (MIN_XAML_HEIGHT..=MAX_XAML_HEIGHT).contains(&candidate.height);
        if !size_ok {
            return None;
        }
        return Some(OsdWindowKind::XamlExplorerIsland);
    }
    None
}

pub(crate) fn record_from_candidate(candidate: &OsdWindowCandidate) -> Option<HiddenOsdRecord> {
    let kind = classify_osd_window(candidate)?;
    let child_hwnd = match kind {
        OsdWindowKind::ClassicNativeHost => candidate.direct_ui_child,
        OsdWindowKind::XamlExplorerIsland => None,
    };
    Some(HiddenOsdRecord {
        hwnd: candidate.hwnd,
        child_hwnd,
        kind,
        class_name: candidate.class_name.clone(),
        pid: candidate.pid,
        process_name: candidate
            .process_name
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&candidate.process_name)
            .to_ascii_lowercase(),
    })
}

pub(crate) struct NativeOsdController<B: OsdBackend> {
    backend: B,
    state_path: Option<PathBuf>,
    enabled: bool,
    records: Vec<HiddenOsdRecord>,
}

impl<B: OsdBackend> NativeOsdController<B> {
    pub(crate) fn new(backend: B, state_path: Option<PathBuf>) -> Self {
        Self {
            backend,
            state_path,
            enabled: false,
            records: Vec::new(),
        }
    }

    pub(crate) fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub(crate) fn recover_from_disk(&mut self) -> usize {
        let Some(path) = self.state_path.clone() else {
            return 0;
        };
        if !path.exists() {
            return 0;
        }
        let mut restored = 0;
        if let Ok(bytes) = fs::read(&path) {
            if let Ok(persisted) = serde_json::from_slice::<PersistedOsdState>(&bytes) {
                for record in &persisted.records {
                    if self.backend.verify_window(record) {
                        self.backend.restore_window(record);
                        restored += 1;
                    }
                }
            }
        }
        self.backend.restore_orphaned_classic_children();
        let _ = fs::remove_file(&path);
        restored
    }

    pub(crate) fn set_enabled(&mut self, enabled: bool) -> bool {
        if self.enabled == enabled {
            return false;
        }
        if enabled {
            self.enabled = true;
            self.persist_state();
            self.suppress_visible_now();
        } else {
            self.restore_all();
        }
        true
    }

    pub(crate) fn suppress_visible_now(&mut self) -> usize {
        if !self.enabled {
            return 0;
        }
        let candidates = self.backend.find_osd_windows();
        let mut count = 0;
        for candidate in candidates {
            if self.suppress_candidate(&candidate) {
                count += 1;
            }
        }
        count
    }

    pub(crate) fn suppress_candidate(&mut self, candidate: &OsdWindowCandidate) -> bool {
        if !self.enabled {
            return false;
        }
        let Some(record) = record_from_candidate(candidate) else {
            return false;
        };
        if !self.backend.hide_window(&record) {
            return false;
        }
        let changed = self.upsert_record(record);
        if changed {
            self.persist_state();
        }
        true
    }

    pub(crate) fn restore_all(&mut self) -> usize {
        self.enabled = false;
        let records = std::mem::take(&mut self.records);
        let mut restored = 0;
        for record in &records {
            if self.backend.verify_window(record) {
                self.backend.restore_window(record);
                restored += 1;
            }
        }
        self.backend.restore_orphaned_classic_children();
        self.clear_state_file();
        restored
    }

    fn upsert_record(&mut self, record: HiddenOsdRecord) -> bool {
        if let Some(existing) = self
            .records
            .iter_mut()
            .find(|item| item.hwnd == record.hwnd && item.pid == record.pid)
        {
            if *existing == record {
                return false;
            }
            *existing = record;
            return true;
        }
        self.records.push(record);
        true
    }

    fn persist_state(&self) {
        let Some(path) = self.state_path.as_deref() else {
            return;
        };
        let state = PersistedOsdState {
            active: self.enabled,
            records: self.records.clone(),
        };
        if let Ok(bytes) = serde_json::to_vec_pretty(&state) {
            let _ = write_state_file(path, &bytes);
        }
    }

    fn clear_state_file(&self) {
        if let Some(path) = self.state_path.as_deref() {
            let _ = fs::remove_file(path);
        }
    }
}

impl<B: OsdBackend> Drop for NativeOsdController<B> {
    fn drop(&mut self) {
        if self.enabled || !self.records.is_empty() {
            self.restore_all();
        }
    }
}

fn write_state_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    replace_file(path, bytes)
}

#[cfg(test)]
#[path = "native_osd_tests.rs"]
mod tests;
