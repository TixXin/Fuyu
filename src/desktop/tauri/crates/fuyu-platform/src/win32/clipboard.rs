use std::{thread, time::Duration};

use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Foundation::{HGLOBAL, HWND},
        System::{
            DataExchange::{
                AddClipboardFormatListener, CloseClipboard, CountClipboardFormats, EmptyClipboard, GetClipboardData,
                GetClipboardOwner,
                IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
                RemoveClipboardFormatListener,
            },
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
        },
        UI::WindowsAndMessaging::WM_NULL,
    },
};

const OPEN_ATTEMPTS: usize = 10;
const OPEN_PAUSE: Duration = Duration::from_millis(10);

pub fn add_format_listener(window: HWND) -> Result<()> {
    unsafe { AddClipboardFormatListener(window) }
}

pub fn remove_format_listener(window: HWND) -> Result<()> {
    unsafe { RemoveClipboardFormatListener(window) }
}

pub fn empty() -> Result<()> {
    unsafe {
        OpenClipboard(None)?;
        let emptied = EmptyClipboard();
        CloseClipboard()?;
        emptied
    }
}

pub fn is_empty() -> bool {
    unsafe { CountClipboardFormats() == 0 }
}

pub fn owner_window() -> Option<HWND> {
    unsafe { GetClipboardOwner() }.ok().filter(|window| !window.is_invalid())
}

pub fn owner_answers(limit: Duration) -> bool {
    let limit = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX);
    limit > 0 && owner_window().is_none_or(|owner| super::window::send_message_with_timeout(owner, WM_NULL, 0, 0, limit))
}

fn format_id(name: PCWSTR) -> u32 {
    unsafe { RegisterClipboardFormatW(name) }
}

fn has_format(format: u32) -> bool {
    format != 0 && unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

pub fn is_marked_private() -> bool {
    if has_format(format_id(w!("ExcludeClipboardContentFromMonitorProcessing")))
        || has_format(format_id(w!("Clipboard Viewer Ignore")))
    {
        return true;
    }
    let history = format_id(w!("CanIncludeInClipboardHistory"));
    has_format(history) && keeps_out_of_history(read_dword(history))
}

fn keeps_out_of_history(mark: Option<u32>) -> bool {
    mark.is_none_or(|value| value == 0)
}

pub fn open_patiently() -> Option<clipboard_win::Clipboard> {
    patiently(|| clipboard_win::Clipboard::new().ok(), thread::sleep)
}

fn patiently<T>(mut open: impl FnMut() -> Option<T>, mut pause: impl FnMut(Duration)) -> Option<T> {
    for attempt in 0..OPEN_ATTEMPTS {
        if attempt > 0 {
            pause(OPEN_PAUSE);
        }
        if let Some(opened) = open() {
            return Some(opened);
        }
    }
    None
}

fn read_dword(format: u32) -> Option<u32> {
    let _open = open_patiently()?;
    unsafe {
        let global = HGLOBAL(GetClipboardData(format).ok()?.0);
        if GlobalSize(global) < std::mem::size_of::<u32>() {
            return None;
        }
        let pointer = GlobalLock(global) as *const u32;
        if pointer.is_null() {
            return None;
        }
        let value = pointer.read_unaligned();
        let _ = GlobalUnlock(global);
        Some(value)
    }
}

pub fn write_files(paths: &[String]) -> std::result::Result<(), String> {
    let _clipboard = clipboard_win::Clipboard::new_attempts(10)
        .map_err(|error| format!("Failed to open the clipboard: {error}"))?;
    clipboard_win::raw::set_file_list_with(paths, clipboard_win::options::DoClear)
        .map_err(|error| format!("Failed to copy the file to the clipboard: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_history_mark_that_cannot_be_read_counts_as_private() {
        assert!(keeps_out_of_history(None));
        assert!(keeps_out_of_history(Some(0)));
        assert!(!keeps_out_of_history(Some(1)));
    }

    #[test]
    fn a_clipboard_in_use_is_tried_again_for_a_while() {
        let mut left = 3;
        let mut pauses = 0;
        let opened = patiently(
            || {
                left -= 1;
                (left == 0).then_some(())
            },
            |_| pauses += 1,
        );
        assert_eq!((opened, pauses), (Some(()), 2));
        let mut tries = 0;
        let never: Option<()> = patiently(
            || {
                tries += 1;
                None
            },
            |_| {},
        );
        assert_eq!((never, tries), (None, OPEN_ATTEMPTS));
    }
}
