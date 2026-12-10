use std::time::Duration;

use windows::Win32::{
    Foundation::HWND,
    System::Variant::VARIANT,
    UI::Accessibility::{
        ExpandCollapseState_Collapsed, IUIAutomation, IUIAutomationElement,
        IUIAutomationExpandCollapsePattern, IUIAutomationInvokePattern, TreeScope_Children,
        TreeScope_Descendants, UIA_ButtonControlTypeId, UIA_ControlTypePropertyId,
        UIA_ExpandCollapsePatternId, UIA_InvokePatternId, UIA_TextControlTypeId,
    },
};

use super::{com::ComApartment, uia_list};

const POLL_WAIT: Duration = Duration::from_millis(60);
const POLL_ATTEMPTS: usize = 8;

pub(crate) fn select_worktree(
    window: HWND,
    matches_worktree: impl Fn(&str) -> bool,
    matches_project: impl Fn(&str, &str) -> bool,
) -> bool {
    if window.is_invalid() {
        return false;
    }
    let _com = ComApartment::multithreaded().ok();
    activate_worktree(window, &matches_worktree, &matches_project).unwrap_or(false)
}

pub(crate) fn toggle_sidebar(
    window: HWND,
    matches_toggle: impl Fn(&str) -> bool,
) -> bool {
    if window.is_invalid() {
        return false;
    }
    let _com = ComApartment::multithreaded().ok();
    invoke_sidebar_toggle(window, &matches_toggle).unwrap_or(false)
}

pub(crate) fn select_sortable_tab(
    window: HWND,
    matches_exact: impl Fn(&[String]) -> bool,
    matches_fuzzy: impl Fn(&[String]) -> bool,
    poll: bool,
) -> bool {
    if window.is_invalid() {
        return false;
    }
    let _com = ComApartment::multithreaded().ok();
    let attempts = if poll { POLL_ATTEMPTS } else { 1 };
    for attempt in 0..attempts {
        if invoke_sortable_tab(window, &matches_exact, &matches_fuzzy).unwrap_or(false) {
            return true;
        }
        if attempt + 1 < attempts {
            std::thread::sleep(POLL_WAIT);
        }
    }
    false
}

