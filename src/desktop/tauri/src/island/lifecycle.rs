use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Mutex, PoisonError,
    },
    thread,
    time::{Duration, Instant},
};

use tauri::{AppHandle, WebviewWindow, WebviewWindowBuilder};

use super::{
    apply_stage_geometry,
    entry::Reveal,
    main_window, passthrough,
    state::{mutate_window_state, read_window_state, IslandMode, IslandWindowState},
    watch, WINDOW_LABEL,
};

const NO_ISLAND_ENV: &str = "FUYU_START_WITHOUT_ISLAND";
const MAIN_THREAD_WAIT: Duration = Duration::from_secs(20);
const GONE_WAIT: Duration = Duration::from_secs(5);
const GONE_POLL: Duration = Duration::from_millis(10);
const VISIT_UNUSED: Duration = Duration::from_secs(60);
const VISIT_OVER: Duration = Duration::from_secs(10);

static LAST_GENERATION: AtomicU64 = AtomicU64::new(0);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static KEPT: AtomicBool = AtomicBool::new(true);
static VISIT: AtomicU64 = AtomicU64::new(0);
static PENDING_REVEAL: Mutex<Option<Reveal>> = Mutex::new(None);
static CHANGING: Mutex<()> = Mutex::new(());

pub(crate) fn generation() -> u64 {
    GENERATION.load(Ordering::SeqCst)
}

pub(super) fn alive(generation: u64) -> bool {
    generation != 0 && self::generation() == generation
}

pub(crate) fn kept() -> bool {
    KEPT.load(Ordering::SeqCst)
}

pub(crate) fn keep() {
    KEPT.store(true, Ordering::SeqCst);
    VISIT.fetch_add(1, Ordering::SeqCst);
}

fn starts_without_island(value: Option<&str>) -> bool {
    value == Some("1")
}

pub(crate) fn open_at_startup(app: &AppHandle) {
    super::shortcuts::sync(app);
    if starts_without_island(std::env::var(NO_ISLAND_ENV).ok().as_deref()) || !crate::desktop_forms::island_on(app) {
        KEPT.store(false, Ordering::SeqCst);
        crate::startup_trace::release_first_frame_gate();
        return;
    }
    if let Err(error) = open(app) {
        eprintln!("could not open the island window: {error}");
        crate::startup_trace::release_first_frame_gate();
    }
}

fn reveal_priority(reveal: Reveal) -> u8 {
    match reveal {
        Reveal::AsIs => 0,
        Reveal::Show => 1,
        Reveal::Prepare => 2,
        Reveal::Shortcut => 3,
    }
}

fn merge_reveal(current: Option<Reveal>, next: Reveal) -> Reveal {
    match current {
        Some(existing) if reveal_priority(existing) >= reveal_priority(next) => existing,
        _ => next,
    }
}

pub(super) fn open_later(app: &AppHandle, reveal: Reveal) {
    {
        let mut pending = PENDING_REVEAL.lock().unwrap_or_else(PoisonError::into_inner);
        *pending = Some(merge_reveal(*pending, reveal));
    }
    let app = app.clone();
    let spawned = thread::Builder::new().name("island-open".into()).spawn(move || {
        if let Err(error) = open(&app) {
            eprintln!("could not open the island window: {error}");
            return;
        }
        if !kept() {
            end_visit_after(&app, VISIT_UNUSED);
        }
    });
    if let Err(error) = spawned {
        eprintln!("could not open the island window: {error}");
    }
}

pub(super) fn take_pending_reveal() -> Option<Reveal> {
    PENDING_REVEAL.lock().unwrap_or_else(PoisonError::into_inner).take()
}

fn rest() -> IslandWindowState {
    mutate_window_state(|state| {
        *state = at_rest(*state);
        *state
    })
}

fn at_rest(state: IslandWindowState) -> IslandWindowState {
    IslandWindowState {
        mode: IslandMode::Collapsed,
        is_tucked: false,
        is_dimmed: false,
        is_dragging: false,
        out_at_top: false,
        game_passthrough: false,
        accepts_file_drop: false,
        shown_auto_form: None,
        ..state
    }
}

