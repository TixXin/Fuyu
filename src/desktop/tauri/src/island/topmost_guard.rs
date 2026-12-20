#[cfg(windows)]
use std::{
    sync::{Mutex, OnceLock, PoisonError},
    time::Instant,
};

use fuyu_kernel::home_dir::zorder_log::ZOrderEvent;
#[cfg(windows)]
use tauri::{AppHandle, Manager};
#[cfg(windows)]
use windows::Win32::Foundation::{HWND, RECT};

#[cfg(windows)]
use crate::win32::{dwm, window, z_order};

#[cfg(windows)]
const SCAN_LIMIT: usize = 64;
const MAX_STREAK: u32 = 5;
const MAX_RESTORE_ATTEMPTS: usize = 5;
const RESTORE_WINDOW_MS: u64 = 60_000;
const RESTORE_WINDOW_SECS: u64 = 60;

const SHELL_CLASSES: &[&str] = &[
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "TaskSwitcherWnd",
    "ForegroundStaging",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "Shell_InputSwitchTopLevelWindow",
    "Xaml_WindowedPopupClass",
    "#32768",
    "tooltips_class32",
    "SysShadow",
    "IME",
    "MSCTFIME UI",
    "Microsoft.IME.UIManager.CandidateWindow.Host",
    "Progman",
    "WorkerW",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Bounds {
    pub(super) left: i32,
    pub(super) top: i32,
    pub(super) right: i32,
    pub(super) bottom: i32,
}

#[cfg(windows)]
impl Bounds {
    fn from_rect(rect: RECT) -> Self {
        Self {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct GuardCheckInput {
    pub(super) fullscreen_covers_island: bool,
    pub(super) allows_raise: bool,
    pub(super) island_visible: bool,
    pub(super) island_has_owner: bool,
    pub(super) island_is_topmost: bool,
    pub(super) island_ex_style: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CoverInfo {
    pub(super) handle: isize,
    pub(super) class_name: String,
    pub(super) ex_style: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum GuardAction {
    None,
    RestoreTopmost,
    RaiseOverCover { cover: CoverInfo },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum GuardLog {
    TopmostLost {
        ex_style: u32,
    },
    TopmostRestore {
        ok: bool,
        ex_style: u32,
    },
    TopmostGaveUp {
        attempts: u32,
        window_secs: u64,
        ex_style: u32,
    },
    CoverRaise {
        ok: bool,
        class_name: String,
        ex_style: u32,
    },
    CoverGaveUp {
        attempts: u32,
        class_name: String,
        ex_style: u32,
    },
}

impl GuardLog {
    pub(super) fn to_event(&self) -> ZOrderEvent<'_> {
        match self {
            Self::TopmostLost { ex_style } => ZOrderEvent::TopmostLost { ex_style: *ex_style },
            Self::TopmostRestore { ok, ex_style } => ZOrderEvent::TopmostRestore { ok: *ok, ex_style: *ex_style },
            Self::TopmostGaveUp {
                attempts,
                window_secs,
                ex_style,
            } => ZOrderEvent::TopmostGaveUp {
                attempts: *attempts,
                window_secs: *window_secs,
                ex_style: *ex_style,
            },
            Self::CoverRaise { ok, class_name, ex_style } => ZOrderEvent::CoverRaise {
                ok: *ok,
                class_name,
                ex_style: *ex_style,
            },
            Self::CoverGaveUp { attempts, class_name, ex_style } => ZOrderEvent::CoverGaveUp {
                attempts: *attempts,
                class_name,
                ex_style: *ex_style,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct GuardStep {
    pub(super) action: GuardAction,
    pub(super) log: Option<GuardLog>,
}

#[derive(Debug)]
pub(super) struct Streak {
    window: isize,
    count: u32,
}

impl Default for Streak {
    fn default() -> Self {
        Self::new()
    }
}

impl Streak {
    const fn new() -> Self {
        Self { window: 0, count: 0 }
    }

    pub(super) fn allow(&mut self, window: isize) -> bool {
        if self.window == window {
            self.count = self.count.saturating_add(1);
        } else {
            self.window = window;
            self.count = 1;
        }
        self.count <= MAX_STREAK
    }

    pub(super) fn clear(&mut self) {
        self.window = 0;
        self.count = 0;
    }
}

#[derive(Debug)]
struct RestoreQuota {
    timestamps: [u64; MAX_RESTORE_ATTEMPTS],
    len: usize,
}

impl RestoreQuota {
    const fn new() -> Self {
        Self {
            timestamps: [0; MAX_RESTORE_ATTEMPTS],
            len: 0,
        }
    }

    fn clear(&mut self) {
        self.len = 0;
    }

    fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn prune(&mut self, now_ms: u64) {
        let mut kept = 0usize;
        for index in 0..self.len {
            let ts = self.timestamps[index];
            if now_ms.saturating_sub(ts) < RESTORE_WINDOW_MS {
                self.timestamps[kept] = ts;
                kept += 1;
            }
        }
        self.len = kept;
    }

    fn record(&mut self, now_ms: u64) -> bool {
        self.prune(now_ms);
        if self.len >= MAX_RESTORE_ATTEMPTS {
            return false;
        }
        self.timestamps[self.len] = now_ms;
        self.len += 1;
        true
    }
}

#[derive(Debug)]
pub(super) struct GuardState {
    streak: Streak,
    restore_quota: RestoreQuota,
    restore_gave_up: bool,
    restore_logged_in_burst: bool,
    last_restore_ok: Option<bool>,
    cover_log_window: isize,
    last_cover_raise_ok: Option<bool>,
    gave_up_logged_window: isize,
}

impl Default for GuardState {
    fn default() -> Self {
        Self::new()
    }
}

impl GuardState {
    const fn new() -> Self {
        Self {
            streak: Streak::new(),
            restore_quota: RestoreQuota::new(),
            restore_gave_up: false,
            restore_logged_in_burst: false,
            last_restore_ok: None,
            cover_log_window: 0,
            last_cover_raise_ok: None,
            gave_up_logged_window: 0,
        }
    }

    fn clear_cover(&mut self) {
        self.streak.clear();
        self.cover_log_window = 0;
        self.last_cover_raise_ok = None;
        self.gave_up_logged_window = 0;
    }

    fn clear_lost_topmost(&mut self) {
        self.restore_quota.clear();
        self.restore_gave_up = false;
        self.restore_logged_in_burst = false;
        self.last_restore_ok = None;
    }

    pub(super) fn reset(&mut self) {
        self.clear_cover();
        self.clear_lost_topmost();
    }

    pub(super) fn evaluate(&mut self, input: GuardCheckInput, cover: Option<CoverInfo>, now_ms: u64) -> GuardStep {
        if input.fullscreen_covers_island || !input.allows_raise || !input.island_visible || input.island_has_owner {
            self.reset();
            return GuardStep {
                action: GuardAction::None,
                log: None,
            };
        }
        if !input.island_is_topmost {
            self.clear_cover();
            if self.restore_gave_up {
                return GuardStep {
                    action: GuardAction::None,
                    log: None,
                };
            }
            self.restore_quota.prune(now_ms);
            if self.restore_quota.is_empty() {
                self.restore_logged_in_burst = false;
                self.last_restore_ok = None;
            }
            if self.restore_quota.record(now_ms) {
                let log = if !self.restore_logged_in_burst {
                    self.restore_logged_in_burst = true;
                    Some(GuardLog::TopmostLost {
                        ex_style: input.island_ex_style,
                    })
                } else {
                    None
                };
                return GuardStep {
                    action: GuardAction::RestoreTopmost,
                    log,
                };
            }
            self.restore_gave_up = true;
            return GuardStep {
                action: GuardAction::None,
                log: Some(GuardLog::TopmostGaveUp {
                    attempts: MAX_RESTORE_ATTEMPTS as u32,
                    window_secs: RESTORE_WINDOW_SECS,
                    ex_style: input.island_ex_style,
                }),
            };
        }
        if self.restore_gave_up {
            self.clear_lost_topmost();
        } else {
            self.restore_quota.prune(now_ms);
            if self.restore_quota.is_empty() {
                self.restore_logged_in_burst = false;
                self.last_restore_ok = None;
            }
        }
        let Some(cover) = cover else {
            self.clear_cover();
            return GuardStep {
                action: GuardAction::None,
                log: None,
            };
        };
        if self.streak.allow(cover.handle) {
            if self.cover_log_window != cover.handle {
                self.cover_log_window = cover.handle;
                self.last_cover_raise_ok = None;
                self.gave_up_logged_window = 0;
            }
            return GuardStep {
                action: GuardAction::RaiseOverCover { cover },
                log: None,
            };
        }
        let log = if self.gave_up_logged_window != cover.handle {
            self.gave_up_logged_window = cover.handle;
            Some(GuardLog::CoverGaveUp {
                attempts: MAX_STREAK,
                class_name: cover.class_name,
                ex_style: cover.ex_style,
            })
        } else {
            None
        };
        GuardStep {
            action: GuardAction::None,
            log,
        }
    }

    pub(super) fn record_topmost_restore(&mut self, ok: bool, ex_style: u32) -> Option<GuardLog> {
        if self.last_restore_ok == Some(ok) {
            return None;
        }
        self.last_restore_ok = Some(ok);
        Some(GuardLog::TopmostRestore { ok, ex_style })
    }

    pub(super) fn record_cover_raise(
        &mut self,
        window: isize,
        class_name: String,
        ex_style: u32,
        ok: bool,
    ) -> Option<GuardLog> {
        if self.cover_log_window == window && self.last_cover_raise_ok == Some(ok) {
            return None;
        }
        self.cover_log_window = window;
        self.last_cover_raise_ok = Some(ok);
        Some(GuardLog::CoverRaise {
            ok,
            class_name,
            ex_style,
        })
    }
}

#[cfg(windows)]
static STATE: Mutex<GuardState> = Mutex::new(GuardState::new());

#[cfg(windows)]
fn monotonic_ms() -> u64 {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    u64::try_from(ORIGIN.get_or_init(Instant::now).elapsed().as_millis()).unwrap_or(u64::MAX)
}

#[cfg(windows)]
fn with_state<T>(use_it: impl FnOnce(&mut GuardState) -> T) -> T {
    use_it(&mut STATE.lock().unwrap_or_else(PoisonError::into_inner))
}

#[cfg(windows)]
pub(crate) fn reset_state() {
    with_state(GuardState::reset);
}

#[cfg(windows)]
fn record_guard_log(app: &AppHandle, log: &GuardLog) {
    if let Ok(home) = crate::home_dir::fuyu_home(app.path()) {
        fuyu_kernel::home_dir::zorder_log::record(&home, env!("CARGO_PKG_VERSION"), log.to_event());
    }
}

pub(super) fn is_shell_class(class: &str) -> bool {
    SHELL_CLASSES.contains(&class)
}

pub(super) fn is_topmost_lost(
    island_has_topmost_style: bool,
    above_windows_topmost: impl IntoIterator<Item = bool>,
) -> bool {
    !island_has_topmost_style || above_windows_topmost.into_iter().any(|topmost| !topmost)
}

pub(super) fn overlaps(a: &Bounds, b: &Bounds) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

pub(super) fn is_top_bar_rect(rect: &Bounds, monitor: &Bounds, work_area: &Bounds) -> bool {
    let top_inset = i64::from(work_area.top) - i64::from(monitor.top);
    let monitor_width = i64::from(monitor.right) - i64::from(monitor.left);
    if top_inset <= 0 || monitor_width <= 0 {
        return false;
    }
    let visible_left = i64::from(rect.left).max(i64::from(monitor.left));
    let visible_right = i64::from(rect.right).min(i64::from(monitor.right));
    let visible_width = visible_right - visible_left;
    if visible_width <= 0 || visible_width * 4 < monitor_width * 3 {
        return false;
    }
    let tolerance = (top_inset / 2).clamp(8, 24);
    let top = i64::from(rect.top);
    let bottom = i64::from(rect.bottom);
    let monitor_top = i64::from(monitor.top);
    let work_top = i64::from(work_area.top);
    top >= monitor_top - tolerance
        && top <= monitor_top + tolerance
        && bottom > monitor_top
        && bottom <= work_top + tolerance
}

pub(super) fn should_ignore_popup(
    popup_like: bool,
    click_through: bool,
    allow_top_bar: bool,
    rect: &Bounds,
    monitor_area: Option<(Bounds, Bounds)>,
) -> bool {
    if !popup_like {
        return false;
    }
    if click_through || !allow_top_bar {
        return true;
    }
    let Some((monitor, work_area)) = monitor_area else {
        return true;
    };
    !is_top_bar_rect(rect, &monitor, &work_area)
}

#[cfg(windows)]
fn island_handle(app: &AppHandle) -> Option<HWND> {
    super::main_window(app).ok()?.hwnd().ok()
}

#[cfg(windows)]
fn covering_window(island: HWND, above: &[HWND]) -> Option<CoverInfo> {
    let area = Bounds::from_rect(window::window_rect(island)?);
    let own_process = window::process_id(island);
    let own_class = window::class_name(island);
    let allow_top_bar = super::top_edge::flush_with_screen(super::state::read_window_state().under_menu_bar);
    let monitor_area = allow_top_bar
        .then(|| window::monitor_rects(island))
        .flatten()
        .map(|(monitor, work)| (Bounds::from_rect(monitor), Bounds::from_rect(work)));
    above.iter().copied().find_map(|candidate| {
        if !window::is_visible(candidate)
            || window::is_minimized(candidate)
            || !z_order::is_topmost(candidate)
            || window::process_id(candidate) == own_process
            || dwm::is_cloaked(candidate)
        {
            return None;
        }
        let rect = Bounds::from_rect(window::window_rect(candidate)?);
        if !overlaps(&rect, &area)
            || should_ignore_popup(
                z_order::is_popup_like(candidate),
                z_order::is_click_through(candidate),
                allow_top_bar,
                &rect,
                monitor_area,
            )
        {
            return None;
        }
        let class_name = window::class_name(candidate);
        if class_name == own_class || is_shell_class(&class_name) {
            return None;
        }
        Some(CoverInfo {
            handle: candidate.0 as isize,
            class_name,
            ex_style: z_order::ex_style(candidate),
        })
    })
}

#[cfg(windows)]
pub(crate) fn check(app: &AppHandle, fullscreen_covers_island: bool) {
    if fullscreen_covers_island || !super::layer::allows_raise() {
        with_state(GuardState::reset);
        return;
    }
    let Some(island) = island_handle(app) else {
        return;
    };
    let visible = window::is_visible(island);
    let has_owner = window::has_owner(island);
    let island_ex_style = z_order::ex_style(island);
    let island_has_topmost_style = z_order::is_topmost(island);
    let above = if visible && !has_owner {
        z_order::windows_above(island, SCAN_LIMIT)
    } else {
        Vec::new()
    };
    let island_is_topmost = !is_topmost_lost(
        island_has_topmost_style,
        above.iter().map(|&candidate| z_order::is_topmost(candidate)),
    );
    let cover = if visible && !has_owner && island_is_topmost {
        covering_window(island, &above)
    } else {
        None
    };
    let now_ms = monotonic_ms();
    let step = with_state(|state| {
        state.evaluate(
            GuardCheckInput {
                fullscreen_covers_island,
                allows_raise: true,
                island_visible: visible,
                island_has_owner: has_owner,
                island_is_topmost,
                island_ex_style,
            },
            cover,
            now_ms,
        )
    });
    if let Some(log) = step.log {
        record_guard_log(app, &log);
    }
    match step.action {
        GuardAction::None => {}
        GuardAction::RestoreTopmost => {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                if !super::layer::allows_raise() {
                    return;
                }
                if let Some(island) = island_handle(&handle) {
                    if !window::is_visible(island) || window::has_owner(island) {
                        return;
                    }
                    let ok = z_order::set_topmost(island, true);
                    let ex_style = z_order::ex_style(island);
                    if !ok {
                        eprintln!("could not restore topmost on the island window");
                    }
                    if let Some(log) = with_state(|state| state.record_topmost_restore(ok, ex_style)) {
                        record_guard_log(&handle, &log);
                    }
                }
            });
        }
        GuardAction::RaiseOverCover { cover } => {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                if !super::layer::allows_raise() {
                    return;
                }
                if let Some(island) = island_handle(&handle) {
                    let ok = z_order::set_topmost(island, true);
                    if !ok {
                        eprintln!("could not put the island back on top of the topmost windows");
                    }
                    if let Some(log) = with_state(|state| {
                        state.record_cover_raise(cover.handle, cover.class_name, cover.ex_style, ok)
                    }) {
                        record_guard_log(&handle, &log);
                    }
                }
            });
        }
    }
}

#[cfg(test)]
#[path = "topmost_guard_tests.rs"]
mod tests;
