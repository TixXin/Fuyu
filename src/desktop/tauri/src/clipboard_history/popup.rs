use std::{
    sync::Mutex,
    thread,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Position, Size, WebviewWindow};
use windows::Win32::Foundation::HWND;

use super::open_trace::Trace;
use super::popup_place::{is_remote_process, is_terminal_process, place_by_pointer, popup_size, typed_text, Keys, PasteOutcome, OPENED_EVENT, POINTER_GAP, REMOTE_SETTLE_MS};
pub(crate) use super::popup_place::WINDOW_LABEL;
pub(super) use super::popup_place::PasteOptions;
use super::{command_text, history, service, ClipboardHistoryItemKind, ClipboardHistorySettings, CopyAs, PopupPosition};
use crate::win32;


const FOCUS_SETTLE: Duration = Duration::from_millis(70);

static TARGET_WINDOW: Mutex<Option<isize>> = Mutex::new(None);

fn popup_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    app.get_webview_window(WINDOW_LABEL)
        .ok_or_else(|| "The clipboard window is missing.".to_string())
}

pub(super) fn toggle(app: &AppHandle, settings: &ClipboardHistorySettings) -> Result<(), String> {
    let mut trace = Trace::begin(app);
    let _ = super::background::ensure_popup_window(app)?;
    let foreground = win32::window::foreground_window().0 as isize;
    let pointer = win32::window::cursor_position().map(|point| (point.x, point.y));
    let settings = settings.clone();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        trace.mark("queued");
        if let Err(error) = toggle_on_main(&handle, &settings, foreground, pointer, &mut trace) {
            eprintln!("failed to open the clipboard window: {error}");
        }
        trace.finish(&handle);
    })
    .map_err(|error| error.to_string())
}

fn toggle_on_main(
    app: &AppHandle,
    settings: &ClipboardHistorySettings,
    foreground: isize,
    pointer: Option<(i32, i32)>,
    trace: &mut Trace,
) -> Result<(), String> {
    let window = popup_window(app)?;
    if window.is_visible().unwrap_or(false) {
        if super::popup_passive::toggle_action_when_visible() == super::popup_passive::VisibleToggleAction::TakeFocus {
            super::popup_passive::take_focus(app, &window);
            trace.mark("focus");
            return Ok(());
        }
        trace.hiding();
        let hidden = hide(app);
        trace.mark("hide");
        return hidden;
    }
    let _ = window.set_content_protected(super::wanted_capture_protection(settings.hide_from_capture));
    if !settings.popup_pinned {
        let _ = window.set_skip_taskbar(true);
    }
    super::sequence::stop();
    let own = window.hwnd().map(|hwnd| hwnd.0 as isize).unwrap_or_default();
    if let Ok(mut target) = TARGET_WINDOW.lock() {
        *target = (foreground != 0 && foreground != own).then_some(foreground);
    }
    trace.mark("prepare");
    let placed = place(app, &window, settings, pointer);
    trace.mark("place");
    let _ = window.emit_to(WINDOW_LABEL, OPENED_EVENT, trace.opened_payload());
    let _ = window.emit_to(crate::onboarding_window::WINDOW_LABEL, OPENED_EVENT, trace.opened_payload());
    trace.mark("emit");
    crate::webview_memory::showing(&window);
    if let Some(passive) = super::popup_passive::detect(foreground) {
        let placed = placed.map(|(position, size)| {
            if passive.moves_beside() {
                let clear = super::popup_passive::clear_of_flyout(app, foreground, position, size);
                if clear != position {
                    apply(&window, clear, size);
                }
                (clear, size)
            } else {
                (position, size)
            }
        });
        if settings.popup_pinned {
            let _ = window.set_skip_taskbar(false);
        }
        super::popup_passive::show(app, &window, passive, settings.popup_pinned)?;
        settle(&window, placed);
        trace.shown();
        trace.mark("show");
        return Ok(());
    }
    window.show().map_err(|error| error.to_string())?;
    settle(&window, placed);
    if settings.popup_pinned {
        let _ = window.set_skip_taskbar(false);
    }
    super::popup_passive::sync_click_guard(app, &window, settings.popup_pinned, win32::passive_click::ArmMode::Reinstall);
    trace.shown();
    trace.mark("show");
    let _ = window.set_focus();
    trace.mark("focus");
    if let Ok(hwnd) = window.hwnd() {
        let _ = win32::window::activate_from_background(hwnd);
    }
    trace.mark("activate");
    Ok(())
}