pub(crate) fn open(app: &AppHandle) -> Result<WebviewWindow, String> {
    let _changing = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Ok(window) = main_window(app) {
        return Ok(window);
    }
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == WINDOW_LABEL)
        .ok_or("The island window is missing from the configuration.")?;
    let window = WebviewWindowBuilder::from_config(app, config)
        .and_then(WebviewWindowBuilder::build)
        .map_err(|error| error.to_string())?;
    crate::startup_trace::mark_window(WINDOW_LABEL, "created");
    let generation = LAST_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    GENERATION.store(generation, Ordering::SeqCst);
    let state = rest();
    let stage = window.clone();
    on_main_thread(app, move || prepare(&stage, state))?;
    watch::start_window_watch(window.clone(), generation);
    passthrough::start_cursor_passthrough_loop(window.clone(), generation);
    #[cfg(target_os = "macos")]
    super::space_switch::init(app);
    crate::tray::refresh_now(app);
    crate::companion_windows::refresh();
    crate::kernel::outlet::refresh();
    crate::system::fullscreen::sync();
    Ok(window)
}

fn prepare(window: &WebviewWindow, state: IslandWindowState) {
    #[cfg(target_os = "macos")]
    {
        if let Err(error) = crate::macos::island_panel::make_panel(window) {
            eprintln!("failed to make the island a panel: {error}");
        }
        crate::macos::island_panel::refresh_top_space(window);
        passthrough::note_main_window_dirty();
    }
    #[cfg(windows)]
    if let Err(error) = super::position_guard::install(window) {
        eprintln!("failed to guard island window position: {error}");
    }
    if let Err(error) = apply_stage_geometry(window, state, false) {
        eprintln!("failed to size and position island window: {error}");
    }
}

fn on_main_thread<T: Send + 'static>(app: &AppHandle, run: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    let (sender, receiver) = mpsc::sync_channel(1);
    app.run_on_main_thread(move || {
        let _ = sender.send(run());
    })
    .map_err(|error| error.to_string())?;
    receiver.recv_timeout(MAIN_THREAD_WAIT).map_err(|_| "The main thread did not answer in time.".to_string())
}

pub(crate) fn close(app: &AppHandle) -> Result<(), String> {
    let _changing = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let Ok(window) = main_window(app) else {
        return Ok(());
    };
    KEPT.store(false, Ordering::SeqCst);
    close_window(app, window)
}

fn close_window(app: &AppHandle, window: WebviewWindow) -> Result<(), String> {
    GENERATION.store(0, Ordering::SeqCst);
    VISIT.fetch_add(1, Ordering::SeqCst);
    take_pending_reveal();
    watch::wake();
    super::stop_position_animation();
    crate::tray_menu::island_menu::hide_if_open(app);
    super::taskbar::lift(&window);
    #[cfg(windows)]
    super::glass_capture::stop(window.hwnd().ok());
    super::banner_hit::forget();
    passthrough::set_island_cursor_tracking(false);
    crate::webview_memory::forget(WINDOW_LABEL);
    let handle = app.clone();
    on_main_thread(app, move || {
        #[cfg(target_os = "macos")]
        crate::macos::island_panel::forget_panel(&handle, WINDOW_LABEL);
        #[cfg(not(target_os = "macos"))]
        drop(handle);
        window.destroy().map_err(|error| error.to_string())
    })??;
    #[cfg(target_os = "macos")]
    passthrough::forget_main_window();
    let deadline = Instant::now() + GONE_WAIT;
    while main_window(app).is_ok() {
        if Instant::now() >= deadline {
            return Err("The island window did not close in time.".into());
        }
        thread::sleep(GONE_POLL);
    }
    rest();
    crate::system::fullscreen::sync();
    Ok(())
}

pub(super) fn hidden_by_user(app: &AppHandle) {
    if kept() {
        return;
    }
    let app = app.clone();
    let spawned = thread::Builder::new().name("island-hidden".into()).spawn(move || {
        let _changing = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(window) = main_window(&app).ok().filter(|_| !kept()) else {
            return;
        };
        if let Err(error) = close_window(&app, window) {
            eprintln!("could not close the island window: {error}");
        }
    });
    if let Err(error) = spawned {
        eprintln!("could not close the island window: {error}");
    }
}

pub(super) fn mode_changed(app: &AppHandle, was_expanded: bool, expanded: bool) {
    if kept() || was_expanded == expanded {
        return;
    }
    if expanded {
        VISIT.fetch_add(1, Ordering::SeqCst);
    } else {
        end_visit_after(app, VISIT_OVER);
    }
}

