use std::{
    collections::HashSet,
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};

use windows::{
    core::{BOOL, BSTR},
    Win32::{
        Foundation::{HWND, LPARAM},
        System::{
            Com::SAFEARRAY,
            Ole::{SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound},
            Variant::{VariantClear, VT_ARRAY, VT_I4},
        },
        UI::{
            Accessibility::{
                IUIAutomation, IUIAutomationElement, IUIAutomationExpandCollapsePattern, IUIAutomationInvokePattern,
                IUIAutomationSelectionItemPattern, IUIAutomationTogglePattern, IUIAutomationValuePattern,
                TreeScope_Subtree, UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId,
                UIA_ExpandCollapsePatternId, UIA_HasKeyboardFocusPropertyId, UIA_InvokePatternId,
                UIA_IsEnabledPropertyId, UIA_NamePropertyId, UIA_RuntimeIdPropertyId, UIA_SelectionItemPatternId,
                UIA_TogglePatternId, UIA_ValuePatternId, UIA_ValueValuePropertyId,
            },
            WindowsAndMessaging::{EnumChildWindows, IsWindow, OBJID_CLIENT, WM_GETOBJECT},
        },
    },
};

use crate::computer_control::{
    guards::RefTarget,
    is_interactive_role, is_text_role,
    matching::{locate, still_matches},
    next_depth, Bounds, MAX_RAW_DEPTH, NativeAction, NativeError, NativeNode, NativeWindow, SnapshotLimits,
};

use super::{com::ComApartment, dwm, graphics_capture, process, uia_list, window};

const CHROMIUM_WARMUP: Duration = Duration::from_millis(120);
const CHROMIUM_WARMUP_TRIES: usize = 8;
const CHROMIUM_RENDER_CLASS: &str = "Chrome_RenderWidgetHostHWND";
const SPARSE_TREE: usize = 4;
const CAPTURE_WAIT: Duration = Duration::from_millis(1500);

static WARMED: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ElementId(Vec<i32>);

fn first_look(pid: u32) -> bool {
    let mut warmed = WARMED.lock().unwrap_or_else(PoisonError::into_inner);
    warmed.get_or_insert_with(HashSet::new).insert(pid)
}

fn handle(id: u64) -> HWND {
    HWND(id as usize as *mut core::ffi::c_void)
}

fn exe_stem(path: &str) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.strip_suffix(".exe").or_else(|| name.strip_suffix(".EXE")).unwrap_or(name).to_owned()
}

fn describe(hwnd: HWND, foreground: HWND) -> Option<NativeWindow> {
    if !window::is_visible(hwnd) || window::has_owner(hwnd) || window::is_cloaked(hwnd) {
        return None;
    }
    let title = window::window_text(hwnd, 512);
    let minimized = window::is_minimized(hwnd);
    let rect = if minimized { window::normal_position(hwnd) } else { dwm::frame_bounds(hwnd).or_else(|| window::window_rect(hwnd)) }?;
    if rect.right - rect.left < 8 || rect.bottom - rect.top < 8 {
        return None;
    }
    if title.trim().is_empty() && window::is_tool_or_no_activate(hwnd) {
        return None;
    }
    let pid = process::window_process_id(hwnd);
    let exe = process::image_path(pid).unwrap_or_default();
    Some(NativeWindow {
        id: hwnd.0 as usize as u64,
        pid,
        app_name: exe_stem(&exe),
        bundle_or_exe: exe,
        title,
        bounds: Bounds {
            x: f64::from(rect.left),
            y: f64::from(rect.top),
            width: f64::from(rect.right - rect.left),
            height: f64::from(rect.bottom - rect.top),
        },
        focused: hwnd == foreground,
        minimized,
    })
}

pub(crate) fn list_windows() -> Vec<NativeWindow> {
    let foreground = window::foreground_window();
    let mut windows = Vec::new();
    let _ = window::for_each_top_level_window(|hwnd| {
        if let Some(found) = describe(hwnd, foreground) {
            windows.push(found);
        }
    });
    windows
}

pub(crate) fn window(id: u64) -> Option<NativeWindow> {
    let hwnd = handle(id);
    if id == 0 || !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return None;
    }
    describe(hwnd, window::foreground_window())
}

pub(crate) fn role_name(control_type: i32) -> &'static str {
    match control_type {
        50000 | 50031 => "button",
        50002 => "checkbox",
        50003 => "comboBox",
        50004 => "textField",
        50005 => "link",
        50006 => "image",
        50007 | 50029 => "listItem",
        50008 | 50028 | 50036 => "list",
        50009 | 50010 => "menu",
        50011 => "menuItem",
        50013 => "radio",
        50015 | 50016 => "slider",
        50018 => "tabGroup",
        50019 => "tab",
        50020 => "text",
        50021 => "toolbar",
        50023 => "tree",
        50024 => "treeItem",
        50026 | 50033 => "group",
        50030 => "document",
        50032 => "window",
        50037 => "titleBar",
        50034 | 50035 => "header",
        _ => "other",
    }
}

