use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Condvar, Mutex, MutexGuard, PoisonError,
    },
    thread,
    time::Duration,
};
use tauri::AppHandle;

#[cfg(windows)]
use crate::win32;
#[cfg(windows)]
use fuyu_kernel::background::process_key;
#[cfg(windows)]
use fuyu_platform::fullscreen_match::{FullscreenReport, OnScreen};
use crate::{
    island,
    kernel::{self, background::BackgroundSettings, settings::Stored},
};

pub use fuyu_kernel::system::fullscreen::ForegroundFullscreen;
use fuyu_kernel::system::fullscreen::FOREGROUND_FULLSCREEN_CHANGED_EVENT;

const POLL_INTERVAL: Duration = Duration::from_millis(800);

static STATE: Mutex<ForegroundFullscreen> = Mutex::new(ForegroundFullscreen {
    active: false,
    on_island_monitor: false,
});

#[cfg(windows)]
static NEVER_FULLSCREEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Watcher {
    app: Option<AppHandle>,
    desired: bool,
    running: bool,
    generation: u64,
}

static WATCHER: Mutex<Watcher> = Mutex::new(Watcher {
    app: None,
    desired: false,
    running: false,
    generation: 0,
});
static BELL: Condvar = Condvar::new();
static SETTINGS_LISTENING: AtomicBool = AtomicBool::new(false);

struct RunningGuard {
    generation: u64,
    armed: bool,
}

impl RunningGuard {
    fn new(generation: u64) -> Self {
        Self { generation, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for RunningGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut watcher = lock_watcher();
        if watcher.generation == self.generation {
            watcher.running = false;
            BELL.notify_all();
        }
    }
}

fn lock_watcher() -> MutexGuard<'static, Watcher> {
    WATCHER.lock().unwrap_or_else(PoisonError::into_inner)
}

fn should_watch(island_open: bool, needs_quiet_watch: bool) -> bool {
    island_open || needs_quiet_watch
}

#[cfg(windows)]
fn refresh_never_fullscreen() {
    let keys = kernel::settings().read::<BackgroundSettings>().not_fullscreen_keys();
    *NEVER_FULLSCREEN.lock().unwrap_or_else(PoisonError::into_inner) = keys;
}

#[cfg(windows)]
fn applied_to(report: FullscreenReport, listed: Vec<String>) -> Vec<String> {
    if report == FullscreenReport::Exclusive {
        return Vec::new();
    }
    listed
}

#[cfg(windows)]
fn is_listed(listed: &[String], path: impl FnOnce() -> Option<String>) -> bool {
    !listed.is_empty()
        && path()
            .and_then(|path| fuyu_kernel::system::foreground_app::file_name(&path))
            .is_some_and(|process| listed.contains(&process_key(&process)))
}

#[cfg(windows)]
fn read(app: &AppHandle, cached: &mut Option<(u64, windows::Win32::Foundation::HWND)>) -> ForegroundFullscreen {
    let front = win32::window::foreground_window();
    let own_process = std::process::id();
    let report = win32::notification_state::fullscreen_report();
    let shell = report != FullscreenReport::Nothing;
    let listed = applied_to(report, NEVER_FULLSCREEN.lock().unwrap_or_else(PoisonError::into_inner).clone());
    let never_fullscreen = |process: u32| is_listed(&listed, || win32::process::image_path(process));
    let window = win32::window::is_fullscreen_foreground_window(front, own_process, &never_fullscreen);
    let active = window || win32::window::reports_a_fullscreen_app(front, own_process, report, &never_fullscreen);
    let on_island_monitor = active && {
        let generation = island::lifecycle::generation();
        if cached.is_none_or(|(of, _)| of != generation) {
            *cached = island::main_window(app).ok().and_then(|window| window.hwnd().ok()).map(|hwnd| (generation, hwnd));
        }
        cached.is_none_or(|(_, island)| {
            win32::window::fullscreen_shares_monitor(front, island, own_process, report, &never_fullscreen)
        })
    };
    let state = ForegroundFullscreen { active, on_island_monitor };
    let signs = island::visibility_watch::FullscreenSigns {
        active,
        covers_island: state.covers_island(),
        shell,
        window,
    };
    island::visibility_watch::note_fullscreen(app, signs, front);
    state
}

#[cfg(windows)]
pub(crate) fn reports_a_fullscreen_app(report: FullscreenReport) -> bool {
    let listed = applied_to(report, NEVER_FULLSCREEN.lock().unwrap_or_else(PoisonError::into_inner).clone());
    win32::window::reports_a_fullscreen_app(win32::window::foreground_window(), std::process::id(), report, &|process| {
        is_listed(&listed, || win32::process::image_path(process))
    })
}

#[cfg(windows)]
pub(crate) fn windows_filling_screens(report: FullscreenReport) -> Vec<OnScreen> {
    let listed = applied_to(report, NEVER_FULLSCREEN.lock().unwrap_or_else(PoisonError::into_inner).clone());
    win32::window::windows_filling_screens(std::process::id(), &|process| is_listed(&listed, || win32::process::image_path(process)))
}