type Placement = ((i32, i32), (i32, i32));

fn place(app: &AppHandle, window: &WebviewWindow, settings: &ClipboardHistorySettings, pointer: Option<(i32, i32)>) -> Option<Placement> {
    let (position, layout) = (settings.popup_position, settings.popup_layout);
    let pinned_at = settings
        .popup_pinned
        .then_some((settings.popup_pin_x, settings.popup_pin_y))
        .and_then(|(x, y)| Some((x?, y?)))
        .filter(|(x, y)| app.monitor_from_point(f64::from(*x) + 24.0, f64::from(*y) + 24.0).ok().flatten().is_some());
    let anchor = pinned_at.map(|(x, y)| (x + 24, y + 24)).or(pointer);
    let monitor = anchor
        .and_then(|(x, y)| app.monitor_from_point(f64::from(x), f64::from(y)).ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten())?;
    let work = monitor.work_area();
    let area = (
        work.position.x,
        work.position.y,
        work.position.x + work.size.width as i32,
        work.position.y + work.size.height as i32,
    );
    let scale = monitor.scale_factor();
    let (width, height) = popup_size(layout);
    let size = ((width * scale).round() as i32, (height * scale).round() as i32);
    let (x, y) = match (position, pointer) {
        _ if pinned_at.is_some() => pinned_at.unwrap_or_default(),
        (PopupPosition::Cursor, Some(pointer)) => place_by_pointer(pointer, size, area, (f64::from(POINTER_GAP) * scale) as i32),
        _ => (area.0 + (area.2 - area.0 - size.0) / 2, area.1 + (area.3 - area.1 - size.1) / 3),
    };
    apply(window, (x, y), size);
    crate::webview_scale::follow(&window.as_ref().window(), scale);
    Some(((x, y), size))
}

fn apply(window: &WebviewWindow, (x, y): (i32, i32), (width, height): (i32, i32)) {
    let _ = window.set_position(Position::Physical(PhysicalPosition::new(x, y)));
    let _ = window.set_size(Size::Physical(PhysicalSize::new(width.max(1) as u32, height.max(1) as u32)));
    let _ = window.set_position(Position::Physical(PhysicalPosition::new(x, y)));
}

fn settle(window: &WebviewWindow, placed: Option<Placement>) {
    let Some((position, size)) = placed else { return };
    let actual_size = window.inner_size().ok().map(|size| (size.width as i32, size.height as i32));
    let actual_position = window.outer_position().ok().map(|position| (position.x, position.y));
    if actual_size != Some(size) || actual_position != Some(position) {
        apply(window, position, size);
    }
}

fn should_hide_without_activating(was_passive: bool, foreground_is_popup: bool) -> bool {
    was_passive || !foreground_is_popup
}

