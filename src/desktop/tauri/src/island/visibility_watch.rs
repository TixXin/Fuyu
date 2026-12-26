use std::sync::{Mutex, PoisonError};

use fuyu_kernel::home_dir::visibility_log::{self, Place, VisibilityEvent};
use tauri::{AppHandle, Manager, WebviewWindow};
use windows::Win32::Foundation::{HWND, RECT};

use super::{
    geometry::IslandOnScreen,
    state::{read_window_state, IslandMode, TuckStyle},
    taskbar::{self, OffTaskbar},
};
use crate::{taskbar_host, win32::window};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FullscreenSigns {
    pub(crate) active: bool,
    pub(crate) covers_island: bool,
    pub(crate) shell: bool,
    pub(crate) window: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct IslandSigns {
    shown: bool,
    cloaked: bool,
    hidden_by_user: bool,
    tucked: bool,
    game: bool,
    tuck_style: &'static str,
    place: Place,
}

#[derive(Debug)]
struct Seen {
    fullscreen: Option<FullscreenSigns>,
    island: Option<IslandSigns>,
    off_taskbar: Option<OffTaskbar>,
}

static SEEN: Mutex<Seen> = Mutex::new(Seen { fullscreen: None, island: None, off_taskbar: None });

fn replaced<T: PartialEq>(last: &mut Option<T>, next: T) -> bool {
    if last.as_ref() == Some(&next) {
        return false;
    }
    *last = Some(next);
    true
}

fn tuck_style_name(style: TuckStyle) -> &'static str {
    match style {
        TuckStyle::Edge => "edge",
        TuckStyle::Line => "line",
        TuckStyle::Hidden => "hidden",
    }
}

fn off_taskbar_name(reason: Option<OffTaskbar>) -> &'static str {
    match reason {
        None => "none",
        Some(OffTaskbar::NoRoom) => "no-room",
        Some(OffTaskbar::Hidden) => "hidden",
        Some(OffTaskbar::NoTaskbar) => "no-taskbar",
        Some(OffTaskbar::Unreadable) => "unreadable",
    }
}

fn note_taskbar(app: &AppHandle, island: &WebviewWindow) {
    let now = taskbar::reported();
    let before = std::mem::replace(&mut SEEN.lock().unwrap_or_else(PoisonError::into_inner).off_taskbar, now.reason);
    if before == now.reason {
        return;
    }
    let widest = taskbar_host::widest_part(island);
    let bar = taskbar_host::current(island).and_then(|dock| dock.bar);
    record(
        app,
        VisibilityEvent::Taskbar {
            docked: now.docked,
            placed: now.placed,
            reason: off_taskbar_name(now.reason),
            widest_class: widest.as_ref().map_or("", |widest| &widest.class),
            widest_width: widest.as_ref().map_or(0, |widest| widest.length),
            bar_width: bar.map_or(0, |bar| bar.right - bar.left),
        },
    );
}

fn pixel_rect(bounds: IslandOnScreen) -> RECT {
    RECT {
        left: bounds.left.round() as i32,
        top: bounds.top.round() as i32,
        right: (bounds.left + bounds.width).round() as i32,
        bottom: (bounds.top + bounds.height).round() as i32,
    }
}

fn place_of(rect: Option<RECT>, on_a_monitor: impl FnOnce(RECT) -> bool) -> Place {
    match rect {
        None => Place::Unknown,
        Some(rect) if rect.right <= rect.left || rect.bottom <= rect.top => Place::Empty,
        Some(rect) if on_a_monitor(rect) => Place::OnScreen,
        Some(_) => Place::OffScreen,
    }
}

fn record(app: &AppHandle, event: VisibilityEvent<'_>) {
    if let Ok(home) = crate::home_dir::fuyu_home(app.path()) {
        visibility_log::record(&home, env!("CARGO_PKG_VERSION"), event);
    }
}

pub(crate) fn note_fullscreen(app: &AppHandle, signs: FullscreenSigns, front: HWND) {
    if !replaced(&mut SEEN.lock().unwrap_or_else(PoisonError::into_inner).fullscreen, signs) {
        return;
    }
    record(
        app,
        VisibilityEvent::Fullscreen {
            active: signs.active,
            covers_island: signs.covers_island,
            shell: signs.shell,
            window: signs.window,
            front_is_fuyu: window::process_id(front) == std::process::id(),
            front_class: &window::class_name(front),
        },
    );
}

pub(crate) fn check(app: &AppHandle) {
    let Ok(island) = super::main_window(app) else {
        return;
    };
    note_taskbar(app, &island);
    let Ok(handle) = island.hwnd() else {
        return;
    };
    let state = read_window_state();
    let rect = super::passthrough::island_on_screen(&island).map(pixel_rect);
    let signs = IslandSigns {
        shown: window::is_visible(handle),
        cloaked: window::is_cloaked(handle),
        hidden_by_user: super::user_hidden(),
        tucked: state.is_tucked,
        game: state.game_passthrough,
        tuck_style: tuck_style_name(state.tuck_style),
        place: place_of(rect, window::is_on_a_monitor),
    };
    if !replaced(&mut SEEN.lock().unwrap_or_else(PoisonError::into_inner).island, signs) {
        return;
    }
    let rect = rect.unwrap_or_default();
    record(
        app,
        VisibilityEvent::Island {
            shown: signs.shown,
            cloaked: signs.cloaked,
            hidden_by_user: signs.hidden_by_user,
            tucked: signs.tucked,
            game: signs.game,
            tuck_style: signs.tuck_style,
            expanded: matches!(state.mode, IslandMode::Expanded),
            place: signs.place,
            rect: (rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_written_only_when_something_changed() {
        let idle = FullscreenSigns { active: false, covers_island: false, shell: false, window: false };
        let game = FullscreenSigns { active: true, covers_island: true, shell: true, window: true };
        let mut last = None;
        assert!(replaced(&mut last, idle));
        assert!(!replaced(&mut last, idle));
        assert!(replaced(&mut last, game));
        assert!(!replaced(&mut last, game));
        assert!(replaced(&mut last, idle));
    }

    #[test]
    fn place_tells_an_empty_island_from_one_outside_every_monitor() {
        let island = RECT { left: 100, top: 0, right: 440, bottom: 34 };
        assert_eq!(place_of(None, |_| true), Place::Unknown);
        assert_eq!(place_of(Some(RECT { bottom: 0, ..island }), |_| true), Place::Empty);
        assert_eq!(place_of(Some(island), |_| true), Place::OnScreen);
        assert_eq!(place_of(Some(island), |_| false), Place::OffScreen);
    }
}