#[cfg(windows)]
fn own_cover_in_front() -> bool {
    let front = win32::window::foreground_window();
    win32::window::process_id(front) == std::process::id() && win32::window::covers_its_monitor(front)
}

#[cfg(not(windows))]
fn own_cover_in_front() -> bool {
    false
}

#[cfg(target_os = "macos")]
fn island_area(app: &AppHandle) -> Option<crate::macos::fullscreen::Area> {
    let (left, top, width, height) = if let Some(frame) = island::passthrough::cached_main_window_frame() {
        (frame.left, frame.top, frame.width, frame.height)
    } else {
        let window = island::main_window(app).ok()?;
        let scale = window.scale_factor().ok()?;
        let position = window.outer_position().ok()?.to_logical::<f64>(scale);
        let size = window.outer_size().ok()?.to_logical::<f64>(scale);
        (position.x, position.y, size.width, size.height)
    };
    let bounds = island::island_bounds_for_frame(left, top, width, height);
    Some(crate::macos::fullscreen::Area {
        x: bounds.left,
        y: bounds.top,
        width: bounds.width,
        height: bounds.height,
    })
}

#[cfg(target_os = "macos")]
pub(crate) fn island_on_display(app: &AppHandle, display: crate::macos::fullscreen::Area) -> bool {
    island_area(app).is_none_or(|area| {
        let displays = crate::macos::fullscreen::active_displays();
        crate::macos::fullscreen::area_shares_display(area, display, &displays)
    })
}

#[cfg(target_os = "macos")]
fn read(app: &AppHandle) -> ForegroundFullscreen {
    let Some(display) = crate::macos::fullscreen::fullscreen_display_in_front() else {
        return ForegroundFullscreen::default();
    };
    let on_island_monitor = island_on_display(app, display);
    ForegroundFullscreen { active: true, on_island_monitor }
}

fn read_once(app: &AppHandle) -> ForegroundFullscreen {
    if own_cover_in_front() {
        return get_foreground_fullscreen();
    }
    #[cfg(windows)]
    {
        let mut cached = None;
        read(app, &mut cached)
    }
    #[cfg(not(windows))]
    {
        read(app)
    }
}

fn reset_cached_state() -> bool {
    let cleared_fullscreen = {
        let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *state) != ForegroundFullscreen::default()
    };
    let cleared_app = super::foreground_app::clear_current();
    cleared_fullscreen || cleared_app
}

fn run_watcher(generation: u64, mut poll_once: impl FnMut()) {
    let mut guard = RunningGuard::new(generation);
    loop {
        if !lock_watcher().desired {
            let cleared = reset_cached_state();
            if cleared {
                crate::kernel::shell::world_changed();
            }
            let mut watcher = lock_watcher();
            if watcher.desired {
                continue;
            }
            if watcher.generation == generation {
                watcher.running = false;
            }
            guard.disarm();
            drop(watcher);
            BELL.notify_all();
            return;
        }
        poll_once();
        let watcher = lock_watcher();
        drop(
            BELL.wait_timeout_while(watcher, POLL_INTERVAL, |w| w.desired)
                .unwrap_or_else(PoisonError::into_inner),
        );
    }
}

fn spawn_with(mut watcher: MutexGuard<'static, Watcher>, body: impl FnOnce(u64) + Send + 'static) {
    if !watcher.desired || watcher.running {
        drop(watcher);
        BELL.notify_all();
        return;
    }
    watcher.generation = watcher.generation.wrapping_add(1);
    let generation = watcher.generation;
    watcher.running = true;
    drop(watcher);
    let spawned = thread::Builder::new()
        .name("foreground-fullscreen".into())
        .spawn(move || body(generation));
    if spawned.is_err() {
        let mut watcher = lock_watcher();
        if watcher.generation == generation {
            watcher.running = false;
        }
        drop(watcher);
        BELL.notify_all();
    }
}

fn run_app_watcher(app: AppHandle, generation: u64) {
    #[cfg(windows)]
    let mut cached = None;
    run_watcher(generation, || {
        let next = if own_cover_in_front() {
            get_foreground_fullscreen()
        } else {
            #[cfg(windows)]
            {
                read(&app, &mut cached)
            }
            #[cfg(not(windows))]
            {
                read(&app)
            }
        };
        let changed = {
            let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::replace(&mut *state, next) != next
        };
        if changed {
            let _ = crate::island::entry::tell(&app, FOREGROUND_FULLSCREEN_CHANGED_EVENT, next);
            crate::kernel::shell::world_changed();
        }
        super::foreground_app::poll(&app);
        #[cfg(windows)]
        {
            island::topmost_guard::check(&app, next.covers_island());
            island::visibility_watch::check(&app);
        }
    });
}