fn activate_worktree(
    window: HWND,
    matches_worktree: &impl Fn(&str) -> bool,
    matches_project: &impl Fn(&str, &str) -> bool,
) -> windows::core::Result<bool> {
    unsafe {
        let automation = uia_list::automation()?;
        let root = automation.ElementFromHandle(window)?;
        if invoke_worktree_item(&automation, &root, matches_worktree)? {
            return Ok(true);
        }
        if expand_matching_project(&automation, &root, matches_project)? {
            for _ in 0..4 {
                std::thread::sleep(POLL_WAIT);
                if invoke_worktree_item(&automation, &root, matches_worktree)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

unsafe fn invoke_worktree_item(
    automation: &IUIAutomation,
    root: &IUIAutomationElement,
    matches_worktree: &impl Fn(&str) -> bool,
) -> windows::core::Result<bool> {
    let all = automation.CreateTrueCondition()?;
    let elements = root.FindAll(TreeScope_Descendants, &all)?;
    for index in 0..elements.Length()? {
        let element = elements.GetElement(index)?;
        let id = element.CurrentAutomationId().map(|id| id.to_string()).unwrap_or_default();
        if !matches_worktree(&id) {
            continue;
        }
        if invoke_clickable_child(automation, &element)? {
            return Ok(true);
        }
        if let Ok(invoke) = element.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
            if invoke.Invoke().is_ok() {
                return Ok(true);
            }
        }
        return Ok(false);
    }
    Ok(false)
}

unsafe fn invoke_clickable_child(
    automation: &IUIAutomation,
    item: &IUIAutomationElement,
) -> windows::core::Result<bool> {
    let all = automation.CreateTrueCondition()?;
    let children = item.FindAll(TreeScope_Descendants, &all)?;
    let limit = children.Length()?.min(12);
    for index in 0..limit {
        let child = children.GetElement(index)?;
        if child.CurrentControlType()? == UIA_ButtonControlTypeId {
            continue;
        }
        if let Ok(invoke) = child.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
            if invoke.Invoke().is_ok() {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

unsafe fn expand_matching_project(
    automation: &IUIAutomation,
    root: &IUIAutomationElement,
    matches_project: &impl Fn(&str, &str) -> bool,
) -> windows::core::Result<bool> {
    let is_button = automation.CreatePropertyCondition(
        UIA_ControlTypePropertyId,
        &VARIANT::from(UIA_ButtonControlTypeId.0),
    )?;
    let buttons = root.FindAll(TreeScope_Descendants, &is_button)?;
    for index in 0..buttons.Length()? {
        let button = buttons.GetElement(index)?;
        let id = button.CurrentAutomationId().map(|id| id.to_string()).unwrap_or_default();
        let name = button.CurrentName().map(|name| name.to_string()).unwrap_or_default();
        if !matches_project(&id, &name) {
            continue;
        }
        if let Ok(expand) =
            button.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
        {
            if expand.CurrentExpandCollapseState()? == ExpandCollapseState_Collapsed {
                if expand.Expand().is_ok() {
                    return Ok(true);
                }
                if let Ok(invoke) = button.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                    return Ok(invoke.Invoke().is_ok());
                }
            }
            return Ok(false);
        }
    }
    Ok(false)
}

fn invoke_sidebar_toggle(
    window: HWND,
    matches_toggle: &impl Fn(&str) -> bool,
) -> windows::core::Result<bool> {
    unsafe {
        let automation = uia_list::automation()?;
        let root = automation.ElementFromHandle(window)?;
        let is_button = automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_ButtonControlTypeId.0),
        )?;
        let buttons = root.FindAll(TreeScope_Descendants, &is_button)?;
        for index in 0..buttons.Length()? {
            let button = buttons.GetElement(index)?;
            let name = button.CurrentName().map(|name| name.to_string()).unwrap_or_default();
            if !matches_toggle(&name) {
                continue;
            }
            if let Ok(invoke) = button.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                if invoke.Invoke().is_ok() {
                    std::thread::sleep(Duration::from_millis(120));
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

fn invoke_sortable_tab(
    window: HWND,
    matches_exact: &impl Fn(&[String]) -> bool,
    matches_fuzzy: &impl Fn(&[String]) -> bool,
) -> windows::core::Result<bool> {
    unsafe {
        let automation = uia_list::automation()?;
        let root = automation.ElementFromHandle(window)?;
        let is_button = automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_ButtonControlTypeId.0),
        )?;
        let is_text = automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_TextControlTypeId.0),
        )?;
        let buttons = root.FindAll(TreeScope_Descendants, &is_button)?;
        let mut fuzzy_candidate: Option<IUIAutomationElement> = None;
        for index in 0..buttons.Length()? {
            let button = buttons.GetElement(index)?;
            let role_desc = button
                .CurrentLocalizedControlType()
                .map(|text| text.to_string())
                .unwrap_or_default();
            if !role_desc.eq_ignore_ascii_case("sortable") {
                continue;
            }
            let texts = direct_texts(&button, &is_text)?;
            if matches_exact(&texts) {
                let invoke: IUIAutomationInvokePattern =
                    button.GetCurrentPatternAs(UIA_InvokePatternId)?;
                invoke.Invoke()?;
                return Ok(true);
            }
            if fuzzy_candidate.is_none() && matches_fuzzy(&texts) {
                fuzzy_candidate = Some(button);
            }
        }
        if let Some(button) = fuzzy_candidate {
            let invoke: IUIAutomationInvokePattern =
                button.GetCurrentPatternAs(UIA_InvokePatternId)?;
            invoke.Invoke()?;
            return Ok(true);
        }
        Ok(false)
    }
}

unsafe fn direct_texts(
    button: &IUIAutomationElement,
    is_text: &windows::Win32::UI::Accessibility::IUIAutomationCondition,
) -> windows::core::Result<Vec<String>> {
    let nodes = button.FindAll(TreeScope_Children, is_text)?;
    let mut texts = Vec::new();
    for index in 0..nodes.Length()? {
        let node = nodes.GetElement(index)?;
        let name = node.CurrentName().map(|name| name.to_string()).unwrap_or_default();
        if !name.is_empty() {
            texts.push(name);
        }
    }
    Ok(texts)
}
