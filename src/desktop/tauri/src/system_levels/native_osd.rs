use std::{
    path::PathBuf,
    sync::{Mutex, OnceLock, PoisonError},
};

use tauri::{AppHandle, Manager};

use crate::{home_dir::fuyu_home, win32::native_osd as win32_osd};

use fuyu_kernel::system_levels::native_osd_state::{
    is_osd_host_process, HiddenOsdRecord, NativeOsdController, OsdBackend, OsdWindowCandidate,
    CLASSIC_OSD_CHILD_CLASS, CLASSIC_OSD_CLASS, STATE_FILE_NAME, XAML_BRIDGE_CHILD_CLASS,
    XAML_OSD_CLASS,
};

struct Win32OsdBackend;

fn candidate_from_raw(raw: win32_osd::RawWindowInfo) -> OsdWindowCandidate {
    OsdWindowCandidate {
        hwnd: raw.hwnd,
        pid: raw.pid,
        process_name: raw.process_name,
        class_name: raw.class_name,
        title: raw.title,
        width: raw.width,
        height: raw.height,
        is_topmost: raw.is_topmost,
        is_no_activate: raw.is_no_activate,
        is_tool_window: raw.is_tool_window,
        direct_ui_child: raw.direct_ui_child,
        has_xaml_bridge_child: raw.has_xaml_bridge_child,
    }
}

impl OsdBackend for Win32OsdBackend {
    fn find_osd_windows(&self) -> Vec<OsdWindowCandidate> {
        win32_osd::enumerate_osd_candidates(
            CLASSIC_OSD_CLASS,
            CLASSIC_OSD_CHILD_CLASS,
            XAML_OSD_CLASS,
            XAML_BRIDGE_CHILD_CLASS,
        )
        .into_iter()
        .map(candidate_from_raw)
        .collect()
    }

    fn hide_window(&self, record: &HiddenOsdRecord) -> bool {
        win32_osd::hide_osd_window(record.hwnd, record.child_hwnd)
    }

    fn verify_window(&self, record: &HiddenOsdRecord) -> bool {
        win32_osd::verify_window_identity(
            record.hwnd,
            record.pid,
            &record.class_name,
            &record.process_name,
        )
    }

    fn restore_window(&self, record: &HiddenOsdRecord) {
        win32_osd::restore_osd_window(record.hwnd, record.child_hwnd, CLASSIC_OSD_CHILD_CLASS);
    }

    fn restore_orphaned_classic_children(&self) {
        win32_osd::restore_orphaned_classic_children(
            CLASSIC_OSD_CLASS,
            CLASSIC_OSD_CHILD_CLASS,
            is_osd_host_process,
        );
    }
}

struct Runtime {
    controller: NativeOsdController<Win32OsdBackend>,
    hook: Option<win32_osd::OsdShowHook>,
}

static STATE_PATH: OnceLock<PathBuf> = OnceLock::new();
static RUNTIME: OnceLock<Mutex<Runtime>> = OnceLock::new();

fn runtime() -> &'static Mutex<Runtime> {
    RUNTIME.get_or_init(|| {
        let state_path = STATE_PATH.get().cloned();
        Mutex::new(Runtime {
            controller: NativeOsdController::new(Win32OsdBackend, state_path),
            hook: None,
        })
    })
}

fn on_window_shown(raw_hwnd: isize) {
    let Some(raw) = win32_osd::inspect_window(
        raw_hwnd,
        CLASSIC_OSD_CLASS,
        CLASSIC_OSD_CHILD_CLASS,
        XAML_OSD_CLASS,
        XAML_BRIDGE_CHILD_CLASS,
    ) else {
        return;
    };
    let candidate = candidate_from_raw(raw);
    let mut guard = runtime().lock().unwrap_or_else(PoisonError::into_inner);
    guard.controller.suppress_candidate(&candidate);
}

pub(crate) fn init(app: &AppHandle) {
    if let Ok(home) = fuyu_home(app.path()) {
        let _ = STATE_PATH.set(home.join(STATE_FILE_NAME));
    }
    let mut guard = runtime().lock().unwrap_or_else(PoisonError::into_inner);
    let _ = guard.controller.recover_from_disk();
}

pub(crate) fn set_enabled(enabled: bool) {
    if enabled {
        let needs_hook = {
            let mut guard = runtime().lock().unwrap_or_else(PoisonError::into_inner);
            guard.controller.set_enabled(true);
            guard.hook.is_none()
        };
        if needs_hook {
            if let Some(hook) = win32_osd::OsdShowHook::start(on_window_shown) {
                let mut guard = runtime().lock().unwrap_or_else(PoisonError::into_inner);
                if guard.controller.is_enabled() && guard.hook.is_none() {
                    guard.hook = Some(hook);
                } else {
                    drop(guard);
                    drop(hook);
                }
            }
        }
    } else {
        let hook_to_drop = {
            let mut guard = runtime().lock().unwrap_or_else(PoisonError::into_inner);
            guard.controller.set_enabled(false);
            guard.hook.take()
        };
        drop(hook_to_drop);
    }
}

pub(crate) fn notify_level_change() {
    let mut guard = runtime().lock().unwrap_or_else(PoisonError::into_inner);
    if guard.controller.is_enabled() {
        let _ = guard.controller.suppress_visible_now();
    }
}

pub(crate) fn shutdown() {
    set_enabled(false);
}