pub(super) fn hide(app: &AppHandle) -> Result<(), String> {
    super::preview_window::hide(app, false);
    super::background::schedule_preview_close_after_popup(app);
    super::background::popup_hidden(app);
    let Some(window) = app.get_webview_window(WINDOW_LABEL) else {
        super::popup_passive::disarm();
        return Ok(());
    };
    let was_passive = super::popup_passive::active();
    let hwnd = window.hwnd().ok();
    let foreground_is_popup = hwnd.is_some_and(win32::window::foreground_belongs_to);
    let keep_foreground = should_hide_without_activating(was_passive, foreground_is_popup);
    super::popup_passive::disarm();
    let hide_result = if keep_foreground {
        if let Some(hwnd) = hwnd {
            win32::window::hide_without_activating(hwnd);
        }
        window.hide().map_err(|error| error.to_string())
    } else {
        let result = window.hide().map_err(|error| error.to_string());
        if result.is_ok() {
            if let Some(hwnd) = hwnd {
                win32::window::hide_window(hwnd);
            }
        }
        result
    };
    super::popup_passive::end(None);
    if hide_result.is_ok() {
        crate::webview_memory::hidden_auxiliary(&window);
    }
    hide_result
}

pub(super) fn hide_on_blur(app: &AppHandle) -> Result<(), String> {
    hide(app)
}

pub(super) fn refocus(app: &AppHandle) -> Result<(), String> {
    let window = popup_window(app)?;
    if !window.is_visible().unwrap_or(false) {
        return Ok(());
    }
    if let Ok(hwnd) = window.hwnd() {
        win32::window::force_foreground(hwnd);
    }
    window.set_focus().map_err(|error| error.to_string())
}

pub(super) fn outer_position(app: &AppHandle) -> Option<(i32, i32)> {
    let position = popup_window(app).ok()?.outer_position().ok()?;
    Some((position.x, position.y))
}

pub(super) fn sync_taskbar(app: &AppHandle, pinned: bool) {
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        let _ = window.set_skip_taskbar(!pinned);
        super::popup_passive::sync_click_guard(app, &window, pinned, win32::passive_click::ArmMode::Reuse);
    }
}

pub(super) fn choose_target_window(own: isize, foreground: isize) -> Option<isize> {
    (foreground != 0 && foreground != own).then_some(foreground)
}

pub(super) fn note_target_for_own(own: isize, foreground: isize) {
    let Some(next) = choose_target_window(own, foreground) else {
        return;
    };
    if let Ok(mut target) = TARGET_WINDOW.lock() {
        *target = Some(next);
    }
}

pub(super) fn note_target(app: &AppHandle) {
    let foreground = win32::window::foreground_window();
    if foreground.is_invalid() {
        return;
    }
    let own = popup_window(app).ok().and_then(|window| window.hwnd().ok()).map(|hwnd| hwnd.0 as isize).unwrap_or_default();
    note_target_for_own(own, foreground.0 as isize);
}

fn peek_target() -> Option<HWND> {
    TARGET_WINDOW
        .lock()
        .ok()
        .and_then(|target| *target)
        .map(|value| HWND(value as *mut core::ffi::c_void))
}

fn target_for_paste(pinned: bool) -> Option<HWND> {
    if pinned {
        peek_target()
    } else {
        take_target()
    }
}

fn take_target() -> Option<HWND> {
    TARGET_WINDOW
        .lock()
        .ok()
        .and_then(|mut target| target.take())
        .map(|value| HWND(value as *mut core::ffi::c_void))
}

