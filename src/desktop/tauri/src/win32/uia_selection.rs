use windows::Win32::UI::Accessibility::{IUIAutomationTextPattern, UIA_TextPatternId};

use super::{com::ComApartment, uia_list};

const MAX_RANGE_CHARS: i32 = 100_001;

pub(crate) enum FocusedSelection {
    Text(String),
    Protected,
    Missing,
}

pub(crate) fn focused_selection() -> FocusedSelection {
    let _com = ComApartment::multithreaded().ok();
    read().unwrap_or(FocusedSelection::Missing)
}

fn read() -> windows::core::Result<FocusedSelection> {
    unsafe {
        let automation = uia_list::automation()?;
        let focused = automation.GetFocusedElement()?;
        if focused.CurrentIsPassword().map(|flag| flag.as_bool()).unwrap_or(false) {
            return Ok(FocusedSelection::Protected);
        }
        let pattern: IUIAutomationTextPattern = focused.GetCurrentPatternAs(UIA_TextPatternId)?;
        let ranges = pattern.GetSelection()?;
        let mut text = String::new();
        for index in 0..ranges.Length()? {
            let piece = ranges.GetElement(index)?.GetText(MAX_RANGE_CHARS)?.to_string();
            if !text.is_empty() && !piece.is_empty() {
                text.push('\n');
            }
            text.push_str(&piece);
            if text.chars().count() >= MAX_RANGE_CHARS as usize {
                break;
            }
        }
        Ok(if text.trim().is_empty() { FocusedSelection::Missing } else { FocusedSelection::Text(text) })
    }
}