fn end_visit_after(app: &AppHandle, delay: Duration) {
    let visit = VISIT.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    let spawned = thread::Builder::new().name("island-visit".into()).spawn(move || {
        let mut wait = delay;
        loop {
            thread::sleep(wait);
            let _changing = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
            match visit_now(VISIT.load(Ordering::SeqCst) == visit, kept(), read_window_state()) {
                Visit::Kept => return,
                Visit::Busy => wait = VISIT_OVER,
                Visit::Over => {
                    if let Some(Err(error)) = main_window(&app).ok().map(|window| close_window(&app, window)) {
                        eprintln!("could not close the island window: {error}");
                    }
                    return;
                }
            }
        }
    });
    if let Err(error) = spawned {
        eprintln!("could not schedule closing the island window: {error}");
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Visit {
    Over,
    Busy,
    Kept,
}

fn visit_now(same_visit: bool, kept: bool, state: IslandWindowState) -> Visit {
    if !same_visit || kept || matches!(state.mode, IslandMode::Expanded) {
        Visit::Kept
    } else if matches!(state.mode, IslandMode::Preview) || state.is_dragging {
        Visit::Busy
    } else {
        Visit::Over
    }
}

#[cfg(test)]
mod tests {
    use super::{alive, at_rest, starts_without_island, visit_now, Visit, GENERATION};
    use crate::island::state::{IslandMode, IslandPosition, IslandWindowState};
    use std::sync::atomic::Ordering;

    #[test]
    fn a_loop_of_an_earlier_window_knows_it_is_over() {
        GENERATION.store(7, Ordering::SeqCst);
        assert!(alive(7));
        assert!(!alive(6));
        GENERATION.store(0, Ordering::SeqCst);
        assert!(!alive(7));
        assert!(!alive(0));
    }

    #[test]
    fn a_new_window_starts_collapsed_where_the_last_one_was() {
        let position = IslandPosition { x: 40, y: 900, edge: None, along: None, taskbar: false, screen: None };
        let left = IslandWindowState {
            mode: IslandMode::Expanded,
            is_tucked: true,
            is_dimmed: true,
            is_dragging: true,
            game_passthrough: true,
            custom_position: Some(position),
            collapsed_scale: 1.2,
            ..Default::default()
        };
        let rested = at_rest(left);
        assert!(matches!(rested.mode, IslandMode::Collapsed));
        assert!(!rested.is_tucked && !rested.is_dimmed && !rested.is_dragging && !rested.game_passthrough);
        assert_eq!(rested.custom_position, Some(position));
        assert_eq!(rested.collapsed_scale, 1.2);
    }

    #[test]
    fn an_island_opened_for_one_visit_closes_only_once_it_is_collapsed_again() {
        let collapsed = IslandWindowState::default();
        let expanded = IslandWindowState { mode: IslandMode::Expanded, ..collapsed };
        assert_eq!(visit_now(true, false, collapsed), Visit::Over);
        assert_eq!(visit_now(false, false, collapsed), Visit::Kept);
        assert_eq!(visit_now(true, true, collapsed), Visit::Kept);
        assert_eq!(visit_now(true, false, expanded), Visit::Kept);
    }

    #[test]
    fn a_visit_that_ends_during_a_preview_or_a_drag_is_looked_at_again() {
        let collapsed = IslandWindowState::default();
        let preview = IslandWindowState { mode: IslandMode::Preview, ..collapsed };
        let dragged = IslandWindowState { is_dragging: true, ..collapsed };
        for busy in [preview, dragged] {
            assert_eq!(visit_now(true, false, busy), Visit::Busy);
            assert_eq!(visit_now(false, false, busy), Visit::Kept);
            assert_eq!(visit_now(true, true, busy), Visit::Kept);
        }
    }

    #[test]
    fn only_the_exact_switch_starts_fuyu_without_the_island() {
        assert!(starts_without_island(Some("1")));
        for off in [None, Some(""), Some("0"), Some("true")] {
            assert!(!starts_without_island(off));
        }
    }

    #[test]
    fn pending_shortcut_reveal_is_not_downgraded_by_as_is_requests() {
        use super::{merge_reveal, Reveal};

        assert_eq!(merge_reveal(None, Reveal::AsIs), Reveal::AsIs);
        assert_eq!(merge_reveal(Some(Reveal::Shortcut), Reveal::AsIs), Reveal::Shortcut);
        assert_eq!(merge_reveal(Some(Reveal::Prepare), Reveal::AsIs), Reveal::Prepare);
        assert_eq!(merge_reveal(Some(Reveal::Show), Reveal::AsIs), Reveal::Show);
        assert_eq!(merge_reveal(Some(Reveal::AsIs), Reveal::Shortcut), Reveal::Shortcut);
        assert_eq!(merge_reveal(Some(Reveal::Show), Reveal::Shortcut), Reveal::Shortcut);
    }
}