pub(super) fn paste(app: &AppHandle, id: &str, options: PasteOptions) -> Result<bool, String> {
    let service = service()?;
    let snapshot = service.core.snapshot()?;
    let settings = &snapshot.settings;
    let item = snapshot.items.iter().find(|item| item.id == id);
    let is_image = item.is_some_and(|item| matches!(item.kind, ClipboardHistoryItemKind::Image | ClipboardHistoryItemKind::Files));
    let target = target_for_paste(settings.popup_pinned);
    if options.copy_as == Some(CopyAs::Typed) {
        let text = typed_text(item)?;
        if !settings.popup_pinned {
            hide(app)?;
        }
        let outcome = paste_into(target, true, options.enter, Keys::Type(text));
        super::copy_notice::notify_paste(id, outcome);
        return Ok(outcome == PasteOutcome::Sent);
    }
    let into_terminal = target.is_some_and(|window| {
        win32::process::image_path(win32::process::window_process_id(window)).is_some_and(|path| is_terminal_process(&path))
    });
    let split_command = item
        .filter(|_| options.copy_as.is_none() && into_terminal && settings.auto_paste && settings.flatten_terminal_commands)
        .and_then(|item| item.text.as_deref())
        .filter(|text| command_text::looks_like_split_command(text));
    if let Some(text) = split_command {
        super::suspend_clipboard_capture(Duration::from_millis(800));
        super::clipboard_io::write_clipboard_text(&command_text::flatten_command(text))?;
    } else {
        let copy_as = match options.copy_as {
            Some(copy_as) => copy_as,
            None if is_image && settings.auto_paste && settings.terminal_image_path && into_terminal => CopyAs::Path,
            None if options.plain => CopyAs::Plain,
            None => CopyAs::Original,
        };
        service.copy_item_as(id, copy_as)?;
    }
    if !settings.popup_pinned {
        hide(app)?;
    }
    let outcome = paste_into(target, settings.auto_paste, options.enter, Keys::Paste);
    super::copy_notice::notify_paste(id, outcome);
    Ok(outcome == PasteOutcome::Sent)
}

pub(super) fn paste_text(app: &AppHandle, text: &str, enter: bool) -> Result<(), String> {
    paste_text_sent(app, text, enter).map(drop)
}

pub(super) fn paste_text_sent(app: &AppHandle, text: &str, enter: bool) -> Result<bool, String> {
    let settings = history()?.snapshot()?.settings;
    super::suspend_clipboard_capture(Duration::from_millis(800));
    super::clipboard_io::write_clipboard_text(text)?;
    if !settings.popup_pinned {
        hide(app)?;
    }
    Ok(paste_into(target_for_paste(settings.popup_pinned), settings.auto_paste, enter, Keys::Paste) == PasteOutcome::Sent)
}

fn paste_into(target: Option<HWND>, auto_paste: bool, enter: bool, keys: Keys) -> PasteOutcome {
    if !auto_paste {
        return PasteOutcome::Off;
    }
    let Some(target) = target else {
        return PasteOutcome::NoTarget;
    };
    let process_id = win32::process::window_process_id(target);
    if win32::process::is_elevated(process_id) == Some(true) && win32::process::is_elevated(std::process::id()) == Some(false) {
        eprintln!("clipboard paste: the target window runs as administrator, so Windows would drop the keys; it was only copied");
        return PasteOutcome::Elevated;
    }
    let remote = win32::process::image_path(process_id).is_some_and(|path| is_remote_process(&path));
    let settle = if remote && keys == Keys::Paste { Duration::from_millis(REMOTE_SETTLE_MS) } else { FOCUS_SETTLE };
    let target = target.0 as isize;
    thread::spawn(move || {
        if win32::window::force_foreground(HWND(target as *mut core::ffi::c_void)) {
            thread::sleep(settle);
            match keys {
                Keys::Paste => win32::input::send_paste_shortcut(),
                Keys::Type(text) => win32::input::send_text(&text),
            }
            if enter {
                thread::sleep(FOCUS_SETTLE);
                win32::input::send_enter();
            }
        }
    });
    PasteOutcome::Sent
}

#[cfg(test)]
mod tests {
    use super::{choose_target_window, should_hide_without_activating};

    #[test]
    fn target_window_skips_zero_and_own_popup_handle() {
        assert_eq!(choose_target_window(0x100, 0), None);
        assert_eq!(choose_target_window(0x100, 0x100), None);
        assert_eq!(choose_target_window(0x100, 0x200), Some(0x200));
    }

    #[test]
    fn hiding_preserves_foreground_for_passive_or_background_popups() {
        assert!(should_hide_without_activating(true, false));
        assert!(should_hide_without_activating(true, true));
        assert!(should_hide_without_activating(false, false));
        assert!(!should_hide_without_activating(false, true));
    }
}