fn sync_demand(
    read_want: impl FnOnce() -> bool,
    spawn: impl FnOnce(MutexGuard<'static, Watcher>),
) {
    let mut watcher = lock_watcher();
    let want = read_want();
    watcher.desired = want;
    if !want {
        let cleared = !watcher.running && reset_cached_state();
        drop(watcher);
        BELL.notify_all();
        if cleared {
            crate::kernel::shell::world_changed();
        }
        return;
    }
    spawn(watcher);
}

pub(crate) fn sync() {
    sync_demand(
        || {
            should_watch(
                crate::kernel::shell::island_open(),
                kernel::settings().read::<BackgroundSettings>().needs_quiet_watch(),
            )
        },
        |watcher| {
            let Some(app) = watcher.app.clone() else {
                drop(watcher);
                return;
            };
            spawn_with(watcher, move |generation| run_app_watcher(app, generation));
        },
    );
}

pub(crate) fn start(app: &AppHandle) {
    {
        let mut watcher = lock_watcher();
        watcher.app = Some(app.clone());
    }
    super::foreground_app::refresh_settings();
    #[cfg(windows)]
    refresh_never_fullscreen();
    if !SETTINGS_LISTENING.swap(true, Ordering::SeqCst) {
        kernel::on_settings(|_, change| {
            if change.keys.contains(BackgroundSettings::KEY) {
                super::foreground_app::refresh_settings();
                #[cfg(windows)]
                refresh_never_fullscreen();
                sync();
            }
        });
    }
    sync();
}

pub(crate) fn active_now(app: &AppHandle) -> bool {
    if lock_watcher().running {
        get_foreground_fullscreen().active()
    } else {
        read_once(app).active()
    }
}

#[tauri::command]
pub fn get_foreground_fullscreen() -> ForegroundFullscreen {
    *STATE.lock().unwrap_or_else(|poison| poison.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{mpsc, Arc};
    use std::time::Instant;

    static TEST_SERIAL: Mutex<()> = Mutex::new(());

    fn wait_until(predicate: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if predicate() {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        predicate()
    }

    #[test]
    fn fullscreen_watch_only_runs_when_island_or_quiet_rules_need_it() {
        assert!(!should_watch(false, false));
        assert!(should_watch(true, false));
        assert!(should_watch(false, true));
        assert!(should_watch(true, true));
    }

    #[cfg(windows)]
    #[test]
    fn the_list_matches_the_program_file_and_is_left_out_for_exclusive_full_screen() {
        let listed = vec!["player".to_string()];
        let at = |path: &str| Some(path.to_string());
        assert!(is_listed(&listed, || at("C:\\Apps\\Player.EXE")));
        assert!(!is_listed(&listed, || at("C:\\Player\\other.exe")));
        assert!(!is_listed(&listed, || None));
        assert!(!is_listed(&[], || panic!("an empty list needs no program name")));

        for report in [FullscreenReport::Nothing, FullscreenReport::Busy, FullscreenReport::Presenting] {
            assert_eq!(applied_to(report, listed.clone()), listed);
        }
        assert!(applied_to(FullscreenReport::Exclusive, listed).is_empty());
    }

    #[test]
    fn fullscreen_watcher_starts_exits_and_restarts_with_demand() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        {
            let mut watcher = lock_watcher();
            watcher.desired = false;
        }
        BELL.notify_all();
        assert!(wait_until(|| !lock_watcher().running));

        {
            let mut watcher = lock_watcher();
            watcher.desired = true;
            spawn_with(watcher, |generation| run_watcher(generation, || {}));
        }
        assert!(wait_until(|| lock_watcher().running));

        {
            let mut watcher = lock_watcher();
            watcher.desired = false;
        }
        BELL.notify_all();
        assert!(wait_until(|| !lock_watcher().running));

        {
            let mut watcher = lock_watcher();
            watcher.desired = true;
            spawn_with(watcher, |generation| run_watcher(generation, || {}));
        }
        assert!(wait_until(|| lock_watcher().running));

        {
            let mut watcher = lock_watcher();
            watcher.desired = false;
        }
        BELL.notify_all();
        assert!(wait_until(|| !lock_watcher().running));
    }

    #[test]
    fn concurrent_sync_cannot_overwrite_newer_demand_with_stale_value() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        {
            let mut watcher = lock_watcher();
            watcher.desired = false;
        }
        BELL.notify_all();
        assert!(wait_until(|| !lock_watcher().running));

        let demand = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let demand_b = Arc::clone(&demand);
        let thread_b = thread::spawn(move || {
            rx.recv().unwrap();
            sync_demand(
                || demand_b.load(Ordering::SeqCst),
                |watcher| spawn_with(watcher, |generation| run_watcher(generation, || {})),
            );
        });

        let demand_a = Arc::clone(&demand);
        sync_demand(
            || {
                let current = demand_a.load(Ordering::SeqCst);
                demand_a.store(true, Ordering::SeqCst);
                let _ = tx.send(());
                thread::sleep(Duration::from_millis(40));
                current
            },
            |watcher| spawn_with(watcher, |generation| run_watcher(generation, || {})),
        );
        thread_b.join().unwrap();

        assert!(lock_watcher().desired, "stale false sync must not overwrite newer true demand");
        assert!(wait_until(|| lock_watcher().running));

        {
            let mut watcher = lock_watcher();
            watcher.desired = false;
        }
        BELL.notify_all();
        assert!(wait_until(|| !lock_watcher().running));
    }
}
