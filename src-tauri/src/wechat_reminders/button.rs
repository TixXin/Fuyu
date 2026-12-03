use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;

use crate::win32;

const POLL: Duration = Duration::from_millis(500);
const SEARCH: Duration = Duration::from_secs(5);

fn step(removed: bool, visible: bool, minimized: bool) -> Option<bool> {
    match (removed, visible && minimized) {
        (false, true) => Some(false),
        (true, false) if visible => Some(true),
        _ => None,
    }
}

#[derive(Default)]
struct Keeper {
    window: Option<isize>,
    removed: bool,
    next: Option<Instant>,
    search: Option<Instant>,
}

fn handle(raw: isize) -> HWND {
    HWND(raw as *mut _)
}

fn alive(window: HWND) -> bool {
    win32::process::window_process_id(window) != 0
}

impl Keeper {
    fn tick(&mut self, on: bool, find: impl FnOnce() -> Option<HWND>) {
        if !on {
            self.restore();
            return;
        }
        let now = Instant::now();
        if self.next.is_some_and(|at| now < at) {
            return;
        }
        self.next = Some(now + POLL);
        let window = match self.window.map(handle).filter(|window| alive(*window)) {
            Some(window) => window,
            None => {
                self.removed = false;
                if self.search.is_some_and(|at| now < at) {
                    return;
                }
                self.search = Some(now + SEARCH);
                let Some(window) = find() else {
                    self.window = None;
                    return;
                };
                self.window = Some(window.0 as isize);
                window
            }
        };
        let visible = win32::window::is_visible(window);
        let minimized = win32::window::is_minimized(window);
        if let Some(shown) = step(self.removed, visible, minimized) {
            if win32::taskbar::set_button(window, shown) {
                self.removed = !shown;
            }
        }
    }

    fn restore(&mut self) {
        if let Some(window) = self.window.map(handle) {
            if self.removed && alive(window) && win32::window::is_visible(window) {
                win32::taskbar::set_button(window, true);
            }
        }
        self.removed = false;
    }
}

#[derive(Default)]
pub(super) struct Keepers {
    by_process: Vec<(u32, Keeper)>,
}

impl Keepers {
    pub(super) fn tick(&mut self, on: bool, windows: &[(u32, HWND)]) {
        if !on {
            self.restore();
            return;
        }
        self.by_process.retain_mut(|(process_id, keeper)| {
            let running = windows.iter().any(|(id, _)| id == process_id);
            if !running {
                keeper.restore();
            }
            running
        });
        for (process_id, window) in windows {
            let index = match self.by_process.iter().position(|(id, _)| id == process_id) {
                Some(index) => index,
                None => {
                    self.by_process.push((*process_id, Keeper::default()));
                    self.by_process.len() - 1
                }
            };
            let window = *window;
            self.by_process[index].1.tick(true, || Some(window));
        }
    }

    pub(super) fn restore(&mut self) {
        for (_, keeper) in &mut self.by_process {
            keeper.restore();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::step;

    #[test]
    fn minimized_leaves_the_taskbar_and_comes_back_once_restored() {
        assert_eq!(step(false, true, true), Some(false));
        assert_eq!(step(true, true, true), None);
        assert_eq!(step(true, true, false), Some(true));
        assert_eq!(step(false, true, false), None);
        assert_eq!(step(true, false, false), None);
        assert_eq!(step(false, false, false), None);
    }
}