fn actions_for(role: &str) -> Vec<String> {
    if is_text_role(role) {
        return vec!["setValue".to_owned(), "focus".to_owned(), "press".to_owned()];
    }
    if is_interactive_role(role) {
        return vec!["press".to_owned(), "focus".to_owned()];
    }
    Vec::new()
}

fn cached_value(element: &IUIAutomationElement) -> Option<String> {
    let variant = unsafe { element.GetCachedPropertyValue(UIA_ValueValuePropertyId) }.ok()?;
    let text = BSTR::try_from(&variant).ok()?.to_string();
    (!text.is_empty()).then_some(text)
}

fn int_array(array: *const SAFEARRAY) -> Option<Vec<i32>> {
    if array.is_null() {
        return None;
    }
    unsafe {
        let lower = SafeArrayGetLBound(array, 1).ok()?;
        let upper = SafeArrayGetUBound(array, 1).ok()?;
        let mut ids = Vec::new();
        for index in lower..=upper {
            let mut value = 0i32;
            SafeArrayGetElement(array, &index, (&mut value as *mut i32).cast()).ok()?;
            ids.push(value);
        }
        Some(ids)
    }
}

fn cached_identity(element: &IUIAutomationElement) -> Option<ElementId> {
    unsafe {
        let mut variant = element.GetCachedPropertyValue(UIA_RuntimeIdPropertyId).ok()?;
        let inner = &variant.Anonymous.Anonymous;
        let ids = if inner.vt == (VT_ARRAY | VT_I4) { int_array(inner.Anonymous.parray) } else { None };
        let _ = VariantClear(&mut variant);
        ids.filter(|ids| !ids.is_empty()).map(ElementId)
    }
}

fn read_node(element: &IUIAutomationElement, path: Vec<u32>) -> NativeNode {
    let control_type = unsafe { element.CachedControlType() }.map(|id| id.0).unwrap_or(0);
    let role = role_name(control_type).to_owned();
    let name = unsafe { element.CachedName() }.map(|name| name.to_string()).unwrap_or_default();
    let rect = unsafe { element.CachedBoundingRectangle() }.unwrap_or_default();
    NativeNode {
        path,
        actions: actions_for(&role),
        value: if is_text_role(&role) { cached_value(element) } else { None },
        name,
        bounds: Bounds {
            x: f64::from(rect.left),
            y: f64::from(rect.top),
            width: f64::from(rect.right - rect.left),
            height: f64::from(rect.bottom - rect.top),
        },
        enabled: unsafe { element.CachedIsEnabled() }.map(|flag| flag.as_bool()).unwrap_or(true),
        focused: unsafe { element.CachedHasKeyboardFocus() }.map(|flag| flag.as_bool()).unwrap_or(false),
        identity: cached_identity(element),
        role,
    }
}

fn keep(node: &NativeNode, interactive_only: bool) -> bool {
    if is_interactive_role(&node.role) || node.focused {
        return true;
    }
    !interactive_only && matches!(node.role.as_str(), "text" | "image" | "header") && !node.name.trim().is_empty()
}

fn children(element: &IUIAutomationElement) -> Vec<IUIAutomationElement> {
    let Ok(array) = (unsafe { element.GetCachedChildren() }) else {
        return Vec::new();
    };
    let count = unsafe { array.Length() }.unwrap_or(0);
    (0..count).filter_map(|index| unsafe { array.GetElement(index) }.ok()).collect()
}

fn walk(element: &IUIAutomationElement, path: Vec<u32>, depth: u32, limits: &SnapshotLimits, out: &mut Vec<NativeNode>) {
    if out.len() >= limits.max_nodes {
        return;
    }
    let node = read_node(element, path.clone());
    let depth = next_depth(depth, &node.role, &node.name);
    if !path.is_empty() && keep(&node, limits.interactive_only) {
        out.push(node);
    }
    if depth >= limits.max_depth || path.len() as u32 >= MAX_RAW_DEPTH {
        return;
    }
    for (index, child) in children(element).into_iter().enumerate() {
        if out.len() >= limits.max_nodes {
            return;
        }
        let mut next = path.clone();
        next.push(u32::try_from(index).unwrap_or(u32::MAX));
        walk(&child, next, depth, limits, out);
    }
}

fn cached_root(automation: &IUIAutomation, hwnd: HWND) -> Result<IUIAutomationElement, NativeError> {
    unsafe {
        let request = automation.CreateCacheRequest().map_err(|error| NativeError::Failed(error.message()))?;
        for property in [
            UIA_ControlTypePropertyId,
            UIA_NamePropertyId,
            UIA_BoundingRectanglePropertyId,
            UIA_IsEnabledPropertyId,
            UIA_HasKeyboardFocusPropertyId,
            UIA_ValueValuePropertyId,
            UIA_RuntimeIdPropertyId,
        ] {
            let _ = request.AddProperty(property);
        }
        request.SetTreeScope(TreeScope_Subtree).map_err(|error| NativeError::Failed(error.message()))?;
        automation.ElementFromHandleBuildCache(hwnd, &request).map_err(|_| NativeError::WindowGone)
    }
}

