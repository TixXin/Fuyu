use std::time::{Duration, Instant};

use tauri::WebviewWindow;
use windows::Win32::Foundation::HWND;

use crate::win32::z_order;

const SCAN_LIMIT: usize = 64;
const RETRY: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) struct CardLayer {
    last_raise: Option<Instant>,
}

impl CardLayer {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn keep_above(&mut self, overlay: &WebviewWindow, island: &WebviewWindow) {
        if self.last_raise.is_some_and(|at| at.elapsed() < RETRY) {
            return;
        }
        let (Ok(overlay_handle), Ok(island_handle)) = (overlay.hwnd(), island.hwnd()) else {
            return;
        };
        if z_order::windows_above(island_handle, SCAN_LIMIT).contains(&overlay_handle) {
            return;
        }
        self.last_raise = Some(Instant::now());
        let raw = overlay_handle.0 as isize;
        let _ = overlay.run_on_main_thread(move || {
            if !z_order::set_topmost(HWND(raw as *mut _), true) {
                eprintln!("could not lift the onboarding card above the island");
            }
        });
    }
}
