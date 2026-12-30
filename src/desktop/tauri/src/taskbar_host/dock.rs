use std::{
    sync::{Arc, Condvar, Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;
use fuyu_platform::fullscreen_match::{is_taskbar_covered, FullscreenReport, IntRect, OnScreen};
use tauri::{Emitter, WebviewWindow};
use windows::Win32::Foundation::{HWND, RECT};

use super::{
    flyout::{self, FlyoutWatch},
    layout::{self, BarEdge, Rect},
    snapshot::{self, Bar, Widest},
};
use crate::{
    system::fullscreen,
    win32::{notification_state, taskbar_shell, taskbar_slot, window},
};

pub(crate) const DOCK_CHANGED_EVENT: &str = "taskbar-dock-changed";
const TICK: Duration = Duration::from_millis(500);
const REUSE: Duration = Duration::from_millis(400);
const RETURN_SLACK_SHARE: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DockStatus {
    Shown,
    BarHidden,
    Fullscreen,
    NoRoom,
    NoTaskbar,
    Unreadable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockState {
    pub(crate) status: DockStatus,
    pub(crate) rect: Option<Rect>,
    pub(crate) edge: Option<BarEdge>,
    pub(crate) light: bool,
    pub(crate) bar: Option<Rect>,
    #[serde(skip)]
    pub(crate) room: i32,
}

type OnChange = Arc<dyn Fn() + Send + Sync>;

enum Kind {
    Window { width: f64, saved_flags: (bool, bool) },
    Reserved { width: i32, min: i32, prefer: Option<f64>, on_change: OnChange, slot: Option<isize> },
}

struct Docked {
    window: WebviewWindow,
    label: String,
    hwnd: isize,
    kind: Kind,
    order: u8,
    monitor: Option<Rect>,
    last: Option<DockState>,
    widest: Option<Widest>,
    raised: bool,
}

enum Changed {
    Emit(Box<(WebviewWindow, String, DockState)>),
    Call(OnChange),
}

#[derive(Default)]
struct Shared {
    docked: Vec<Docked>,
    running: bool,
    wake: bool,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared { docked: Vec::new(), running: false, wake: false });
static WAKE: Condvar = Condvar::new();

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn margin(bar: Rect, edge: BarEdge) -> i32 {
    let thickness = if edge.horizontal() { bar.bottom - bar.top } else { bar.right - bar.left };
    (thickness / 6).max(4)
}

pub(crate) fn handle(window: &WebviewWindow) -> Option<HWND> {
    window.hwnd().ok().filter(|handle| !handle.is_invalid())
}

fn monitor_of(hwnd: HWND, bars: &[Bar]) -> Option<Rect> {
    let rect = window::window_rect(hwnd)?;
    let (x, y) = ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
    bars.iter().find(|bar| bar.monitor.contains(x, y)).map(|bar| bar.monitor)
}

fn take(docked: &mut Vec<Docked>, label: &str) -> Option<Docked> {
    docked.iter().position(|item| item.label == label).map(|index| docked.remove(index))
}

fn insert(window: WebviewWindow, hwnd: HWND, kind: Kind, order: u8, monitor: Option<Rect>) {
    let label = window.label().to_string();
    let mut shared = shared();
    let _ = take(&mut shared.docked, &label);
    shared.docked.push(Docked { window, label, hwnd: hwnd.0 as isize, kind, order, monitor, last: None, widest: None, raised: false });
    shared.docked.sort_by_key(|item| item.order);
    shared.wake = true;
    if !shared.running {
        shared.running = true;
        thread::spawn(run);
    }
    WAKE.notify_all();
}

pub(crate) fn dock(window: WebviewWindow, width: f64, order: u8) -> Result<(), String> {
    let hwnd = handle(&window).ok_or_else(|| "The window has no native handle.".to_string())?;
    let monitor = monitor_of(hwnd, &snapshot::read());
    let previous = take(&mut shared().docked, window.label()).map(|item| item.kind);
    let saved_flags = match previous {
        Some(Kind::Window { saved_flags, .. }) => saved_flags,
        _ => taskbar_shell::extended_style_flags(hwnd),
    };
    taskbar_shell::set_extended_style_flags(hwnd, true, true);
    insert(window, hwnd, Kind::Window { width: width.max(1.0), saved_flags }, order, monitor);
    Ok(())
}

pub(crate) fn reserve(window: WebviewWindow, hwnd: HWND, monitor: Option<Rect>, (width, min): (i32, i32), order: u8, on_change: OnChange) {
    let previous = take(&mut shared().docked, window.label()).and_then(|item| match item.kind {
        Kind::Reserved { slot, .. } => slot,
        Kind::Window { .. } => None,
    });
    let slot = previous.or_else(|| taskbar_slot::create().map(|slot| slot.0 as isize));
    insert(window, hwnd, Kind::Reserved { width: width.max(1), min: min.max(1), prefer: None, on_change, slot }, order, monitor);
}

pub(crate) fn resize_reserved(window: &WebviewWindow, (width, min): (i32, i32)) {
    let mut shared = shared();
    let found = shared.docked.iter_mut().find(|item| item.label == window.label());
    if let Some(Kind::Reserved { width: reserved, min: smallest, .. }) = found.map(|item| &mut item.kind) {
        let next = (width.max(1), min.max(1));
        if (*reserved, *smallest) != next {
            (*reserved, *smallest) = next;
            shared.wake = true;
            WAKE.notify_all();
        }
    }
}

pub(crate) fn set_preferred(window: &WebviewWindow, along: Option<f64>) {
    let mut shared = shared();
    let found = shared.docked.iter_mut().find(|item| item.label == window.label());
    if let Some(Kind::Reserved { prefer, .. }) = found.map(|item| &mut item.kind) {
        let along = along.filter(|along| along.is_finite()).map(|along| along.clamp(0.0, 1.0));
        if *prefer != along {
            *prefer = along;
            shared.wake = true;
            WAKE.notify_all();
        }
    }
}

fn slot_of(item: &Docked) -> Option<HWND> {
    match item.kind {
        Kind::Reserved { slot: Some(slot), .. } => Some(HWND(slot as *mut _)),
        _ => None,
    }
}

fn raise_chain(slot: Option<HWND>, hwnd: HWND) {
    if let Some(slot) = slot {
        taskbar_shell::raise(slot);
    }
    taskbar_shell::raise(hwnd);
}

pub(crate) fn set_raised(window: &WebviewWindow, raised: bool) {
    let (slot, hwnd) = {
        let mut shared = shared();
        let Some(item) = shared.docked.iter_mut().find(|item| item.label == window.label()) else {
            return;
        };
        item.raised = raised;
        (slot_of(item), HWND(item.hwnd as *mut _))
    };
    if raised {
        raise_chain(slot, hwnd);
    }
}

pub(crate) fn current(window: &WebviewWindow) -> Option<DockState> {
    shared().docked.iter().find(|item| item.label == window.label()).and_then(|item| item.last)
}

pub(crate) fn widest_part(window: &WebviewWindow) -> Option<Widest> {
    shared().docked.iter().find(|item| item.label == window.label()).and_then(|item| item.widest.clone())
}

pub(crate) fn undock(window: &WebviewWindow) {
    let removed = take(&mut shared().docked, window.label());
    if let Some(item) = removed {
        let hwnd = HWND(item.hwnd as *mut _);
        taskbar_shell::set_owner(hwnd, None);
        match item.kind {
            Kind::Window { saved_flags, .. } => taskbar_shell::set_extended_style_flags(hwnd, saved_flags.0, saved_flags.1),
            Kind::Reserved { slot: Some(slot), .. } => taskbar_slot::close(HWND(slot as *mut _)),
            Kind::Reserved { .. } => {}
        }
    }
}

fn run() {
    let mut cached: Option<(Instant, Vec<Bar>)> = None;
    let mut flyouts = FlyoutWatch::default();
    loop {
        let woken = {
            let mut shared = shared();
            if !shared.wake {
                shared = WAKE.wait_timeout(shared, TICK).unwrap_or_else(PoisonError::into_inner).0;
            }
            let woken = shared.wake;
            shared.wake = false;
            if shared.docked.is_empty() {
                shared.running = false;
                return;
            }
            woken
        };
        let fresh = !woken || cached.as_ref().is_none_or(|(at, _)| at.elapsed() > REUSE);
        if fresh {
            cached = Some((Instant::now(), snapshot::read()));
        }
        if let Some((_, bars)) = &cached {
            tick(bars, flyouts.is_open());
        }
    }
}

fn bar_index(bars: &[Bar], monitor: Option<Rect>) -> Option<usize> {
    match monitor {
        Some(target) => bars.iter().position(|bar| bar.monitor == target),
        None => bars.iter().position(|bar| bar.primary).or_else(|| (!bars.is_empty()).then_some(0)),
    }
}

fn smallest(min: i32, last: Option<DockStatus>) -> i32 {
    if last == Some(DockStatus::NoRoom) {
        min + min / RETURN_SLACK_SHARE
    } else {
        min
    }
}

fn want_of(item: &Docked, bar: &Bar) -> layout::Want {
    let length = if bar.edge.horizontal() { (bar.rect.left, bar.rect.right) } else { (bar.rect.top, bar.rect.bottom) };
    match &item.kind {
        Kind::Window { width, .. } => {
            let size = (width * taskbar_shell::dpi_scale(HWND(item.hwnd as *mut _))).round() as i32;
            layout::Want { size, min: size, prefer: None }
        }
        Kind::Reserved { width, min, prefer, .. } => layout::Want {
            size: *width,
            min: smallest(*min, item.last.map(|last| last.status)),
            prefer: prefer.map(|along| length.0 + (along * f64::from(length.1 - length.0)).round() as i32),
        },
    }
}

enum CoveredBars {
    None,
    All,
    Under(Vec<OnScreen>),
}

impl CoveredBars {
    fn includes(&self, monitor: Rect) -> bool {
        let Rect { left, top, right, bottom } = monitor;
        match self {
            Self::None => false,
            Self::All => true,
            Self::Under(windows) => is_taskbar_covered(IntRect { left, top, right, bottom }, windows),
        }
    }
}

fn covered_bars(
    report: FullscreenReport,
    is_fullscreen_app: impl FnOnce(FullscreenReport) -> bool,
    windows: impl FnOnce(FullscreenReport) -> Vec<OnScreen>,
) -> CoveredBars {
    if report == FullscreenReport::Nothing {
        CoveredBars::None
    } else if is_fullscreen_app(report) {
        CoveredBars::All
    } else {
        CoveredBars::Under(windows(report))
    }
}

fn status_of(bar: &Bar, covered: bool, rect: Option<Rect>) -> DockStatus {
    match rect {
        _ if bar.hidden => DockStatus::BarHidden,
        _ if covered => DockStatus::Fullscreen,
        Some(_) => DockStatus::Shown,
        None if bar.readable => DockStatus::NoRoom,
        None => DockStatus::Unreadable,
    }
}

fn tick(bars: &[Bar], flyout_open: bool) {
    let covered = covered_bars(notification_state::fullscreen_report(), fullscreen::reports_a_fullscreen_app, fullscreen::windows_filling_screens);
    let light = taskbar_shell::uses_light_theme();
    let mut shared = shared();
    let docked = &mut shared.docked;
    let targets: Vec<Option<usize>> = docked.iter().map(|item| bar_index(bars, item.monitor)).collect();
    let mut states: Vec<DockState> = vec![DockState { status: DockStatus::NoTaskbar, rect: None, edge: None, light, bar: None, room: 0 }; docked.len()];
    for (bar_index, bar) in bars.iter().enumerate() {
        let members: Vec<usize> = (0..docked.len()).filter(|index| targets[*index] == Some(bar_index)).collect();
        if members.is_empty() {
            continue;
        }
        let wants: Vec<layout::Want> = members.iter().map(|index| want_of(&docked[*index], bar)).collect();
        let gap = margin(bar.rect, bar.edge);
        let is_covered = covered.includes(bar.monitor);
        let free = bar.free(gap);
        let longest = layout::longest(&free);
        let spans = layout::arrange(&free, bar.tray_start(), &wants, gap);
        for (slot, index) in members.iter().enumerate() {
            let rect = spans[slot].map(|span| layout::place(bar.rect, bar.edge.horizontal(), span));
            let room = if matches!(docked[*index].kind, Kind::Reserved { .. }) { longest } else { 0 };
            states[*index] = DockState { status: status_of(bar, is_covered, rect), rect, edge: Some(bar.edge), light, bar: Some(bar.rect), room };
        }
        if flyout_open {
            let mut places: Vec<_> = members.iter().map(|index| (docked[*index].last, states[*index])).collect();
            flyout::hold_places(&mut places);
            for (index, (_, state)) in members.iter().zip(places) {
                states[*index] = state;
            }
        }
    }
    for (item, target) in docked.iter_mut().zip(&targets) {
        item.widest = target.and_then(|index| bars[index].widest.clone());
    }
    let changed: Vec<Changed> = docked
        .iter_mut()
        .enumerate()
        .filter_map(|(index, item)| apply(item, targets[index].map(|bar| bars[bar].handle), states[index]))
        .collect();
    let raised: Vec<(Option<isize>, isize)> = shared
        .docked
        .iter()
        .filter(|item| item.raised)
        .map(|item| (slot_of(item).map(|slot| slot.0 as isize), item.hwnd))
        .collect();
    drop(shared);
    raised.into_iter().for_each(|(slot, hwnd)| raise_chain(slot.map(|slot| HWND(slot as *mut _)), HWND(hwnd as *mut _)));
    for change in changed {
        match change {
            Changed::Emit(emit) => {
                let (window, label, state) = *emit;
                let _ = window.emit_to(label.as_str(), DOCK_CHANGED_EVENT, state);
            }
            Changed::Call(on_change) => on_change(),
        }
    }
}

fn keep_owner(handle: HWND, owner: HWND) {
    if taskbar_shell::owner(handle) != Some(owner) {
        taskbar_shell::set_owner(handle, Some(owner));
    }
}

fn place_slot(slot: HWND, state: DockState) {
    match (state.status, state.rect) {
        (DockStatus::Shown, Some(rect)) => {
            let target = RECT { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom };
            if window::window_rect(slot).is_none_or(|current| current != target) {
                taskbar_shell::move_to(slot, target);
            }
            if !window::is_visible(slot) {
                taskbar_slot::show(slot, true);
                taskbar_shell::raise(slot);
            }
        }
        _ if window::is_visible(slot) => taskbar_slot::show(slot, false),
        _ => {}
    }
}

fn apply(item: &mut Docked, taskbar: Option<HWND>, state: DockState) -> Option<Changed> {
    let hwnd = HWND(item.hwnd as *mut _);
    let slot = slot_of(item);
    if let Some(taskbar) = taskbar {
        keep_owner(slot.unwrap_or(hwnd), taskbar);
    }
    if let Some(slot) = slot {
        keep_owner(hwnd, slot);
        place_slot(slot, state);
    }
    let changed = item.last.replace(state) != Some(state);
    if let Kind::Reserved { on_change, .. } = &item.kind {
        return changed.then(|| Changed::Call(on_change.clone()));
    }
    if let (DockStatus::Shown, Some(rect)) = (state.status, state.rect) {
        let target = RECT { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom };
        if window::window_rect(hwnd).is_none_or(|current| current != target) {
            taskbar_shell::move_to(hwnd, target);
        }
    }
    changed.then(|| Changed::Emit(Box::new((item.window.clone(), item.label.clone(), state))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fuyu_platform::fullscreen_match::{reports_a_fullscreen_app, win32_fill, Win32FullscreenCandidate};

    fn bar(monitor: Rect, primary: bool) -> Bar {
        Bar {
            handle: HWND::default(),
            rect: Rect::new(monitor.left, monitor.bottom - 48, monitor.right, monitor.bottom),
            monitor,
            primary,
            edge: BarEdge::Bottom,
            hidden: false,
            parts: Vec::new(),
            readable: true,
            widest: None,
        }
    }

    #[test]
    fn bar_index_keeps_explicit_monitor_without_falling_back_to_primary() {
        let upper = Rect::new(0, -1080, 1920, 0);
        let lower = Rect::new(0, 0, 1920, 1080);
        let only_lower = [bar(lower, true)];
        assert_eq!(bar_index(&only_lower, Some(lower)), Some(0));
        assert_eq!(bar_index(&only_lower, Some(upper)), None);
        assert_eq!(bar_index(&only_lower, None), Some(0));

        let both = [bar(lower, true), bar(upper, false)];
        assert_eq!(bar_index(&both, Some(upper)), Some(1));
        assert_eq!(bar_index(&both, Some(lower)), Some(0));
    }

    #[test]
    fn coming_back_from_the_bottom_edge_needs_a_little_more_room_than_staying() {
        assert_eq!(smallest(44, None), 44);
        assert_eq!(smallest(44, Some(DockStatus::Shown)), 44);
        assert_eq!(smallest(44, Some(DockStatus::NoRoom)), 55);
    }

    #[test]
    fn a_bar_that_cannot_be_read_is_not_called_full() {
        let screen = Rect::new(0, 0, 1920, 1080);
        let read = bar(screen, true);
        let unread = Bar { readable: false, ..read.clone() };
        let hidden = Bar { hidden: true, ..unread.clone() };
        assert_eq!(status_of(&read, false, None), DockStatus::NoRoom);
        assert_eq!(status_of(&unread, false, None), DockStatus::Unreadable);
        assert_eq!(status_of(&unread, false, Some(screen)), DockStatus::Shown);
        assert_eq!(status_of(&hidden, false, None), DockStatus::BarHidden);
    }

    #[test]
    fn a_maximized_window_without_a_title_bar_only_hides_the_widgets_on_the_taskbar_it_covers() {
        let here = Rect::new(0, 0, 1920, 1080);
        let other = Rect::new(1920, 0, 3840, 1080);
        let on = |monitor: Rect| IntRect { left: monitor.left, top: monitor.top, right: monitor.right, bottom: monitor.bottom };
        let screen = Some(on(here));
        let bare = Win32FullscreenCandidate {
            pid: 4200,
            own_pid: 1000,
            visible: true,
            minimized: false,
            maximized: true,
            cloaked: false,
            has_caption: false,
            has_thick_frame: true,
            tool_or_overlay_ex_style: false,
            is_never_fullscreen: false,
            class_name: "HwndWrapper[App;;]",
            window_rect: screen,
            monitor_rect: screen,
        };
        let page = Win32FullscreenCandidate { has_thick_frame: false, class_name: "Chrome_WidgetWin_1", ..bare };
        let listed = Win32FullscreenCandidate { is_never_fullscreen: true, ..page };
        let hidden = |report, window| {
            let covered = covered_bars(
                report,
                |report| reports_a_fullscreen_app(report, window, || false, Vec::new),
                |_| vec![OnScreen { monitor: on(here), fill: win32_fill(window) }],
            );
            (covered.includes(here), covered.includes(other))
        };
        assert_eq!(hidden(FullscreenReport::Busy, page), (true, true));
        assert_eq!(hidden(FullscreenReport::Busy, bare), (true, false));
        assert_eq!(hidden(FullscreenReport::Busy, listed), (true, false));
        assert_eq!(hidden(FullscreenReport::Exclusive, bare), (true, true));
        assert_eq!(hidden(FullscreenReport::Exclusive, listed), (true, true));
        let nothing = covered_bars(FullscreenReport::Nothing, |_| panic!("nothing was reported"), |_| panic!("nothing was reported"));
        assert!(!nothing.includes(here));
    }
}
