use windows::{
    core::BSTR,
    Win32::{
        Foundation::{HWND, RECT},
        System::Variant::VARIANT,
        UI::Accessibility::{
            IUIAutomationCondition, IUIAutomationElement, IUIAutomationElementArray, TreeScope_Children,
            TreeScope_Descendants, UIA_AutomationIdPropertyId, UIA_GroupControlTypeId, UIA_PaneControlTypeId,
        },
    },
};

use super::{com::ComApartment, uia_list::automation};

const FRAME_ID: &str = "TaskbarFrame";
const REPEATER_ID: &str = "TaskbarFrameRepeater";
pub const COVER_PERCENT: i64 = 90;
const START_ID: &str = "StartButton";
const WIDGETS_ID: &str = "WidgetsButton";
const TASK_BUTTON_CLASS: &str = "Taskbar.TaskListButtonAutomationPeer";
const TRAY_CLASS_PREFIX: &str = "SystemTray.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    Start,
    Widgets,
    TaskButton,
    Button,
    Tray,
}

#[derive(Clone, Debug)]
pub struct TaskbarPart {
    pub kind: PartKind,
    pub rect: RECT,
    pub class: String,
}

pub fn taskbar_parts(taskbar: HWND) -> Option<Vec<TaskbarPart>> {
    if taskbar.is_invalid() {
        return None;
    }
    let _com = ComApartment::multithreaded().ok();
    read(taskbar).ok().flatten()
}

fn read(taskbar: HWND) -> windows::core::Result<Option<Vec<TaskbarPart>>> {
    unsafe {
        let automation = automation()?;
        let root = automation.ElementFromHandle(taskbar)?;
        let is_frame = automation.CreatePropertyCondition(
            UIA_AutomationIdPropertyId,
            &VARIANT::from(BSTR::from(FRAME_ID)),
        )?;
        let everything = automation.CreateTrueCondition()?;
        let found = find_frame(&root.FindAll(TreeScope_Children, &everything)?, &is_frame)?;
        let (host, frame) = match found {
            Some((host, frame)) => (Some(host), frame),
            None => match root.FindFirst(TreeScope_Descendants, &is_frame) {
                Ok(frame) => (None, frame),
                Err(_) => return Ok(None),
            },
        };
        let mut parts = Vec::new();
        let bar = root.CurrentBoundingRectangle()?;
        collect_buttons(&frame.FindAll(TreeScope_Children, &everything)?, &everything, bar, &mut parts)?;
        let mut has_tray = false;
        if let Some(host) = host {
            let siblings = host.FindAll(TreeScope_Children, &everything)?;
            has_tray = collect_trays(&siblings, &mut parts)?;
        }
        if !has_tray {
            let descendants = root.FindAll(TreeScope_Descendants, &everything)?;
            let _ = collect_trays(&descendants, &mut parts)?;
        }
        Ok(Some(parts))
    }
}

unsafe fn collect_buttons(
    elements: &IUIAutomationElementArray,
    everything: &IUIAutomationCondition,
    bar: RECT,
    parts: &mut Vec<TaskbarPart>,
) -> windows::core::Result<()> {
    for index in 0..unsafe { elements.Length() }? {
        let element = unsafe { elements.GetElement(index) }?;
        if unsafe { holds_buttons(&element, bar) } {
            let inside = unsafe { element.FindAll(TreeScope_Children, everything) }?;
            if unsafe { inside.Length() }? > 0 {
                unsafe { collect_buttons(&inside, everything, bar, parts) }?;
                continue;
            }
        }
        if let Some(rect) = unsafe { visible_rect(&element) } {
            parts.push(TaskbarPart { kind: unsafe { frame_part_kind(&element) }, rect, class: unsafe { class_of(&element) } });
        }
    }
    Ok(())
}

unsafe fn holds_buttons(element: &IUIAutomationElement, bar: RECT) -> bool {
    unsafe { element.CurrentAutomationId() }.is_ok_and(|id| id == REPEATER_ID)
        || unsafe { element.CurrentControlType() }.is_ok_and(|kind| kind == UIA_GroupControlTypeId || kind == UIA_PaneControlTypeId)
            && unsafe { element.CurrentBoundingRectangle() }.is_ok_and(|rect| is_as_long_as(rect, bar))
}

fn is_as_long_as(rect: RECT, bar: RECT) -> bool {
    let (width, height) = (bar.right - bar.left, bar.bottom - bar.top);
    let (length, whole) = if width >= height { (rect.right - rect.left, width) } else { (rect.bottom - rect.top, height) };
    i64::from(length) * 100 >= i64::from(whole) * COVER_PERCENT
}

unsafe fn class_of(element: &IUIAutomationElement) -> String {
    unsafe { element.CurrentClassName() }.map(|name| name.to_string()).unwrap_or_default()
}

unsafe fn collect_trays(
    elements: &IUIAutomationElementArray,
    parts: &mut Vec<TaskbarPart>,
) -> windows::core::Result<bool> {
    let mut found = false;
    for index in 0..unsafe { elements.Length() }? {
        let element = unsafe { elements.GetElement(index) }?;
        let class = unsafe { class_of(&element) };
        if class.starts_with(TRAY_CLASS_PREFIX) {
            if let Some(rect) = unsafe { visible_rect(&element) } {
                parts.push(TaskbarPart { kind: PartKind::Tray, rect, class });
                found = true;
            }
        }
    }
    Ok(found)
}

unsafe fn find_frame(
    children: &IUIAutomationElementArray,
    is_frame: &IUIAutomationCondition,
) -> windows::core::Result<Option<(IUIAutomationElement, IUIAutomationElement)>> {
    for index in 0..unsafe { children.Length() }? {
        let child = unsafe { children.GetElement(index) }?;
        if let Ok(frame) = unsafe { child.FindFirst(TreeScope_Children, is_frame) } {
            return Ok(Some((child, frame)));
        }
    }
    Ok(None)
}

unsafe fn frame_part_kind(element: &IUIAutomationElement) -> PartKind {
    let id = unsafe { element.CurrentAutomationId() }.map(|id| id.to_string()).unwrap_or_default();
    let class = unsafe { class_of(element) };
    match (id.as_str(), class.as_str()) {
        (START_ID, _) => PartKind::Start,
        (WIDGETS_ID, _) => PartKind::Widgets,
        (_, TASK_BUTTON_CLASS) => PartKind::TaskButton,
        _ => PartKind::Button,
    }
}

unsafe fn visible_rect(element: &IUIAutomationElement) -> Option<RECT> {
    if unsafe { element.CurrentIsOffscreen() }.is_ok_and(|offscreen| offscreen.as_bool()) {
        return None;
    }
    unsafe { element.CurrentBoundingRectangle() }
        .ok()
        .filter(|rect| rect.right > rect.left && rect.bottom > rect.top)
}