fn live(native: &NativeWindow) -> Result<HWND, NativeError> {
    let hwnd = handle(native.id);
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return Err(NativeError::WindowGone);
    }
    if process::is_elevated(native.pid) == Some(true) && process::is_elevated(std::process::id()) != Some(true) {
        return Err(NativeError::NoAccess);
    }
    Ok(hwnd)
}

fn wake_chromium(hwnd: HWND) -> bool {
    unsafe extern "system" fn visit(child: HWND, found: LPARAM) -> BOOL {
        let found = unsafe { &mut *(found.0 as *mut Vec<HWND>) };
        if window::class_name(child) == CHROMIUM_RENDER_CLASS {
            found.push(child);
        }
        true.into()
    }
    let mut found: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumChildWindows(Some(hwnd), Some(visit), LPARAM(&mut found as *mut Vec<HWND> as isize));
    }
    for child in &found {
        let _ = window::send_message_with_timeout(*child, WM_GETOBJECT, 0, OBJID_CLIENT.0 as isize, 200);
    }
    !found.is_empty()
}

pub(crate) fn snapshot(native: &NativeWindow, limits: &SnapshotLimits) -> Result<Vec<NativeNode>, NativeError> {
    let hwnd = live(native)?;
    let _com = ComApartment::multithreaded().ok();
    let automation = unsafe { uia_list::automation() }.map_err(|error| NativeError::Failed(error.message()))?;
    let mut nodes = Vec::new();
    walk(&cached_root(&automation, hwnd)?, Vec::new(), 0, limits, &mut nodes);
    if first_look(native.pid) && nodes.len() < SPARSE_TREE && wake_chromium(hwnd) {
        for _ in 0..CHROMIUM_WARMUP_TRIES {
            thread::sleep(CHROMIUM_WARMUP);
            nodes.clear();
            walk(&cached_root(&automation, hwnd)?, Vec::new(), 0, limits, &mut nodes);
            if nodes.len() >= SPARSE_TREE {
                break;
            }
        }
    }
    Ok(nodes)
}

fn press(element: &IUIAutomationElement) -> Result<(), NativeError> {
    unsafe {
        if let Ok(pattern) = element.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
            return pattern.Invoke().map_err(|error| NativeError::Failed(error.message()));
        }
        if let Ok(pattern) = element.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
            return pattern.Toggle().map_err(|error| NativeError::Failed(error.message()));
        }
        if let Ok(pattern) = element.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) {
            return pattern.Select().map_err(|error| NativeError::Failed(error.message()));
        }
        if let Ok(pattern) = element.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) {
            return pattern.Expand().map_err(|error| NativeError::Failed(error.message()));
        }
    }
    Err(NativeError::Unsupported)
}

pub(crate) fn act(native: &NativeWindow, target: &RefTarget, action: &NativeAction) -> Result<(), NativeError> {
    let hwnd = live(native)?;
    let _com = ComApartment::multithreaded().ok();
    let automation = unsafe { uia_list::automation() }.map_err(|error| NativeError::Failed(error.message()))?;
    let element = locate(cached_root(&automation, hwnd)?, &target.path, children).ok_or(NativeError::Stale)?;
    if !still_matches(target, native, &read_node(&element, target.path.clone())) {
        return Err(NativeError::Stale);
    }
    match action {
        NativeAction::Press => press(&element),
        NativeAction::Focus => unsafe { element.SetFocus() }.map_err(|error| NativeError::Failed(error.message())),
        NativeAction::SetValue(text) => unsafe {
            let pattern = element
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .map_err(|_| NativeError::Unsupported)?;
            pattern.SetValue(&BSTR::from(text.as_str())).map_err(|error| NativeError::Failed(error.message()))
        },
    }
}

pub(crate) fn capture(native: &NativeWindow) -> Result<(u32, u32, Vec<u8>), NativeError> {
    let hwnd = live(native)?;
    if window::is_minimized(hwnd) {
        return Err(NativeError::Unsupported);
    }
    graphics_capture::grab_window(hwnd, CAPTURE_WAIT).ok_or_else(|| NativeError::Failed("Could not capture the window.".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::{exe_stem, role_name};

    #[test]
    fn maps_uia_control_types_to_shared_role_names() {
        assert_eq!(role_name(50000), "button");
        assert_eq!(role_name(50004), "textField");
        assert_eq!(role_name(50019), "tab");
        assert_eq!(role_name(49999), "other");
        assert_eq!(exe_stem("C:\\Program Files\\Bitwarden\\Bitwarden.exe"), "Bitwarden");
    }
}
